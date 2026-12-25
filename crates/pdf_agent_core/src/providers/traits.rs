use crate::error::Result;
use crate::schema::bbox::BBox;
use crate::schema::line::Line;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone)]
pub struct PageImage {
    pub width: u32,
    pub height: u32,
    pub bytes: Vec<u8>,
}

impl PageImage {
    /// Crops a sub-region out of a raw RGBA `PageImage` using coordinates in PDF page space
    /// `(0..page_w, 0..page_h)` with optional point padding `pad_pts`.
    /// Returns the cropped `PageImage` and the clamped `BBox` in page point space.
    pub fn crop_rgba(
        &self,
        page_w: f64,
        page_h: f64,
        region: BBox,
        pad_pts: f64,
    ) -> Option<(PageImage, BBox)> {
        let expected_len = (self.width as usize)
            .saturating_mul(self.height as usize)
            .saturating_mul(4);
        if self.width == 0
            || self.height == 0
            || page_w <= 0.0
            || page_h <= 0.0
            || self.bytes.len() != expected_len
        {
            return None;
        }

        let rx0 = (region.x0.min(region.x1) - pad_pts).clamp(0.0, page_w);
        let ry0 = (region.y0.min(region.y1) - pad_pts).clamp(0.0, page_h);
        let rx1 = (region.x0.max(region.x1) + pad_pts).clamp(0.0, page_w);
        let ry1 = (region.y0.max(region.y1) + pad_pts).clamp(0.0, page_h);

        let scale_x = self.width as f64 / page_w;
        let scale_y = self.height as f64 / page_h;

        let px0 = (rx0 * scale_x).floor().max(0.0) as u32;
        let py0 = (ry0 * scale_y).floor().max(0.0) as u32;
        let px1 = ((rx1 * scale_x).ceil() as u32).min(self.width);
        let py1 = ((ry1 * scale_y).ceil() as u32).min(self.height);

        if px1 <= px0 || py1 <= py0 {
            return None;
        }

        let crop_w = px1 - px0;
        let crop_h = py1 - py0;
        let mut out = Vec::with_capacity((crop_w as usize) * (crop_h as usize) * 4);
        let row_stride = (self.width as usize) * 4;
        let copy_bytes = (crop_w as usize) * 4;

        for y in py0..py1 {
            let start = (y as usize) * row_stride + (px0 as usize) * 4;
            out.extend_from_slice(&self.bytes[start..start + copy_bytes]);
        }

        let clamped_pts = BBox::new(
            px0 as f64 / scale_x,
            py0 as f64 / scale_y,
            px1 as f64 / scale_x,
            py1 as f64 / scale_y,
        );

        Some((
            PageImage {
                width: crop_w,
                height: crop_h,
                bytes: out,
            },
            clamped_pts,
        ))
    }

