use crate::image_preprocess::{decode_page_image, normalize_to_nchw, normalize_unit_rgb_nchw};
use crate::model_manager::ModelManager;
use crate::postprocess::{extract_layout_boxes_from_detector, extract_layout_boxes_from_segmap};
use crate::types::layout_box::class_label_to_block_type;
use ndarray::arr2;
use ort::value::Value;
use pdf_agent_core::config::ModelConfig;
use pdf_agent_core::providers::traits::LayoutProvider;
use pdf_agent_core::schema::bbox::BBox;
use pdf_agent_core::schema::block::Block;
use pdf_agent_core::schema::block_type::BlockType;
use std::sync::Arc;

pub struct LayoutPredictor {
    manager: Arc<ModelManager>,
}

impl LayoutPredictor {
    pub fn new() -> Self {
        Self::with_config(ModelConfig::default())
    }

    pub fn with_config(config: ModelConfig) -> Self {
        Self {
            manager: Arc::new(ModelManager::from_config(config)),
        }
    }

    pub fn with_manager(manager: Arc<ModelManager>) -> Self {
        Self { manager }
    }
}

impl Default for LayoutPredictor {
    fn default() -> Self {
        Self::new()
    }
}

impl LayoutProvider for LayoutPredictor {
    fn detect_layout(
        &self,
        page_image: &[u8],
        width: u32,
        height: u32,
    ) -> pdf_agent_core::Result<Vec<Block>> {
        let mut lock = match self.manager.get_layout_session() {
            Ok(guard) => guard,
            Err(_) => return Ok(vec![]),
        };

        let (session, loaded_path) = match &mut *lock {
            Some(pair) => pair,
            None => return Ok(vec![]),
        };

        let img = decode_page_image(page_image, width, height)
            .map_err(|e| pdf_agent_core::error::Error::Inference(e.to_string()))?;

        // Inspect ONNX session inputs so we dynamically support:
        // - 3-input RT-DETR PP-DocLayout-L (`im_shape`, `image`, `scale_factor`, 640x640, [0,1] RGB)
        // - 2-input PicoDet PP-DocLayout-S/M (`image`, `scale_factor`, 480x480 or 640x640, ImageNet RGB)
        // - 1-input DocLayout-YOLO / SegFormer
        let input_names: Vec<String> = session
            .inputs()
            .iter()
            .map(|inp| inp.name().to_ascii_lowercase())
            .collect();

        let file_lower = loaded_path
            .file_name()
            .and_then(|n| n.to_str())
            .map(|n| n.to_ascii_lowercase())
            .unwrap_or_default();

        let is_three_input_rtdetr = input_names.len() >= 3;
        let is_two_input_picodet = input_names.len() == 2;
        let is_lightweight_det = is_three_input_rtdetr
            || is_two_input_picodet
            || file_lower.contains("pp_doclayout")
            || file_lower.contains("doclayout")
            || file_lower.contains("yolo")
            || file_lower.contains("picodet")
            || file_lower.contains("rtdetr");

        // Infer static `(H, W)` directly from the ONNX `image` input tensor when available
        let mut inferred_hw: Option<(u32, u32)> = None;
        for inp in session.inputs() {
            let n = inp.name().to_ascii_lowercase();
            if !n.contains("shape") && !n.contains("scale") {
                if let Some(shape) = inp.dtype().tensor_shape() {
                    if shape.len() == 4 && shape[2] > 0 && shape[3] > 0 {
                        inferred_hw = Some((shape[2] as u32, shape[3] as u32));
                        break;
                    }
                }
            }
        }

        let (target_h, target_w) = if let Some(hw) = inferred_hw {
            hw
        } else if is_two_input_picodet && file_lower.contains("_s") {
            (480u32, 480u32)
        } else if is_lightweight_det {
            (640u32, 640u32)
        } else {
            (1024u32, 1024u32)
        };

        // PP-DocLayout-L (3-input RT-DETR) expects [0, 1] RGB; PP-DocLayout-S/M (2-input PicoDet)
        // expects ImageNet-normalized RGB per PaddlePaddle official inference.yml.
        let img_dyn = if is_three_input_rtdetr
            || (!is_two_input_picodet && is_lightweight_det)
        {
            normalize_unit_rgb_nchw(&img, target_h, target_w).into_dyn()
        } else {
            normalize_to_nchw(&img, target_h, target_w).into_dyn()
        };
        // Keep `scale_factor = [1.0, 1.0]` so PaddleDetection outputs stay in `[0..target_w, 0..target_h]`
        // and rescale cleanly to `(page_w, page_h)` in `extract_layout_boxes_from_detector`.
        let im_shape_dyn = arr2(&[[target_h as f32, target_w as f32]]).into_dyn();
        let scale_factor_dyn = arr2(&[[1.0f32, 1.0f32]]).into_dyn();

        let tensor_for_name = |name: &str| {
            if name.contains("im_shape") || name.contains("shape") {
                Value::from_array(im_shape_dyn.clone())
            } else if name.contains("scale") {
                Value::from_array(scale_factor_dyn.clone())
            } else {
                Value::from_array(img_dyn.clone())
            }
            .map_err(|e| {
                pdf_agent_core::error::Error::Inference(format!(
                    "Failed to create layout input tensor '{}': {:?}",
                    name, e
                ))
            })
        };

        let outputs = match input_names.len() {
            3 => {
                let v0 = tensor_for_name(&input_names[0])?;
                let v1 = tensor_for_name(&input_names[1])?;
                let v2 = tensor_for_name(&input_names[2])?;
                session.run(ort::inputs![v0, v1, v2])
            }
            2 => {
                let v0 = tensor_for_name(&input_names[0])?;
                let v1 = tensor_for_name(&input_names[1])?;
                session.run(ort::inputs![v0, v1])
            }
            _ => {
                let v0 = Value::from_array(img_dyn).map_err(|e| {
                    pdf_agent_core::error::Error::Inference(format!(
                        "Failed to create layout tensor: {:?}",
                        e
                    ))
                })?;
                session.run(ort::inputs![v0])
            }
        }
        .map_err(|e| {
            pdf_agent_core::error::Error::Inference(format!("ONNX layout run failed: {:?}", e))
        })?;

        let output_tensor = outputs[0].try_extract_tensor::<f32>().map_err(|e| {
            pdf_agent_core::error::Error::Inference(format!(
                "Failed to extract layout output: {:?}",
                e
            ))
        })?;

        let shape_slice: &[i64] = output_tensor.0;
        let data: &[f32] = output_tensor.1;

        let score_thresh = self.manager.config().layout_score_threshold;
        let low_conf_thresh = self.manager.config().low_confidence_threshold;
        let page_w = width.max(1) as f64;
        let page_h = height.max(1) as f64;

        let layout_boxes = if shape_slice.len() >= 4 && shape_slice[1] > 1 {
            let num_classes = shape_slice[1] as usize;
            let out_h = shape_slice[2] as usize;
            let out_w = shape_slice[3] as usize;
            extract_layout_boxes_from_segmap(
                data,
                num_classes,
                out_h,
                out_w,
                page_w,
                page_h,
                score_thresh,
            )
        } else {
            extract_layout_boxes_from_detector(
                data,
                shape_slice,
                page_w,
                page_h,
                target_w as f64,
                target_h as f64,
                score_thresh,
            )
        };

        let mut blocks = Vec::with_capacity(layout_boxes.len());
        for (idx, lbox) in layout_boxes.into_iter().enumerate() {
            let block_type = class_label_to_block_type(&lbox.class_name);
            if block_type == BlockType::Unknown {
                continue;
            }
            let needs_review = lbox.confidence < low_conf_thresh;
            let block = Block::new(
                format!("p_layout_b{}", idx),
                BBox::new(lbox.x0, lbox.y0, lbox.x1, lbox.y1),
                block_type,
                String::new(),
                vec![],
            )
            .with_confidence(lbox.confidence)
            .with_needs_review(needs_review);
            blocks.push(block);
        }

        Ok(blocks)
    }
}
