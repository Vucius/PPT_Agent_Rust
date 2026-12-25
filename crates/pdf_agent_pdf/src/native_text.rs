use crate::error::Result;
use crate::pdfium_backend::get_pdfium;
use lopdf::content::Content;
use lopdf::{Document as LopdfDoc, Object};
use pdf_agent_core::schema::bbox::BBox;
use pdf_agent_core::schema::char::Char;
use pdf_agent_core::schema::line::Line;
use pdf_agent_core::schema::span::Span;
use pdfium_render::prelude::PdfFontWeight;
use std::path::Path;

pub struct NativeTextExtractor;

impl NativeTextExtractor {
    /// Extracts native PDF text using PDFium's C++ text engine, handling CIDFonts,
    /// `ToUnicode` CMaps, CJK encodings, CTM text scaling, and exact glyph bounding boxes.
    pub fn extract_page_text_pdfium(file_path: &Path, page_index: usize) -> Result<Vec<Line>> {
        let pdfium = get_pdfium().map_err(crate::error::Error::Processing)?;
        let path_str = file_path.to_str().ok_or_else(|| {
            crate::error::Error::Processing("Invalid PDF file path encoding".to_string())
        })?;
        let doc = pdfium
            .load_pdf_from_file(path_str, None)
            .map_err(|e| crate::error::Error::Processing(format!("PDFium load error: {:?}", e)))?;

        let pages = doc.pages();
        if page_index >= pages.len() as usize {
            return Err(crate::error::Error::PageOutOfBounds(page_index));
        }

        let page = pages
            .get(page_index as u16)
            .map_err(|e| crate::error::Error::Processing(format!("PDFium page error: {:?}", e)))?;
        let page_w = page.width().value as f64;
        let page_h = page.height().value as f64;

        let text_page = page
            .text()
            .map_err(|e| crate::error::Error::Processing(format!("PDFium text error: {:?}", e)))?;

        struct RawGlyph {
            ch: char,
            bbox: BBox,
            font_name: String,
            font_size: f64,
        }

        let mut glyphs: Vec<RawGlyph> = Vec::new();
        for text_char in text_page.chars().iter() {
            let Some(ch) = text_char.unicode_char() else {
                continue;
            };
            if ch == '\0' || ch == '\r' || ch == '\n' {
                continue;
            }
            let rect = match text_char.loose_bounds().or_else(|_| text_char.tight_bounds()) {
                Ok(r) => r,
                Err(_) => continue,
            };

            let x0 = (rect.left().value as f64).clamp(0.0, page_w);
            let x1 = (rect.right().value as f64).clamp(0.0, page_w);
            let y0 = (page_h - rect.top().value as f64).clamp(0.0, page_h);
            let y1 = (page_h - rect.bottom().value as f64).clamp(0.0, page_h);
            let (y0, y1) = if y0 <= y1 { (y0, y1) } else { (y1, y0) };
            let (x0, x1) = if x0 <= x1 { (x0, x1) } else { (x1, x0) };

            let mut font_name = text_char.font_name();
            if font_name.is_empty() {
                font_name = "Unknown".to_string();
            }
            let is_bold_weight = matches!(
                text_char.font_weight(),
                Some(
                    PdfFontWeight::Weight600
                        | PdfFontWeight::Weight700Bold
                        | PdfFontWeight::Weight800
                        | PdfFontWeight::Weight900
                )
            );
            if (is_bold_weight || text_char.font_is_bold_reenforced())
                && !font_name.to_ascii_lowercase().contains("bold")
            {
                font_name.push_str("-Bold");
            }

            let raw_size = text_char.scaled_font_size().value as f64;
            let font_size = if raw_size > 1.0 && raw_size < 144.0 {
                raw_size
            } else {
                (y1 - y0).clamp(8.0, 48.0)
            };

            glyphs.push(RawGlyph {
                ch,
                bbox: BBox::new(x0, y0, x1.max(x0 + 0.5), y1.max(y0 + 1.0)),
                font_name,
                font_size,
            });
        }

        if glyphs.is_empty() {
            return Ok(Vec::new());
        }

        // Group glyphs into visual lines (preserving reading order when Y is close)
        let mut line_groups: Vec<Vec<RawGlyph>> = Vec::new();
        for g in glyphs {
            let gy_mid = (g.bbox.y0 + g.bbox.y1) * 0.5;
            let gx0 = g.bbox.x0;
            let gx1 = g.bbox.x1;
            let gsize = g.font_size;
            let mut pending = Some(g);

            if let Some(last_line) = line_groups.last_mut() {
                if let Some(prev) = last_line.last() {
                    let prev_y_mid = (prev.bbox.y0 + prev.bbox.y1) * 0.5;
                    let tol = (prev.font_size.max(gsize) * 0.55).max(5.0);
                    if (gy_mid - prev_y_mid).abs() <= tol
                        && gx0 + prev.font_size * 0.8 >= prev.bbox.x0
                    {
                        if let Some(item) = pending.take() {
                            last_line.push(item);
                        }
                    }
                }
            }

            if pending.is_some() {
                for group in line_groups.iter_mut().rev().take(6) {
                    if let Some(first) = group.first() {
                        let row_y = (first.bbox.y0 + first.bbox.y1) * 0.5;
                        let tol = (first.font_size.max(gsize) * 0.45).max(4.5);
                        if (gy_mid - row_y).abs() <= tol {
                            let max_x1 = group.iter().map(|it| it.bbox.x1).fold(0.0f64, f64::max);
                            let min_x0 = group
                                .iter()
                                .map(|it| it.bbox.x0)
                                .fold(f64::INFINITY, f64::min);
                            let horiz_gap = if gx0 >= max_x1 {
                                gx0 - max_x1
                            } else if min_x0 >= gx1 {
                                min_x0 - gx1
                            } else {
                                0.0
                            };
                            if horiz_gap <= 18.0 {
                                if let Some(item) = pending.take() {
                                    group.push(item);
                                }
                                break;
                            }
                        }
                    }
                }
            }

            if let Some(item) = pending {
                line_groups.push(vec![item]);
            }
        }

        let mut lines: Vec<Line> = Vec::with_capacity(line_groups.len());
        for mut group in line_groups {
            group.sort_by(|a, b| {
                a.bbox
                    .x0
                    .partial_cmp(&b.bbox.x0)
                    .unwrap_or(std::cmp::Ordering::Equal)
            });

            // Split a visual line into `Span`s when horizontal gap exceeds cell/column spacing
            // or font style changes noticeably.
            let mut spans: Vec<Span> = Vec::new();
            let mut cur_chars: Vec<Char> = Vec::new();
            let mut cur_text = String::new();
            let mut cur_font = group[0].font_name.clone();
            let mut cur_size = group[0].font_size;
            let mut cur_bbox = group[0].bbox;
            let mut prev_x1 = group[0].bbox.x0;

            for g in group {
                let gap = g.bbox.x0 - prev_x1;
                let cell_gap_thresh = (cur_size * 0.90).max(9.0);
                let style_changed = (g.font_size - cur_size).abs() > 1.5;

                if !cur_text.is_empty() && (gap >= cell_gap_thresh || style_changed) {
                    let trimmed = crate::text_normalizer::normalize_text(&cur_text);
                    if !trimmed.is_empty() {
                        spans.push(Span::new(
                            trimmed,
                            cur_font.clone(),
                            cur_size,
                            cur_bbox,
                            std::mem::take(&mut cur_chars),
                        ));
                    } else {
                        cur_chars.clear();
                    }
                    cur_text.clear();
                    cur_font = g.font_name.clone();
                    cur_size = g.font_size;
                    cur_bbox = g.bbox;
                } else if !cur_text.is_empty() {
                    // Insert an explicit ASCII space when PDFium glyphs have a word-spacing gap
                    // without an explicit space character.
                    let word_gap = (cur_size * 0.24).max(2.0);
                    let last_ch = cur_text.chars().last();
                    if gap >= word_gap
                        && !g.ch.is_whitespace()
                        && !last_ch.is_some_and(char::is_whitespace)
                        && g.ch.is_ascii()
                        && last_ch.is_some_and(|c| c.is_ascii())
                    {
                        cur_text.push(' ');
                    }
                    cur_bbox = cur_bbox.merge(&g.bbox);
                } else {
                    cur_font = g.font_name.clone();
                    cur_size = g.font_size;
                    cur_bbox = g.bbox;
                }

                cur_text.push(g.ch);
                cur_chars.push(Char::new(g.ch.to_string(), g.bbox));
                prev_x1 = g.bbox.x1;
            }

            let trimmed = crate::text_normalizer::normalize_text(&cur_text);
            if !trimmed.is_empty() {
                spans.push(Span::new(trimmed, cur_font, cur_size, cur_bbox, cur_chars));
            }

            if !spans.is_empty() {
                let mut line_bbox = spans[0].bbox;
                for s in &spans {
                    line_bbox = line_bbox.merge(&s.bbox);
                }
                lines.push(Line::new(spans, line_bbox));
            }
        }

        lines.sort_by(|a, b| {
            let dy = (a.bbox.y0 - b.bbox.y0).abs();
            if dy < 4.0 {
                a.bbox
                    .x0
                    .partial_cmp(&b.bbox.x0)
                    .unwrap_or(std::cmp::Ordering::Equal)
            } else {
                a.bbox
                    .y0
                    .partial_cmp(&b.bbox.y0)
                    .unwrap_or(std::cmp::Ordering::Equal)
            }
        });

        Ok(lines)
    }

