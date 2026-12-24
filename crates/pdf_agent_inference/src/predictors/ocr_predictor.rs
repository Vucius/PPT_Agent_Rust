use pdf_agent_core::providers::traits::OcrProvider;
use pdf_agent_core::schema::line::Line;
use pdf_agent_core::schema::span::Span;
use pdf_agent_core::schema::bbox::BBox;
use std::sync::Mutex;
use std::path::Path;
use ort::session::Session;
use ort::value::Value;
use ndarray::{Array2, Array3, Array4};

pub struct OcrPredictor {
    detection_session: Mutex<Option<Session>>,
    recognition_encoder: Mutex<Option<Session>>,
    recognition_decoder: Mutex<Option<Session>>,
}

impl OcrPredictor {
    pub fn new() -> Self {
        Self {
            detection_session: Mutex::new(None),
            recognition_encoder: Mutex::new(None),
            recognition_decoder: Mutex::new(None),
        }
    }

    fn init_sessions(&self) -> pdf_agent_core::Result<()> {
        let mut det_lock = self.detection_session.lock().unwrap();
        let mut enc_lock = self.recognition_encoder.lock().unwrap();
        let mut dec_lock = self.recognition_decoder.lock().unwrap();

        if det_lock.is_none() {
            let det_path = Path::new("models/detection/model.onnx");
            if det_path.exists() {
                if let Ok(sess) = Session::builder().and_then(|mut b| b.commit_from_file(det_path)) {
                    *det_lock = Some(sess);
                }
            }
        }

        if enc_lock.is_none() {
            let enc_path = Path::new("models/recognition/encoder_model.onnx");
            if enc_path.exists() {
                if let Ok(sess) = Session::builder().and_then(|mut b| b.commit_from_file(enc_path)) {
                    *enc_lock = Some(sess);
                }
            }
        }

        if dec_lock.is_none() {
            let dec_path = Path::new("models/recognition/decoder_model.onnx");
            if dec_path.exists() {
                if let Ok(sess) = Session::builder().and_then(|mut b| b.commit_from_file(dec_path)) {
                    *dec_lock = Some(sess);
                }
            }
        }

        Ok(())
    }

    // Decode ByT5 tokens: valid text tokens are byte + 3
    fn decode_tokens(token_ids: &[i64]) -> String {
        let bytes: Vec<u8> = token_ids.iter()
            .filter(|&&id| id >= 3 && id <= 258)
            .map(|&id| (id - 3) as u8)
            .collect();
        String::from_utf8_lossy(&bytes).into_owned()
    }
}

impl Default for OcrPredictor {
    fn default() -> Self {
        Self::new()
    }
}

