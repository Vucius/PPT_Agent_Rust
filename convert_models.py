import os
import shutil
import subprocess
import sys

# We use a short path for venv to avoid Windows WinError 206 (filename too long)
VENV_DIR = r"C:\AAAAAAAAAAA_temp\venv"
VENV_PYTHON = os.path.join(VENV_DIR, "Scripts", "python.exe")

def clear_hf_cache():
    hf_cache = os.path.expanduser("~/.cache/huggingface/hub")
    print(f"Checking Hugging Face cache at: {hf_cache}")
    if os.path.exists(hf_cache):
        for folder in ["models--vikp--surya_layout2", "models--vikp--surya_det2", "models--vikp--surya_rec", "models--vikp--surya_layout"]:
            path = os.path.join(hf_cache, folder)
            if os.path.exists(path):
                print(f"Deleting cached model folder to avoid shape mismatch: {path}...")
                try:
                    shutil.rmtree(path)
                    print(f"Successfully deleted {folder}")
                except Exception as e:
                    print(f"Failed to delete cache folder {folder}: {e}")

def create_venv():
    if not os.path.exists(VENV_PYTHON):
        print(f"Creating virtual environment in short path: {VENV_DIR}...")
        subprocess.run([sys.executable, "-m", "venv", VENV_DIR], check=True)
        print("Virtual environment created successfully!")
    else:
        print(f"Virtual environment already exists at {VENV_DIR}")

def install_deps():
    print("Installing dependencies in virtual environment...")
    pip_cmd = [VENV_PYTHON, "-m", "pip", "install", "huggingface_hub", "transformers", "safetensors", "torch", "onnx", "onnxscript"]
    subprocess.run(pip_cmd, check=True)
    print("Dependencies installed successfully!")