    /// Returns a display copy of this RGBA `PageImage` with translucent bounding-box highlights
    /// drawn for low-confidence blocks (`review_boxes`, amber) and the currently selected block
    /// (`selected_box`, primary blue).
    pub fn with_block_overlays(
        &self,
        page_w: f64,
        page_h: f64,
        review_boxes: &[BBox],
        selected_box: Option<BBox>,
    ) -> PageImage {
        let expected_len = (self.width as usize)
            .saturating_mul(self.height as usize)
            .saturating_mul(4);
        if self.width == 0
            || self.height == 0
            || page_w <= 0.0
            || page_h <= 0.0
            || self.bytes.len() != expected_len
            || (review_boxes.is_empty() && selected_box.is_none())
        {
            return self.clone();
        }

        let mut out = self.bytes.clone();
        let sx = self.width as f64 / page_w;
        let sy = self.height as f64 / page_h;

        // Amber highlight for low-confidence blocks needing human review
        for rbox in review_boxes {
            Self::draw_overlay_rect(
                &mut out,
                self.width,
                self.height,
                rbox,
                sx,
                sy,
                [243, 156, 18],
                24,
                2,
            );
        }

        // Crisp primary-blue highlight for the user's active selected block
        if let Some(ref sbox) = selected_box {
            Self::draw_overlay_rect(
                &mut out,
                self.width,
                self.height,
                sbox,
                sx,
                sy,
                [100, 149, 237],
                38,
                3,
            );
        }

        PageImage {
            width: self.width,
            height: self.height,
            bytes: out,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_overlay_rect(
        buf: &mut [u8],
        img_w: u32,
        img_h: u32,
        bbox: &BBox,
        sx: f64,
        sy: f64,
        rgb: [u8; 3],
        fill_alpha: u16,
        border_px: u32,
    ) {
        let x0 = ((bbox.x0.min(bbox.x1).max(0.0) * sx).floor() as u32).min(img_w);
        let y0 = ((bbox.y0.min(bbox.y1).max(0.0) * sy).floor() as u32).min(img_h);
        let x1 = ((bbox.x0.max(bbox.x1).max(0.0) * sx).ceil() as u32).min(img_w);
        let y1 = ((bbox.y0.max(bbox.y1).max(0.0) * sy).ceil() as u32).min(img_h);

        if x1 <= x0 || y1 <= y0 {
            return;
        }

        let border_alpha: u16 = 220;
        for y in y0..y1 {
            let on_y_border = (y - y0) < border_px || (y1 - 1 - y) < border_px;
            for x in x0..x1 {
                let on_x_border = (x - x0) < border_px || (x1 - 1 - x) < border_px;
                let alpha = if on_x_border || on_y_border {
                    border_alpha
                } else {
                    fill_alpha
                };
                let idx = ((y as usize) * (img_w as usize) + (x as usize)) * 4;
                let inv = 255u16.saturating_sub(alpha);
                buf[idx] = (((buf[idx] as u16 * inv) + (rgb[0] as u16 * alpha)) / 255) as u8;
                buf[idx + 1] =
                    (((buf[idx + 1] as u16 * inv) + (rgb[1] as u16 * alpha)) / 255) as u8;
                buf[idx + 2] =
                    (((buf[idx + 2] as u16 * inv) + (rgb[2] as u16 * alpha)) / 255) as u8;
                buf[idx + 3] = 255;
            }
        }
    }
}

pub trait DocumentProvider: Send + Sync {
    fn page_count(&self) -> Result<usize>;
    fn page_size(&self, page_index: usize) -> Result<(f64, f64)>;
    fn render_page(&self, page_index: usize, dpi: u32) -> Result<PageImage>;
    fn extract_native_text(&self, page_index: usize) -> Result<Vec<Line>>;

    /// Renders and crops a specific region (in page PDF point coordinates) at `dpi`.
    fn render_region(
        &self,
        page_index: usize,
        region: BBox,
        dpi: u32,
        pad_pts: f64,
    ) -> Result<(PageImage, BBox)> {
        let (page_w, page_h) = self.page_size(page_index)?;
        let full = self.render_page(page_index, dpi)?;
        full.crop_rgba(page_w, page_h, region, pad_pts).ok_or_else(|| {
            crate::error::Error::Pdf(format!(
                "Invalid crop region {:?} on page {}",
                region, page_index
            ))
        })
    }
}

use crate::schema::block::Block;
use std::sync::Arc;

pub trait OcrProvider: Send + Sync {
    fn recognize_text(&self, page_image: &[u8], width: u32, height: u32) -> Result<Vec<Line>>;
}

pub struct OcrService {
    provider: Arc<dyn OcrProvider>,
}

impl OcrService {
    pub fn new(provider: Arc<dyn OcrProvider>) -> Self {
        Self { provider }
    }
    pub fn recognize_text(&self, page_image: &[u8], width: u32, height: u32) -> Result<Vec<Line>> {
        self.provider.recognize_text(page_image, width, height)
    }
}

pub trait LayoutProvider: Send + Sync {
    fn detect_layout(&self, page_image: &[u8], width: u32, height: u32) -> Result<Vec<Block>>;
}

pub struct LayoutService {
    provider: Arc<dyn LayoutProvider>,
}

impl LayoutService {
    pub fn new(provider: Arc<dyn LayoutProvider>) -> Self {
        Self { provider }
    }
    pub fn detect_layout(&self, page_image: &[u8], width: u32, height: u32) -> Result<Vec<Block>> {
        self.provider.detect_layout(page_image, width, height)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct LlmImage {
    pub mime_type: String,
    pub data_base64: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct LlmRequest {
    pub system_prompt: Option<String>,
    pub user_prompt: String,
    pub temperature: Option<f32>,
    pub max_tokens: Option<usize>,
    pub json_mode: bool,
    #[serde(default)]
    pub images: Vec<LlmImage>,
}

#[async_trait::async_trait]
pub trait LlmService: Send + Sync {
    async fn complete(&self, request: LlmRequest) -> Result<String>;
    async fn complete_json(&self, request: LlmRequest) -> Result<serde_json::Value>;
}

pub struct LlmServiceWrapper {
    pub service: Arc<dyn LlmService>,
}

impl LlmServiceWrapper {
    pub fn new(service: Arc<dyn LlmService>) -> Self {
        Self { service }
    }
}