impl OcrProvider for OcrPredictor {
    fn recognize_text(&self, page_image: &[u8], width: u32, height: u32) -> pdf_agent_core::Result<Vec<Line>> {
        let _ = self.init_sessions();

        let mut bboxes = Vec::new();
        let img = match image::load_from_memory(page_image) {
            Ok(d) => d.to_rgb8(),
            Err(_) => return Ok(vec![]),
        };

        {
            let mut det_lock = self.detection_session.lock().unwrap();
            if let Some(det) = &mut *det_lock {
                // 1. Preprocess page image for detection (Segformer -> ImageNet norm)
                let resized_det = image::imageops::resize(&img, 1200, 1200, image::imageops::FilterType::Triangle);
                
                let mut input_array_det = Array4::<f32>::zeros((1, 3, 1200, 1200));
                for y in 0..1200 {
                    for x in 0..1200 {
                        let pixel = resized_det.get_pixel(x, y);
                        input_array_det[[0, 0, y as usize, x as usize]] = ((pixel[0] as f32 / 255.0) - 0.485) / 0.229;
                        input_array_det[[0, 1, y as usize, x as usize]] = ((pixel[1] as f32 / 255.0) - 0.456) / 0.224;
                        input_array_det[[0, 2, y as usize, x as usize]] = ((pixel[2] as f32 / 255.0) - 0.406) / 0.225;
                    }
                }

                if let Ok(input_value_det) = Value::from_array(input_array_det) {
                    if let Ok(outputs_det) = det.run(ort::inputs![input_value_det]) {
                        if let Ok(output_tensor_det) = outputs_det[0].try_extract_tensor::<f32>() {
                            let shape_det = &output_tensor_det.0;
                            let data_det = output_tensor_det.1;
                            let shape_slice: &[i64] = &*shape_det;

                            if shape_slice.len() >= 4 {
                                let out_h = shape_slice[2] as usize;
                                let out_w = shape_slice[3] as usize;
                                let grid_size = 40;
                                let step_h = out_h / grid_size;
                                let step_w = out_w / grid_size;
                                
                                for gh in 0..grid_size {
                                    let mut start_w = None;
                                    for gw in 0..grid_size {
                                        let cy = gh * step_h + step_h / 2;
                                        let cx = gw * step_w + step_w / 2;
                                        
                                        let idx = 0 * out_h * out_w + cy * out_w + cx;
                                        let val = data_det[idx];
                                        
                                        if val > 0.0 {
                                            if start_w.is_none() {
                                                start_w = Some(gw);
                                            }
                                        } else if let Some(sw) = start_w {
                                            if gw - sw >= 1 {
                                                let x0 = (sw as f64 / grid_size as f64) * width as f64;
                                                let y0 = (gh as f64 / grid_size as f64) * height as f64;
                                                let x1 = (gw as f64 / grid_size as f64) * width as f64;
                                                let y1 = ((gh + 1) as f64 / grid_size as f64) * height as f64;
                                                bboxes.push(BBox::new(x0.max(0.0), y0.max(0.0), x1.max(0.0), y1.max(0.0)));
                                            }
                                            start_w = None;
                                        }
                                    }
                                    
                                    if let Some(sw) = start_w {
                                        if grid_size - sw >= 1 {
                                            let x0 = (sw as f64 / grid_size as f64) * width as f64;
                                            let y0 = (gh as f64 / grid_size as f64) * height as f64;
                                            let x1 = width as f64;
                                            let y1 = ((gh + 1) as f64 / grid_size as f64) * height as f64;
                                            bboxes.push(BBox::new(x0.max(0.0), y0.max(0.0), x1.max(0.0), y1.max(0.0)));
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

        let mut lines = Vec::new();
        let mut enc_lock = self.recognition_encoder.lock().unwrap();
        let mut dec_lock = self.recognition_decoder.lock().unwrap();

        if enc_lock.is_some() && dec_lock.is_some() {
            let enc = enc_lock.as_mut().unwrap();
            let dec = dec_lock.as_mut().unwrap();

            for bbox in bboxes {
                let crop_x = bbox.x0.max(0.0) as u32;
                let crop_y = bbox.y0.max(0.0) as u32;
                let mut crop_w = ((bbox.x1 - bbox.x0) as u32).min(img.width().saturating_sub(crop_x));
                let mut crop_h = ((bbox.y1 - bbox.y0) as u32).min(img.height().saturating_sub(crop_y));
                
                let pad = 2;
                let crop_x = crop_x.saturating_sub(pad);
                let crop_y = crop_y.saturating_sub(pad);
                crop_w = (crop_w + pad * 2).min(img.width().saturating_sub(crop_x));
                crop_h = (crop_h + pad * 2).min(img.height().saturating_sub(crop_y));

                if crop_w == 0 || crop_h == 0 {
                    continue;
                }

                let crop = image::imageops::crop_imm(&img, crop_x, crop_y, crop_w, crop_h).to_image();
                let resized_rec = image::imageops::resize(&crop, 896, 196, image::imageops::FilterType::Triangle);
                
                let mut input_array_rec = Array4::<f32>::zeros((1, 3, 196, 896));
                for y in 0..196 {
                    for x in 0..896 {
                        let pixel = resized_rec.get_pixel(x, y);
                        input_array_rec[[0, 0, y as usize, x as usize]] = (pixel[0] as f32) / 127.5 - 1.0;
                        input_array_rec[[0, 1, y as usize, x as usize]] = (pixel[1] as f32) / 127.5 - 1.0;
                        input_array_rec[[0, 2, y as usize, x as usize]] = (pixel[2] as f32) / 127.5 - 1.0;
                    }
                }

                let input_value_rec = match Value::from_array(input_array_rec) {
                    Ok(v) => v,
                    Err(_) => continue,
                };

                let outputs_enc = match enc.run(ort::inputs![input_value_rec]) {
                    Ok(o) => o,
                    Err(_) => continue,
                };
                
                let enc_tensor = match outputs_enc[0].try_extract_tensor::<f32>() {
                    Ok(t) => t.1,
                    Err(_) => continue,
                };
                let enc_shape = outputs_enc[0].try_extract_tensor::<f32>().unwrap().0;
                
                let seq_len = enc_shape[1] as usize;
                let mut enc_hidden = Array3::<f32>::zeros((1, seq_len, 1024));
                for i in 0..seq_len {
                    for j in 0..1024 {
                        enc_hidden[[0, i, j]] = enc_tensor[i * 1024 + j];
                    }
                }
                
                let mut input_ids = vec![1i64];
                let max_len = 256;
                
                for _ in 0..max_len {
                    let ids_array = Array2::from_shape_vec((1, input_ids.len()), input_ids.clone()).unwrap();
                    let dec_ids = match Value::from_array(ids_array) {
                        Ok(v) => v,
                        Err(_) => break,
                    };
                    let dec_enc = match Value::from_array(enc_hidden.clone()) {
                        Ok(v) => v,
                        Err(_) => break,
                    };
                    
                    let outputs_dec = match dec.run(ort::inputs![dec_ids, dec_enc]) {
                        Ok(o) => o,
                        Err(_) => break,
                    };
                    let logits_tensor = match outputs_dec[0].try_extract_tensor::<f32>() {
                        Ok(t) => t,
                        Err(_) => break,
                    };
                    
                    let logits_shape = &logits_tensor.0;
                    let logits_data = logits_tensor.1;
                    
                    let cur_seq_len = logits_shape[1] as usize;
                    let vocab_size = logits_shape[2] as usize;
                    
                    let mut max_val = -1e9;
                    let mut next_token = 0;
                    
                    let offset = (cur_seq_len - 1) * vocab_size;
                    for v in 0..vocab_size {
                        let val = logits_data[offset + v];
                        if val > max_val {
                            max_val = val;
                            next_token = v as i64;
                        }
                    }
                    
                    if next_token == 2 || next_token == 1 {
                        break;
                    }
                    input_ids.push(next_token);
                }
                
                let text = Self::decode_tokens(&input_ids);
                if !text.is_empty() {
                    let span = Span::new(text, "Helvetica".to_string(), 11.0, bbox.clone(), vec![]);
                    lines.push(Line::new(vec![span], bbox));
                }
            }
        }

        Ok(lines)
    }
}