def run_native_export():
    # Write a small export script to be executed inside the virtual environment
    export_script_code = """
import os
import torch
import torch.nn as nn
import torch.nn.functional as F
from transformers import AutoModel, AutoConfig
from huggingface_hub import hf_hub_download
from safetensors.torch import load_file

# Custom Grouped Query Attention module
class GQAAttention(nn.Module):
    def __init__(self, d_model, num_heads, kv_heads, is_cross=False):
        super().__init__()
        self.d_model = d_model
        self.num_heads = num_heads
        self.kv_heads = kv_heads
        self.head_dim = d_model // num_heads
        self.is_cross = is_cross
        self.n_rep = num_heads // kv_heads

        self.q_proj = nn.Linear(d_model, d_model)
        self.k_proj = nn.Linear(d_model, kv_heads * self.head_dim)
        self.v_proj = nn.Linear(d_model, kv_heads * self.head_dim)
        self.out_proj = nn.Linear(d_model, d_model)

    def forward(self, hidden_states, key_value_states=None, attention_mask=None):
        batch, seq_len, _ = hidden_states.shape
        q = self.q_proj(hidden_states).view(batch, seq_len, self.num_heads, self.head_dim).transpose(1, 2)

        kv_states = key_value_states if self.is_cross else hidden_states
        k = self.k_proj(kv_states).view(batch, -1, self.kv_heads, self.head_dim).transpose(1, 2)
        v = self.v_proj(kv_states).view(batch, -1, self.kv_heads, self.head_dim).transpose(1, 2)

        if self.n_rep > 1:
            k = k.repeat_interleave(self.n_rep, dim=1)
            v = v.repeat_interleave(self.n_rep, dim=1)

        scores = torch.matmul(q, k.transpose(-1, -2)) / (self.head_dim ** 0.5)
        if attention_mask is not None:
            scores = scores + attention_mask

        attn = F.softmax(scores, dim=-1)
        context = torch.matmul(attn, v)
        context = context.transpose(1, 2).contiguous().view(batch, seq_len, self.d_model)
        return self.out_proj(context)

# Custom MBart Decoder Layer supporting GQA and optional MoE experts
class CustomDecoderLayer(nn.Module):
    def __init__(self, d_model, num_heads, kv_heads, ffn_dim, is_moe=False):
        super().__init__()
        self.self_attn = GQAAttention(d_model, num_heads, kv_heads, is_cross=False)
        self.self_attn_layer_norm = nn.LayerNorm(d_model)
        self.encoder_attn = GQAAttention(d_model, num_heads, kv_heads, is_cross=True)
        self.encoder_attn_layer_norm = nn.LayerNorm(d_model)
        
        self.is_moe = is_moe
        if not is_moe:
            self.fc1 = nn.Linear(d_model, ffn_dim)
            self.fc2 = nn.Linear(ffn_dim, d_model)
        self.final_layer_norm = nn.LayerNorm(d_model)

    def forward(self, hidden_states, encoder_hidden_states, causal_mask, language_id=None, moe_w1=None, moe_w2=None, moe_w3=None):
        # 1. Self attention
        norm_states = self.self_attn_layer_norm(hidden_states)
        attn_out = self.self_attn(norm_states, attention_mask=causal_mask)
        hidden_states = hidden_states + attn_out

        # 2. Cross attention
        norm_states = self.encoder_attn_layer_norm(hidden_states)
        attn_out = self.encoder_attn(norm_states, key_value_states=encoder_hidden_states)
        hidden_states = hidden_states + attn_out

        # 3. MLP/MoE
        norm_states = self.final_layer_norm(hidden_states)
        if self.is_moe:
            # Dynamic batch-level expert indexing via bmm
            w1_active = moe_w1[language_id]  # [batch, d_model, d_model]
            w3_active = moe_w3[language_id]  # [batch, d_model, d_model]
            w2_active = moe_w2[language_id]  # [batch, d_model, d_model]
            
            h1 = torch.bmm(norm_states, w1_active.transpose(1, 2))
            h3 = torch.bmm(norm_states, w3_active.transpose(1, 2))
            h = F.silu(h1) * h3
            mlp_out = torch.bmm(h, w2_active.transpose(1, 2))
        else:
            mlp_out = self.fc2(F.gelu(self.fc1(norm_states)))
            
        hidden_states = hidden_states + mlp_out
        return hidden_states

# Custom wrapper representing the entire tied-weight MBart Decoder
class CustomDecoderWithHead(nn.Module):
    def __init__(self, vocab_size, d_model, num_heads, kv_heads, max_pos_embeddings, ffn_dim, num_layers):
        super().__init__()
        self.embed_tokens = nn.Embedding(vocab_size, d_model)
        self.embed_positions = nn.Embedding(max_pos_embeddings + 2, d_model)
        self.layernorm_embedding = nn.LayerNorm(d_model)

        # MoE expert weights for layer 3: stack all 93 expert matrices [93, d_model, d_model]
        self.moe_w1 = nn.Parameter(torch.zeros(93, d_model, d_model))
        self.moe_w2 = nn.Parameter(torch.zeros(93, d_model, d_model))
        self.moe_w3 = nn.Parameter(torch.zeros(93, d_model, d_model))

        self.layers = nn.ModuleList([
            CustomDecoderLayer(d_model, num_heads, kv_heads, ffn_dim, is_moe=(i == 3))
            for i in range(num_layers)
        ])
        self.layer_norm = nn.LayerNorm(d_model)
        self.lm_head = nn.Linear(d_model, vocab_size, bias=False)
        self.lm_head.weight = self.embed_tokens.weight

    def forward(self, input_ids, encoder_hidden_states, language_id=None):
        if language_id is None:
            # Default to English (index 16: 65555 - 65539 = 16)
            language_id = torch.tensor([16], device=input_ids.device)

        batch, seq_len = input_ids.shape
        
        token_embeds = self.embed_tokens(input_ids)
        positions = torch.arange(2, seq_len + 2, device=input_ids.device).unsqueeze(0).expand(batch, -1)
        pos_embeds = self.embed_positions(positions)
        
        hidden_states = self.layernorm_embedding(token_embeds + pos_embeds)
        causal_mask = torch.triu(torch.full((seq_len, seq_len), float("-inf"), device=input_ids.device), diagonal=1)

        for layer in self.layers:
            hidden_states = layer(
                hidden_states,
                encoder_hidden_states,
                causal_mask,
                language_id=language_id,
                moe_w1=self.moe_w1,
                moe_w2=self.moe_w2,
                moe_w3=self.moe_w3
            )

        hidden_states = self.layer_norm(hidden_states)
        logits = self.lm_head(hidden_states)
        return logits

# Create output directories
os.makedirs("models/layout", exist_ok=True)
os.makedirs("models/detection", exist_ok=True)
os.makedirs("models/recognition", exist_ok=True)

OPSET = 15

# 1. Export Layout Model
print("--- Exporting Layout Model (vikp/surya_layout) ---")
try:
    model = AutoModel.from_pretrained("vikp/surya_layout", trust_remote_code=True)
    model.eval()
    
    dummy_input = torch.randn(1, 3, 1024, 1024)
    print("Exporting Layout Model to ONNX...")
    torch.onnx.export(
        model,
        dummy_input,
        "models/layout/model.onnx",
        input_names=["pixel_values"],
        output_names=["logits"],
        dynamic_axes={
            "pixel_values": {0: "batch_size", 2: "height", 3: "width"},
            "logits": {0: "batch_size"}
        },
        opset_version=OPSET,
        dynamo=False
    )
    print("Layout model exported successfully!")
except Exception as e:
    print(f"Failed to export layout model: {e}")

# 2. Export Detection Model
print("--- Exporting Detection Model (vikp/surya_det2) ---")
try:
    model = AutoModel.from_pretrained("vikp/surya_det2", trust_remote_code=True)
    model.eval()
    
    dummy_input = torch.randn(1, 3, 1024, 1024)
    print("Exporting Detection Model to ONNX...")
    torch.onnx.export(
        model,
        dummy_input,
        "models/detection/model.onnx",
        input_names=["pixel_values"],
        output_names=["logits"],
        dynamic_axes={
            "pixel_values": {0: "batch_size", 2: "height", 3: "width"},
            "logits": {0: "batch_size"}
        },
        opset_version=OPSET,
        dynamo=False
    )
    print("Detection model exported successfully!")
except Exception as e:
    print(f"Failed to export detection model: {e}")

# 3. Export Recognition Model (Encoder & Decoder)
print("--- Exporting Recognition Model (vikp/surya_rec) ---")
try:
    print("Downloading weights and configs...")
    config = AutoConfig.from_pretrained("vikp/surya_rec", trust_remote_code=True)
    weights_file = hf_hub_download(repo_id="vikp/surya_rec", filename="model.safetensors")
    
    print("Loading weights state dict...")
    state_dict = load_file(weights_file)
    
    # 3.1. Export Encoder
    print("Instantiating Encoder...")
    encoder = AutoModel.from_config(config.encoder)
    
    image_size = getattr(config.encoder, "image_size", [196, 896])
    print(f"Swin Encoder using image_size: {image_size}")
    
    patch_size = getattr(config.encoder, "patch_size", 4)
    num_patches = (image_size[0] // patch_size) * (image_size[1] // patch_size)
    hidden_dim = getattr(config.encoder, "embed_dim", 128)
    
    # Replace parameter for standard sizing
    encoder.embeddings.position_embeddings = torch.nn.Parameter(torch.zeros(1, num_patches, hidden_dim))
    
    encoder_state = {k[len("encoder."):]: v for k, v in state_dict.items() if k.startswith("encoder.")}
    if "embeddings.position_embeddings" in encoder_state:
        print("Slicing out cls_token position embedding...")
        encoder_state["embeddings.position_embeddings"] = encoder_state["embeddings.position_embeddings"][:, 1:, :]
        
    encoder.load_state_dict(encoder_state)
    encoder.eval()
    
    dummy_encoder_input = torch.randn(1, 3, image_size[0], image_size[1])
        
    print("Exporting Recognition Encoder to ONNX...")
    torch.onnx.export(
        encoder,
        dummy_encoder_input,
        "models/recognition/encoder_model.onnx",
        input_names=["pixel_values"],
        output_names=["last_hidden_state"],
        opset_version=OPSET,
        dynamo=False
    )
    print("Recognition encoder exported successfully!")
    
    # 3.2. Export Decoder
    print("Instantiating Custom Decoder...")
    decoder_model = CustomDecoderWithHead(
        vocab_size=config.decoder.vocab_size,
        d_model=config.decoder.d_model,
        num_heads=config.decoder.encoder_attention_heads,
        kv_heads=config.decoder.kv_heads,
        max_pos_embeddings=config.decoder.max_position_embeddings,
        ffn_dim=config.decoder.decoder_ffn_dim,
        num_layers=config.decoder.num_decoder_layers
    )
    
    # Map weights
    print("Mapping weights to Custom Decoder...")
    mapped_decoder_state = {}
    for k, v in state_dict.items():
        if k.startswith("decoder.model.decoder.layers."):
            suffix = k[len("decoder.model.decoder.layers."):]
            layer_idx_str, rest = suffix.split(".", 1)
            layer_idx = int(layer_idx_str)
            if layer_idx == 3 and any(w in rest for w in ["w1", "w2", "w3"]):
                # Expert weight (handled separately below)
                continue
            mapped_decoder_state[f"layers.{layer_idx}.{rest}"] = v
        elif k.startswith("decoder.model.decoder.embed_tokens."):
            mapped_decoder_state[k[len("decoder.model.decoder."):]] = v
        elif k.startswith("decoder.model.decoder.embed_positions."):
            mapped_decoder_state[k[len("decoder.model.decoder."):]] = v
        elif k.startswith("decoder.model.decoder.layernorm_embedding."):
            mapped_decoder_state[k[len("decoder.model.decoder."):]] = v
        elif k.startswith("decoder.model.decoder.layer_norm."):
            mapped_decoder_state[k[len("decoder.model.decoder."):]] = v
        elif k == "decoder.model.shared.weight":
            mapped_decoder_state["embed_tokens.weight"] = v

    decoder_model.load_state_dict(mapped_decoder_state, strict=False)
    
    # Stack MoE expert weights for layer 3 (indices 65539 to 65631, mapped to 0..92)
    print("Stacking MoE expert weights...")
    moe_w1_list = []
    moe_w2_list = []
    moe_w3_list = []
    for lang_id in range(65539, 65632):
        moe_w1_list.append(state_dict[f"decoder.model.decoder.layers.3.moe.experts.{lang_id}.w1.weight"])
        moe_w2_list.append(state_dict[f"decoder.model.decoder.layers.3.moe.experts.{lang_id}.w2.weight"])
        moe_w3_list.append(state_dict[f"decoder.model.decoder.layers.3.moe.experts.{lang_id}.w3.weight"])
        
    decoder_model.moe_w1.data.copy_(torch.stack(moe_w1_list))
    decoder_model.moe_w2.data.copy_(torch.stack(moe_w2_list))
    decoder_model.moe_w3.data.copy_(torch.stack(moe_w3_list))
    
    decoder_model.eval()
    
    print("Exporting Recognition Decoder to ONNX...")
    dummy_input_ids = torch.ones(1, 1, dtype=torch.long)
    num_layers = len(getattr(config.encoder, "depths", [2, 2, 14, 2]))
    encoder_output_dim = hidden_dim * (2 ** (num_layers - 1))
    
    seq_len = (image_size[0] // 32) * (image_size[1] // 32)
    print(f"Decoder dummy cross-attention states shape: [1, {seq_len}, {encoder_output_dim}]")
    dummy_encoder_states = torch.randn(1, seq_len, encoder_output_dim)
    
    torch.onnx.export(
        decoder_model,
        (dummy_input_ids, dummy_encoder_states),
        "models/recognition/decoder_model.onnx",
        input_names=["input_ids", "encoder_hidden_states"],
        output_names=["logits"],
        dynamic_axes={
            "input_ids": {0: "batch_size", 1: "sequence_length"},
            "encoder_hidden_states": {0: "batch_size", 1: "encoder_sequence_length"},
            "logits": {0: "batch_size", 1: "sequence_length"}
        },
        opset_version=OPSET,
        dynamo=False
    )
    print("Recognition decoder exported successfully!")
    print("Recognition model export finished.")
except Exception as e:
    import traceback
    print(f"Failed to export recognition model: {e}")
    traceback.print_exc()
"""
    # Write to a temp script file
    temp_script = "temp_export_script.py"
    with open(temp_script, "w", encoding="utf-8") as f:
        f.write(export_script_code)
    
    # Run the script in the virtual environment
    print("Running native export script inside virtual environment...")
    subprocess.run([VENV_PYTHON, temp_script], check=True)
    
    # Clean up temp script
    if os.path.exists(temp_script):
        os.remove(temp_script)

if __name__ == "__main__":
    clear_hf_cache()
    create_venv()
    install_deps()
    run_native_export()
