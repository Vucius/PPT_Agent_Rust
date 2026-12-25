use crate::context::pipeline_context::PipelineContext;
use crate::providers::traits::{DocumentProvider, OcrService};
use crate::schema::bbox::BBox;
use crate::schema::line::Line;

pub struct OcrBuilder;

impl OcrBuilder {
    /// Runs full-page OCR at `dpi_ocr` (default 192 DPI) and scales recognized line/span/char
    /// coordinates back into PDF page point space `(0..page_w, 0..page_h)`.
    pub fn build_ocr_lines(
        &self,
        provider: &dyn DocumentProvider,
        ctx: &PipelineContext,
        page_idx: usize,
    ) -> Vec<Line> {
        let Some(ocr_service) = ctx.registry.get::<OcrService>() else {
            return vec![];
        };

        let dpi = ctx.config.models.dpi_ocr.max(96);
        let Ok(page_image) = provider.render_page(page_idx, dpi) else {
            return vec![];
        };
        if page_image.width == 0 || page_image.height == 0 {
            return vec![];
        }

        let Ok(ocr_lines) =
            ocr_service.recognize_text(&page_image.bytes, page_image.width, page_image.height)
        else {
            return vec![];
        };

        let (page_w, page_h) = provider
            .page_size(page_idx)
            .unwrap_or((page_image.width as f64, page_image.height as f64));
        let full_region = BBox::new(0.0, 0.0, page_w, page_h);

        Self::map_lines_to_region(ocr_lines, page_image.width, page_image.height, full_region)
    }

    /// Crops ONLY the specified `region` (in PDF page points) at `dpi_ocr` (192 DPI),
    /// runs OCR on that cropped snippet, and projects coordinates back onto the page.
    pub fn build_region_ocr_lines(
        &self,
        provider: &dyn DocumentProvider,
        ctx: &PipelineContext,
        page_idx: usize,
        region: BBox,
    ) -> Vec<Line> {
        let Some(ocr_service) = ctx.registry.get::<OcrService>() else {
            return vec![];
        };

        let dpi = ctx.config.models.dpi_ocr.max(96);
        let Ok((crop_img, clamped_region)) = provider.render_region(page_idx, region, dpi, 4.0)
        else {
            return vec![];
        };
        if crop_img.width == 0 || crop_img.height == 0 {
            return vec![];
        }

        let Ok(ocr_lines) =
            ocr_service.recognize_text(&crop_img.bytes, crop_img.width, crop_img.height)
        else {
            return vec![];
        };

        Self::map_lines_to_region(ocr_lines, crop_img.width, crop_img.height, clamped_region)
    }

    fn map_lines_to_region(
        mut lines: Vec<Line>,
        img_w: u32,
        img_h: u32,
        region_pts: BBox,
    ) -> Vec<Line> {
        if img_w == 0 || img_h == 0 {
            return lines;
        }
        let sx = region_pts.width().max(1.0) / img_w as f64;
        let sy = region_pts.height().max(1.0) / img_h as f64;
        let ox = region_pts.x0;
        let oy = region_pts.y0;

        let map_box = |b: BBox| -> BBox {
            BBox::new(ox + b.x0 * sx, oy + b.y0 * sy, ox + b.x1 * sx, oy + b.y1 * sy)
        };

        for line in &mut lines {
            line.bbox = map_box(line.bbox);
            for span in &mut line.spans {
                span.bbox = map_box(span.bbox);
                span.font_size = (span.bbox.height() * 0.80).clamp(8.0, 36.0);
                for ch in &mut span.chars {
                    ch.bbox = map_box(ch.bbox);
                }
            }
        }
        lines
    }
}
