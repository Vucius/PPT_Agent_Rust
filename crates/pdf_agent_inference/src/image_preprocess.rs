use crate::error::{InferenceError, Result};
use image::RgbImage;
use ndarray::Array4;

pub const IMAGENET_MEAN: [f32; 3] = [0.485, 0.456, 0.406];
pub const IMAGENET_STD: [f32; 3] = [0.229, 0.224, 0.225];

pub fn decode_image(raw_bytes: &[u8]) -> Result<RgbImage> {
    image::load_from_memory(raw_bytes)
        .map(|d| d.to_rgb8())
        .map_err(|e| InferenceError::ImageError(format!("{}", e)))
}

pub fn resize_image(img: &RgbImage, target_w: u32, target_h: u32) -> RgbImage {
    image::imageops::resize(img, target_w, target_h, image::imageops::FilterType::Triangle)
}

pub fn normalize_to_nchw(
    img: &RgbImage,
    target_h: u32,
    target_w: u32,
) -> Array4<f32> {
    let resized = if img.width() != target_w || img.height() != target_h {
        resize_image(img, target_w, target_h)
    } else {
        img.clone()
    };

    let mut array = Array4::<f32>::zeros((1, 3, target_h as usize, target_w as usize));
    for y in 0..target_h {
        for x in 0..target_w {
            let pixel = resized.get_pixel(x, y);
            array[[0, 0, y as usize, x as usize]] = ((pixel[0] as f32 / 255.0) - IMAGENET_MEAN[0]) / IMAGENET_STD[0];
            array[[0, 1, y as usize, x as usize]] = ((pixel[1] as f32 / 255.0) - IMAGENET_MEAN[1]) / IMAGENET_STD[1];
            array[[0, 2, y as usize, x as usize]] = ((pixel[2] as f32 / 255.0) - IMAGENET_MEAN[2]) / IMAGENET_STD[2];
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
}
