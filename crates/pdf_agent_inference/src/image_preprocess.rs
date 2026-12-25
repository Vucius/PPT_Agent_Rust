use crate::error::{InferenceError, Result};
use image::{DynamicImage, RgbImage, RgbaImage};
use ndarray::Array4;
use pdf_agent_core::schema::bbox::BBox;

pub const IMAGENET_MEAN: [f32; 3] = [0.485, 0.456, 0.406];
pub const IMAGENET_STD: [f32; 3] = [0.229, 0.224, 0.225];

pub fn decode_image(raw_bytes: &[u8]) -> Result<RgbImage> {
    image::load_from_memory(raw_bytes)
        .map(|d| d.to_rgb8())
        .map_err(|e| InferenceError::ImageError(format!("{}", e)))
}

/// Decodes a `PageImage` byte slice that may contain either raw RGBA pixels
/// (`width * height * 4` bytes from PDFium), raw RGB pixels (`width * height * 3`),
/// or encoded PNG/JPEG image bytes.
pub fn decode_page_image(raw_bytes: &[u8], width: u32, height: u32) -> Result<RgbImage> {
    if width > 0 && height > 0 {
        let pixel_count = (width as usize).saturating_mul(height as usize);
        if raw_bytes.len() == pixel_count.saturating_mul(4) {
            let rgba = RgbaImage::from_raw(width, height, raw_bytes.to_vec()).ok_or_else(|| {
                InferenceError::ImageError("Invalid raw RGBA buffer dimensions".to_string())
            })?;
            return Ok(DynamicImage::ImageRgba8(rgba).to_rgb8());
        }
        if raw_bytes.len() == pixel_count.saturating_mul(3) {
            return RgbImage::from_raw(width, height, raw_bytes.to_vec()).ok_or_else(|| {
                InferenceError::ImageError("Invalid raw RGB buffer dimensions".to_string())
            });
        }
    }

    decode_image(raw_bytes)
}

pub fn resize_image(img: &RgbImage, target_w: u32, target_h: u32) -> RgbImage {
    image::imageops::resize(img, target_w, target_h, image::imageops::FilterType::Triangle)
}

/// Crops an `RgbImage` using a bounding box expressed in target space `(0..space_w, 0..space_h)`.
/// Returns the cropped image along with the clamped bounding box in that same coordinate space.
pub fn crop_region_rgb(
    img: &RgbImage,
    bbox: &BBox,
    space_w: f64,
    space_h: f64,
    pad_px: u32,
) -> Option<(RgbImage, BBox)> {
    if img.width() == 0 || img.height() == 0 || space_w <= 0.0 || space_h <= 0.0 {
        return None;
    }

    let scale_x = img.width() as f64 / space_w;
    let scale_y = img.height() as f64 / space_h;

    let raw_x0 = (bbox.x0.min(bbox.x1).max(0.0) * scale_x).floor() as u32;
    let raw_y0 = (bbox.y0.min(bbox.y1).max(0.0) * scale_y).floor() as u32;
    let raw_x1 = (bbox.x0.max(bbox.x1).max(0.0) * scale_x).ceil() as u32;
    let raw_y1 = (bbox.y0.max(bbox.y1).max(0.0) * scale_y).ceil() as u32;

    let x0 = raw_x0.saturating_sub(pad_px).min(img.width());
    let y0 = raw_y0.saturating_sub(pad_px).min(img.height());
    let x1 = raw_x1.saturating_add(pad_px).min(img.width());
    let y1 = raw_y1.saturating_add(pad_px).min(img.height());

    if x1 <= x0 || y1 <= y0 {
        return None;
    }

    let cropped = image::imageops::crop_imm(img, x0, y0, x1 - x0, y1 - y0).to_image();
    let clamped_bbox = BBox::new(
        x0 as f64 / scale_x,
        y0 as f64 / scale_y,
        x1 as f64 / scale_x,
        y1 as f64 / scale_y,
    );
    Some((cropped, clamped_bbox))
}

/// Resizes and converts an `RgbImage` to `[1, 3, H, W]` in `[0.0, 1.0]` RGB float space
/// (expected by PaddleDetection RT-DETR / PP-DocLayout-L / YOLO object detectors).
pub fn normalize_unit_rgb_nchw(img: &RgbImage, target_h: u32, target_w: u32) -> Array4<f32> {
    let resized = if img.width() != target_w || img.height() != target_h {
        resize_image(img, target_w, target_h)
    } else {
        img.clone()
    };

    let mut array = Array4::<f32>::zeros((1, 3, target_h as usize, target_w as usize));
    for y in 0..target_h {
        for x in 0..target_w {
            let pixel = resized.get_pixel(x, y);
            array[[0, 0, y as usize, x as usize]] = pixel[0] as f32 / 255.0;
            array[[0, 1, y as usize, x as usize]] = pixel[1] as f32 / 255.0;
            array[[0, 2, y as usize, x as usize]] = pixel[2] as f32 / 255.0;
        }
    }
    array
}

