use pdf_agent_core::providers::traits::LayoutProvider;
use pdf_agent_core::schema::block::Block;
use pdf_agent_core::schema::block_type::BlockType;
use pdf_agent_core::schema::bbox::BBox;
use std::sync::Mutex;
use std::path::Path;
use ort::session::Session;
use ort::value::Value;
use ndarray::Array4;

pub struct LayoutPredictor {
    session: Mutex<Option<Session>>,
}

impl LayoutPredictor {
    pub fn new() -> Self {
        Self {
            session: Mutex::new(None),
        }
    }

    fn init_session(&self) -> pdf_agent_core::Result<()> {
        let mut lock = self.session.lock().unwrap();
        if lock.is_none() {
            let model_path = Path::new("models/layout/model.onnx");
            if model_path.exists() {
                println!("Loading ONNX layout model from {:?}", model_path);
                match Session::builder()
                    .and_then(|mut b| b.commit_from_file(model_path))
                {
                    Ok(sess) => {
                        *lock = Some(sess);
                        println!("ONNX layout model loaded successfully!");
                    }
                    Err(e) => {
                        return Err(pdf_agent_core::error::Error::Inference(format!("Failed to load ONNX layout model: {:?}", e)));
                    }
                }
            } else {
                return Err(pdf_agent_core::error::Error::Inference("ONNX layout model file not found".to_string()));
            }
        }
        Ok(())
    }
}

impl Default for LayoutPredictor {
    fn default() -> Self {
        Self::new()
    }
}

impl LayoutProvider for LayoutPredictor {
    fn detect_layout(&self, page_image: &[u8], width: u32, height: u32) -> pdf_agent_core::Result<Vec<Block>> {
        if self.init_session().is_err() {
            return Ok(vec![]);
        }

        let mut lock = self.session.lock().unwrap();
        let session = match &mut *lock {
            Some(sess) => sess,
            None => return Ok(vec![]),
        };

        // 1. Preprocess image
        // Parse raw bytes (RGBA or RGB) into image::RgbImage
        let img = match image::load_from_memory(page_image) {
            Ok(d) => d.to_rgb8(),
            Err(e) => return Err(pdf_agent_core::error::Error::Inference(format!("Failed to parse image: {}", e))),
        };

        // Resize image to model expected input (e.g., 1024x1024 or 384x384. Segformer layout is typically 1024x1024)
        let resized = image::imageops::resize(&img, 1024, 1024, image::imageops::FilterType::Triangle);
        
        // Normalize pixels to ImageNet mean/std (as used by Segformer)
        let mut input_array = Array4::<f32>::zeros((1, 3, 1024, 1024));
        for y in 0..1024 {
            for x in 0..1024 {
                let pixel = resized.get_pixel(x, y);
                input_array[[0, 0, y as usize, x as usize]] = ((pixel[0] as f32 / 255.0) - 0.485) / 0.229;
                input_array[[0, 1, y as usize, x as usize]] = ((pixel[1] as f32 / 255.0) - 0.456) / 0.224;
                input_array[[0, 2, y as usize, x as usize]] = ((pixel[2] as f32 / 255.0) - 0.406) / 0.225;
            }
        }

        // 2. Run inference
        let input_value = match Value::from_array(input_array) {
            Ok(v) => v,
            Err(e) => return Err(pdf_agent_core::error::Error::Inference(format!("Failed to create input tensor: {:?}", e))),
        };

        let outputs = match session.run(ort::inputs![input_value]) {
            Ok(o) => o,
            Err(e) => return Err(pdf_agent_core::error::Error::Inference(format!("ONNX inference run failed: {:?}", e))),
        };

        let output_tensor = match outputs[0].try_extract_tensor::<f32>() {
            Ok(t) => t,
            Err(e) => return Err(pdf_agent_core::error::Error::Inference(format!("Failed to extract output tensor: {:?}", e))),
        };

        // 3. Postprocess outputs (connected components or thresholding)
        // For Surya layout, output shape is typically [1, num_classes, 256, 256] or similar.
        let shape = &output_tensor.0;
        let data = output_tensor.1;
        
        let shape_slice: &[i64] = &*shape;
        println!("ONNX Layout Output shape: {:?}", shape_slice);

        // Extract layout blocks from the segformer output
        let mut blocks = Vec::new();
        
        if shape_slice.len() >= 4 && shape_slice[1] > 1 {
            let num_classes = shape_slice[1] as usize;
            let out_h = shape_slice[2] as usize;
            let out_w = shape_slice[3] as usize;
            
            // To avoid too many blocks, we'll use a relatively fine grid to find contiguous regions,
            // or we can simply extract grid cells as blocks and let the document builder merge them.
            // For now, let's extract coarse blocks using a 32x32 grid.
            let grid_size = 32;
            let step_h = out_h / grid_size;
            let step_w = out_w / grid_size;
            
            for gh in 0..grid_size {
                for gw in 0..grid_size {
                    // Sample center of grid cell
                    let cy = gh * step_h + step_h / 2;
                    let cx = gw * step_w + step_w / 2;
                    
                    let mut max_val = -1e9;
                    let mut argmax_class = 0;
                    
                    for c in 0..num_classes {
                        let idx = c * out_h * out_w + cy * out_w + cx;
                        let val = data[idx];
                        if val > max_val {
                            max_val = val;
                            argmax_class = c;
                        }
                    }
                    
                    // {0: 'Blank', 1: 'Caption', 2: 'Footnote', 3: 'Formula', 4: 'List-item', 
                    //  5: 'Page-footer', 6: 'Page-header', 7: 'Picture', 8: 'Section-header', 
                    //  9: 'Table', 10: 'Text', 11: 'Title'}
                    if argmax_class > 0 && max_val > 0.0 { // not Blank
                        let block_type = match argmax_class {
                            4 => BlockType::ListItem,
                            7 => BlockType::Image,
                            8 | 11 => BlockType::Heading1,
                            9 => BlockType::Table,
                            _ => BlockType::Text, // Caption, Footnote, Formula, Page-footer, Page-header, Text
                        };
                        
                        let x0 = (gw as f64 / grid_size as f64) * width as f64;
                        let y0 = (gh as f64 / grid_size as f64) * height as f64;
                        let x1 = ((gw + 1) as f64 / grid_size as f64) * width as f64;
                        let y1 = ((gh + 1) as f64 / grid_size as f64) * height as f64;
                        
                        let id = format!("p_layout_g{}_{}", gh, gw);
                        blocks.push(Block::new(
                            id,
                            BBox::new(x0, y0, x1, y1),
                            block_type,
                            "".to_string(), // Text will be filled by OCR later if empty
                            vec![],
                        ));
                    }
                }
            }
        }
        
        Ok(blocks)
    }
}
