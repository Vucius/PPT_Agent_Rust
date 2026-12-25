use crate::error::Result;
use crate::native_text::NativeTextExtractor;
use crate::page_cache::PageCache;
use lopdf::{Document as LopdfDoc, Object, ObjectId};
use pdf_agent_core::providers::traits::{DocumentProvider, PageImage};
use pdf_agent_core::schema::line::Line;
use std::path::Path;
use std::sync::Mutex;

pub struct PdfProvider {
    doc: LopdfDoc,
    file_path: std::path::PathBuf,
    render_cache: Mutex<PageCache>,
}

impl PdfProvider {
    pub fn open<P: AsRef<Path>>(path: P) -> Result<Self> {
        let doc = LopdfDoc::load(path.as_ref())?;
        Ok(Self {
            doc,
            file_path: path.as_ref().to_path_buf(),
            // Small LRU cache (4 entries) avoids re-rasterizing the same 192-DPI page
            // when cropping multiple embedded scanned tables/equations on one page.
            render_cache: Mutex::new(PageCache::new(4)),
        })
    }

    fn resolve_object<'a>(doc: &'a LopdfDoc, obj: &'a Object) -> Option<&'a Object> {
        match obj {
            Object::Reference(id) => doc.get_object(*id).ok(),
            other => Some(other),
        }
    }

    fn parse_pdf_box(doc: &LopdfDoc, obj: &Object) -> Option<(f64, f64)> {
        let resolved = Self::resolve_object(doc, obj)?;
        let arr = resolved.as_array().ok()?;
        if arr.len() < 4 {
            return None;
        }
        let num = |o: &Object| -> Option<f64> {
            match Self::resolve_object(doc, o)? {
                Object::Real(f) => Some(*f as f64),
                Object::Integer(i) => Some(*i as f64),
                _ => None,
            }
        };
        let x0 = num(&arr[0])?;
        let y0 = num(&arr[1])?;
        let x1 = num(&arr[2])?;
        let y1 = num(&arr[3])?;
        let w = (x1 - x0).abs();
        let h = (y1 - y0).abs();
        if w > 1.0 && h > 1.0 {
            Some((w, h))
        } else {
            None
        }
    }

    /// Resolves effective page dimensions by checking `CropBox` then `MediaBox`,
    /// walking up the PDF `Parent` page-tree nodes for inherited boxes.
    fn resolve_page_dimensions(doc: &LopdfDoc, start_page_id: ObjectId) -> (f64, f64) {
        let mut current_id = Some(start_page_id);
        let mut hops = 0usize;

        while let Some(id) = current_id {
            if hops >= 16 {
                break;
            }
            hops += 1;

            let Ok(dict) = doc.get_object(id).and_then(|o| o.as_dict()) else {
                break;
            };

            if let Ok(crop_obj) = dict.get(b"CropBox") {
                if let Some(dims) = Self::parse_pdf_box(doc, crop_obj) {
                    return dims;
                }
            }
            if let Ok(media_obj) = dict.get(b"MediaBox") {
                if let Some(dims) = Self::parse_pdf_box(doc, media_obj) {
                    return dims;
                }
            }

            current_id = dict
                .get(b"Parent")
                .ok()
                .and_then(|p| p.as_reference().ok());
        }

        (595.0, 842.0)
    }
}

impl DocumentProvider for PdfProvider {
    fn page_count(&self) -> pdf_agent_core::Result<usize> {
        Ok(self.doc.get_pages().len())
    }

    fn page_size(&self, page_index: usize) -> pdf_agent_core::Result<(f64, f64)> {
        let page_num = (page_index + 1) as u32;
        let page_id = self.doc.page_iter().nth(page_index).ok_or_else(|| {
            pdf_agent_core::error::Error::Pdf(format!("Page {} not found", page_num))
        })?;

        Ok(Self::resolve_page_dimensions(&self.doc, page_id))
    }

    fn render_page(&self, page_index: usize, dpi: u32) -> pdf_agent_core::Result<PageImage> {
        {
            let mut cache = self.render_cache.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(cached) = cache.get(page_index, dpi) {
                return Ok(cached.clone());
            }
        }

        let rendered = crate::page_render::render_pdf_page(&self.file_path, page_index, dpi)
            .map_err(|e| pdf_agent_core::error::Error::Pdf(e.to_string()))?;

        {
            let mut cache = self.render_cache.lock().unwrap_or_else(|e| e.into_inner());
            cache.insert(page_index, dpi, rendered.clone());
        }

        Ok(rendered)
    }

    fn extract_native_text(&self, page_index: usize) -> pdf_agent_core::Result<Vec<Line>> {
        // Prefer PDFium's C++ text engine (full CJK CIDFont, ToUnicode CMap, CTM font scaling).
        // Fall back cleanly to lopdf content-stream parsing when PDFium library is absent.
        if let Ok(pdfium_lines) =
            NativeTextExtractor::extract_page_text_pdfium(&self.file_path, page_index)
        {
            return Ok(pdfium_lines);
        }

        let page_num = (page_index + 1) as u32;
        let (_, height) = self.page_size(page_index)?;
        let lines = NativeTextExtractor::extract_page_text(&self.doc, page_num, height)
            .map_err(|e| pdf_agent_core::error::Error::Pdf(e.to_string()))?;
        Ok(lines)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_integer_letter_mediabox() {
        let doc = LopdfDoc::with_version("1.5");
        let letter_box = Object::Array(vec![
            Object::Integer(0),
            Object::Integer(0),
            Object::Integer(612),
            Object::Integer(792),
        ]);
        assert_eq!(PdfProvider::parse_pdf_box(&doc, &letter_box), Some((612.0, 792.0)));
    }
}
