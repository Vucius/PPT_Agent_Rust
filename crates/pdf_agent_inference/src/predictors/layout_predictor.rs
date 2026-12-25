use crate::image_preprocess::{decode_page_image, normalize_to_nchw};
use crate::model_manager::ModelManager;
use crate::postprocess::{extract_layout_boxes_from_detector, extract_layout_boxes_from_segmap};
use crate::types::layout_box::class_label_to_block_type;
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

        // Lightweight PP-DocLayout / PicoDet / RT-DETR models typically expect 640x640,
        // while legacy SegFormer layout models expect 1024x1024.
        let is_lightweight_det = loaded_path
            .file_name()
            .and_then(|n| n.to_str())
            .map(|n| n.contains("pp_doclayout") || n.contains("yolo") || n.contains("picodet"))
            .unwrap_or(false);
        let (target_h, target_w) = if is_lightweight_det {
            (640u32, 640u32)
        } else {
            (1024u32, 1024u32)
        };

        let input_array = normalize_to_nchw(&img, target_h, target_w);
        let input_value = Value::from_array(input_array).map_err(|e| {
            pdf_agent_core::error::Error::Inference(format!("Failed to create layout tensor: {:?}", e))
        })?;

        let outputs = session.run(ort::inputs![input_value]).map_err(|e| {
            pdf_agent_core::error::Error::Inference(format!("ONNX layout run failed: {:?}", e))
        })?;

        let output_tensor = outputs[0].try_extract_tensor::<f32>().map_err(|e| {
            pdf_agent_core::error::Error::Inference(format!("Failed to extract layout output: {:?}", e))
        })?;

        let shape_slice: &[i64] = &*output_tensor.0;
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