/// Resizes and applies ImageNet normalization in BGR channel order `[1, 3, H, W]`
/// (matches official PaddleOCR `PP-OCRv5_mobile_det` `img_mode: BGR` spec).
pub fn normalize_bgr_imagenet_nchw(img: &RgbImage, target_h: u32, target_w: u32) -> Array4<f32> {
    let resized = if img.width() != target_w || img.height() != target_h {
        resize_image(img, target_w, target_h)
    } else {
        img.clone()
    };

    let mut array = Array4::<f32>::zeros((1, 3, target_h as usize, target_w as usize));
    for y in 0..target_h {
        for x in 0..target_w {
            let pixel = resized.get_pixel(x, y);
            // Channel order: B, G, R
            array[[0, 0, y as usize, x as usize]] =
                ((pixel[2] as f32 / 255.0) - IMAGENET_MEAN[0]) / IMAGENET_STD[0];
            array[[0, 1, y as usize, x as usize]] =
                ((pixel[1] as f32 / 255.0) - IMAGENET_MEAN[1]) / IMAGENET_STD[1];
            array[[0, 2, y as usize, x as usize]] =
                ((pixel[0] as f32 / 255.0) - IMAGENET_MEAN[2]) / IMAGENET_STD[2];
        }
    }
    array
}

pub fn normalize_to_nchw(img: &RgbImage, target_h: u32, target_w: u32) -> Array4<f32> {
    let resized = if img.width() != target_w || img.height() != target_h {
        resize_image(img, target_w, target_h)
    } else {
        img.clone()
    };

    let mut array = Array4::<f32>::zeros((1, 3, target_h as usize, target_w as usize));
    for y in 0..target_h {
        for x in 0..target_w {
            let pixel = resized.get_pixel(x, y);
            array[[0, 0, y as usize, x as usize]] =
                ((pixel[0] as f32 / 255.0) - IMAGENET_MEAN[0]) / IMAGENET_STD[0];
            array[[0, 1, y as usize, x as usize]] =
                ((pixel[1] as f32 / 255.0) - IMAGENET_MEAN[1]) / IMAGENET_STD[1];
            array[[0, 2, y as usize, x as usize]] =
                ((pixel[2] as f32 / 255.0) - IMAGENET_MEAN[2]) / IMAGENET_STD[2];
        }
    }
    array
}

/// Aspect-ratio-preserving preprocess for lightweight CTC OCR recognition models
/// (matches official `PP-OCRv5_mobile_rec`: BGR order, `[1, 3, 48, W]`, normalized to `[-1, 1]`).
pub fn normalize_ctc_line_nchw(img: &RgbImage, target_h: u32, max_w: u32) -> Array4<f32> {
    let safe_h = target_h.max(8);
    let aspect = if img.height() > 0 {
        img.width() as f32 / img.height() as f32
    } else {
        1.0
    };
    let scaled_w = ((safe_h as f32 * aspect).ceil() as u32).clamp(16, max_w.max(32));
    // Pad width up to a multiple of 8 for conv/attention stride compatibility.
    let padded_w = (scaled_w.div_ceil(8) * 8).min(max_w.max(32));

    let resized = resize_image(img, scaled_w.min(padded_w), safe_h);
    let mut array = Array4::<f32>::zeros((1, 3, safe_h as usize, padded_w as usize));

    for y in 0..resized.height() {
        for x in 0..resized.width() {
            let pixel = resized.get_pixel(x, y);
            // Official PP-OCRv5 RecResizeImg expects BGR channels in [-1, 1]
            array[[0, 0, y as usize, x as usize]] = (pixel[2] as f32 / 255.0 - 0.5) / 0.5;
            array[[0, 1, y as usize, x as usize]] = (pixel[1] as f32 / 255.0 - 0.5) / 0.5;
            array[[0, 2, y as usize, x as usize]] = (pixel[0] as f32 / 255.0 - 0.5) / 0.5;
        }
    }

    array
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_normalize_to_nchw_dimensions() {
        let img = RgbImage::new(100, 100);
        let tensor = normalize_to_nchw(&img, 64, 64);
        assert_eq!(tensor.shape(), &[1, 3, 64, 64]);
    }

    #[test]
    fn test_decode_raw_rgba_page_image() {
        let rgba_bytes = vec![200u8; 16 * 12 * 4];
        let decoded = decode_page_image(&rgba_bytes, 16, 12);
        assert!(decoded.is_ok());
        let rgb = decoded.expect("valid rgb");
        assert_eq!(rgb.dimensions(), (16, 12));
        assert_eq!(rgb.get_pixel(0, 0).0, [200, 200, 200]);
    }

    #[test]
    fn test_crop_region_and_ctc_norm() {
        let img = RgbImage::new(200, 100);
        let bbox = BBox::new(20.0, 10.0, 120.0, 30.0);
        let (crop, clamped) = crop_region_rgb(&img, &bbox, 200.0, 100.0, 2).expect("valid crop");
        assert_eq!(crop.width(), 104);
        assert_eq!(crop.height(), 24);
        assert!(clamped.x0 <= 20.0 && clamped.x1 >= 120.0);

        let rec_tensor = normalize_ctc_line_nchw(&crop, 48, 320);
        assert_eq!(rec_tensor.shape()[0], 1);
        assert_eq!(rec_tensor.shape()[1], 3);
        assert_eq!(rec_tensor.shape()[2], 48);
        assert!(rec_tensor.shape()[3] >= 208 && rec_tensor.shape()[3] <= 320);
    }
}
