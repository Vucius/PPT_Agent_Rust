use crate::error::{Error, Result};
use image::{DynamicImage, ImageOutputFormat, RgbaImage};
use pdf_agent_core::providers::traits::PageImage;
use std::io::Cursor;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RenderDpi {
    Layout = 96,
    Preview = 150,
    Ocr = 192,
}

impl RenderDpi {
    pub fn value(&self) -> u32 {
        *self as u32
    }
}

/// Encodes a raw RGBA `PageImage` into PNG bytes for multimodal LLM inspection.
pub fn encode_page_image_png(page_image: &PageImage) -> Result<Vec<u8>> {
    let rgba = RgbaImage::from_raw(
        page_image.width,
        page_image.height,
        page_image.bytes.clone(),
    )
    .ok_or_else(|| Error::Processing("Invalid RGBA buffer size for PNG encoding".to_string()))?;

    let mut png_bytes = Vec::new();
    DynamicImage::ImageRgba8(rgba)
        .write_to(&mut Cursor::new(&mut png_bytes), ImageOutputFormat::Png)
        .map_err(|e| Error::Processing(format!("PNG encoding error: {}", e)))?;

    Ok(png_bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_encode_page_image_png() {
        let img = PageImage {
            width: 8,
            height: 6,
            bytes: vec![255u8; 8 * 6 * 4],
        };
        let png = encode_page_image_png(&img).expect("png encoded");
        // PNG magic header: 89 50 4E 47 0D 0A 1A 0A
        assert!(png.starts_with(&[0x89, 0x50, 0x4E, 0x47]));
    }
}