    pub fn extract_page_text(doc: &LopdfDoc, page_num: u32, page_height: f64) -> Result<Vec<Line>> {
        let page_id = doc
            .page_iter()
            .nth((page_num - 1) as usize)
            .ok_or(crate::error::Error::PageOutOfBounds(page_num as usize))?;

        let content_data = doc.get_page_content(page_id)?;
        let content = Content::decode(&content_data)?;

        let mut lines: Vec<Line> = Vec::new();
        let mut current_spans: Vec<Span> = Vec::new();
        let mut current_chars: Vec<Char> = Vec::new();

        let mut x = 0.0;
        let mut y = 0.0;
        let mut font_name = "Helvetica".to_string();
        let mut font_size = 12.0;

        for operation in content.operations {
            match operation.operator.as_str() {
                "BT" => {
                    x = 0.0;
                    y = 0.0;
                }
                "ET" => {
                    if !current_chars.is_empty() {
                        let text: String = current_chars.iter().map(|c| c.value.as_str()).collect();
                        let mut span_bbox = BBox::new(x, y, x, y + font_size);
                        if let Some(first) = current_chars.first() {
                            span_bbox.x0 = first.bbox.x0;
                            span_bbox.y0 = first.bbox.y0;
                        }
                        if let Some(last) = current_chars.last() {
                            span_bbox.x1 = last.bbox.x1;
                            span_bbox.y1 = last.bbox.y1;
                        }
                        let span = Span::new(
                            text,
                            font_name.clone(),
                            font_size,
                            span_bbox,
                            std::mem::take(&mut current_chars),
                        );
                        current_spans.push(span);
                    }
                    if !current_spans.is_empty() {
                        let mut line_bbox = current_spans[0].bbox;
                        for s in &current_spans {
                            line_bbox = line_bbox.merge(&s.bbox);
                        }
                        lines.push(Line::new(std::mem::take(&mut current_spans), line_bbox));
                    }
                }
                "Tf" => {
                    if operation.operands.len() >= 2 {
                        if let Ok(name) = operation.operands[0].as_name_str() {
                            font_name = name.to_string();
                        }
                        if let Ok(size) = operation.operands[1].as_float() {
                            font_size = size as f64;
                        }
                    }
                }
                "Td" | "TD" => {
                    if operation.operands.len() >= 2 {
                        let tx = operation.operands[0].as_float().map(|f| f as f64).unwrap_or(0.0);
                        let ty = operation.operands[1].as_float().map(|f| f as f64).unwrap_or(0.0);
                        x += tx;
                        y += ty;
                    }
                }
                "Tm" => {
                    if operation.operands.len() >= 6 {
                        let e = operation.operands[4].as_float().map(|f| f as f64).unwrap_or(0.0);
                        let f = operation.operands[5].as_float().map(|f| f as f64).unwrap_or(0.0);
                        x = e;
                        y = f;
                    }
                }
                "Tj" => {
                    if !operation.operands.is_empty() {
                        if let Ok(cow_str) = operation.operands[0].as_string() {
                            let text = cow_str.into_owned();
                            let mut cx = x;
                            for c in text.chars() {
                                let char_w = font_size * 0.6;
                                let char_bbox = BBox::new(cx, y, cx + char_w, y + font_size);
                                current_chars.push(Char::new(c.to_string(), char_bbox));
                                cx += char_w;
                            }
                            x = cx;
                        }
                    }
                }
                "TJ" if !operation.operands.is_empty() => {
                    if let Ok(arr) = operation.operands[0].as_array() {
                        for obj in arr {
                            match obj {
                                Object::String(bytes, _) => {
                                    let text = String::from_utf8_lossy(bytes).into_owned();
                                    let mut cx = x;
                                    for c in text.chars() {
                                        let char_w = font_size * 0.6;
                                        let char_bbox = BBox::new(cx, y, cx + char_w, y + font_size);
                                        current_chars.push(Char::new(c.to_string(), char_bbox));
                                        cx += char_w;
                                    }
                                    x = cx;
                                }
                                Object::Integer(i) => {
                                    let offset = (*i as f64) / 1000.0 * font_size;
                                    x -= offset;
                                }
                                Object::Real(r) => {
                                    let offset = (*r as f64) / 1000.0 * font_size;
                                    x -= offset;
                                }
                                _ => {}
                            }
                        }
                    }
                }
                _ => {}
            }
        }

        if !current_chars.is_empty() {
            let text: String = current_chars.iter().map(|c| c.value.as_str()).collect();
            let span_bbox = BBox::new(x, y, x + text.len() as f64 * font_size * 0.6, y + font_size);
            let span = Span::new(
                text,
                font_name.clone(),
                font_size,
                span_bbox,
                std::mem::take(&mut current_chars),
            );
            current_spans.push(span);
        }
        if !current_spans.is_empty() {
            let mut line_bbox = current_spans[0].bbox;
            for s in &current_spans {
                line_bbox = line_bbox.merge(&s.bbox);
            }
            lines.push(Line::new(current_spans, line_bbox));
        }

        for line in &mut lines {
            line.bbox.y0 = page_height - line.bbox.y0;
            line.bbox.y1 = page_height - line.bbox.y1;
            if line.bbox.y0 > line.bbox.y1 {
                std::mem::swap(&mut line.bbox.y0, &mut line.bbox.y1);
            }

            for span in &mut line.spans {
                span.bbox.y0 = page_height - span.bbox.y0;
                span.bbox.y1 = page_height - span.bbox.y1;
                if span.bbox.y0 > span.bbox.y1 {
                    std::mem::swap(&mut span.bbox.y0, &mut span.bbox.y1);
                }

                for ch in &mut span.chars {
                    ch.bbox.y0 = page_height - ch.bbox.y0;
                    ch.bbox.y1 = page_height - ch.bbox.y1;
                    if ch.bbox.y0 > ch.bbox.y1 {
                        std::mem::swap(&mut ch.bbox.y0, &mut ch.bbox.y1);
                    }
                }
            }
        }

        lines.sort_by(|a, b| {
            a.bbox.y0
                .partial_cmp(&b.bbox.y0)
                .unwrap_or(std::cmp::Ordering::Equal)
        });

        let mut grouped_lines: Vec<Line> = Vec::new();
        for line in lines {
            if let Some(last_line) = grouped_lines.last_mut() {
                let y_diff = (last_line.bbox.y0 - line.bbox.y0).abs();
                if y_diff < 3.0 {
                    last_line.spans.extend(line.spans);
                    last_line.bbox = last_line.bbox.merge(&line.bbox);
                    last_line.spans.sort_by(|a, b| {
                        a.bbox.x0
                            .partial_cmp(&b.bbox.x0)
                            .unwrap_or(std::cmp::Ordering::Equal)
                    });
                    continue;
                }
            }
            grouped_lines.push(line);
        }

        Ok(grouped_lines)
    }
}
