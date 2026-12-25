use crate::context::pipeline_context::PipelineContext;
use crate::error::Result;
use crate::processors::traits::DocumentProcessor;
use crate::schema::block::Block;
use crate::schema::block_type::BlockType;
use crate::schema::document::Document;
use crate::schema::line::Line;

pub struct TableProcessor;

#[derive(Clone)]
struct CellItem {
    x0: f64,
    x1: f64,
    y_center: f64,
    height: f64,
    text: String,
}

impl TableProcessor {
    fn is_already_markdown_table(text: &str) -> bool {
        let lines: Vec<&str> = text.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
        lines.len() >= 2
            && lines[0].starts_with('|')
            && lines.iter().any(|l| l.contains("| ---"))
    }

    /// Reconstructs a GitHub-Flavored Markdown pipe table from spatially positioned `Line`/`Span`
    /// items inside a layout-detected `BlockType::Table`.
    fn format_lines_as_markdown_table(lines: &[Line]) -> Option<String> {
        let mut items: Vec<CellItem> = Vec::new();
        for line in lines {
            if line.spans.is_empty() {
                continue;
            }
            // Merge horizontally adjacent spans within the same cell (gap < 8pt)
            let mut sorted_spans = line.spans.clone();
            sorted_spans.sort_by(|a, b| {
                a.bbox
                    .x0
                    .partial_cmp(&b.bbox.x0)
                    .unwrap_or(std::cmp::Ordering::Equal)
            });

            let mut cur_x0 = sorted_spans[0].bbox.x0;
            let mut cur_x1 = sorted_spans[0].bbox.x1;
            let mut cur_y0 = sorted_spans[0].bbox.y0;
            let mut cur_y1 = sorted_spans[0].bbox.y1;
            let mut cur_text = sorted_spans[0].text.trim().to_string();

            for span in sorted_spans.into_iter().skip(1) {
                let text_part = span.text.trim();
                if text_part.is_empty() {
                    continue;
                }
                let gap = span.bbox.x0 - cur_x1;
                if gap < 8.0 {
                    if !cur_text.is_empty() {
                        cur_text.push(' ');
                    }
                    cur_text.push_str(text_part);
                    cur_x1 = cur_x1.max(span.bbox.x1);
                    cur_y0 = cur_y0.min(span.bbox.y0);
                    cur_y1 = cur_y1.max(span.bbox.y1);
                } else {
                    if !cur_text.is_empty() {
                        items.push(CellItem {
                            x0: cur_x0,
                            x1: cur_x1,
                            y_center: (cur_y0 + cur_y1) * 0.5,
                            height: (cur_y1 - cur_y0).max(8.0),
                            text: cur_text,
                        });
                    }
                    cur_x0 = span.bbox.x0;
                    cur_x1 = span.bbox.x1;
                    cur_y0 = span.bbox.y0;
                    cur_y1 = span.bbox.y1;
                    cur_text = text_part.to_string();
                }
            }
            if !cur_text.is_empty() {
                items.push(CellItem {
                    x0: cur_x0,
                    x1: cur_x1,
                    y_center: (cur_y0 + cur_y1) * 0.5,
                    height: (cur_y1 - cur_y0).max(8.0),
                    text: cur_text,
                });
            }
        }

        if items.len() < 2 {
            return None;
        }

        // 1. Cluster items into visual rows by `y_center`
        items.sort_by(|a, b| {
            a.y_center
                .partial_cmp(&b.y_center)
                .unwrap_or(std::cmp::Ordering::Equal)
        });

        let mut rows: Vec<Vec<CellItem>> = Vec::new();
        for item in items {
            if let Some(last_row) = rows.last_mut() {
                let row_y: f64 =
                    last_row.iter().map(|c| c.y_center).sum::<f64>() / last_row.len() as f64;
                let row_h: f64 =
                    last_row.iter().map(|c| c.height).fold(10.0f64, f64::max);
                if (item.y_center - row_y).abs() <= (row_h * 0.65).max(8.0) {
                    last_row.push(item);
                    continue;
                }
            }
            rows.push(vec![item]);
        }

        for row in &mut rows {
            row.sort_by(|a, b| a.x0.partial_cmp(&b.x0).unwrap_or(std::cmp::Ordering::Equal));
        }

        // 2. Discover column bands by clustering `x0` / horizontal overlap across all cells
        let mut all_x_ranges: Vec<(f64, f64)> = rows
            .iter()
            .flat_map(|r| r.iter().map(|c| (c.x0, c.x1)))
            .collect();
        all_x_ranges.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));

        let mut col_bands: Vec<(f64, f64)> = Vec::new();
        for (x0, x1) in all_x_ranges {
            if let Some(last) = col_bands.last_mut() {
                // Merge into same column if horizontally overlapping or very close
                if x0 <= last.1 + 6.0 {
                    last.1 = last.1.max(x1);
                    continue;
                }
            }
            col_bands.push((x0, x1));
        }

        let num_cols = col_bands.len();
        if num_cols < 2 {
            return None;
        }

        // 3. Project every cell into its nearest column band
        let mut md_rows: Vec<Vec<String>> = Vec::with_capacity(rows.len());
        for row in rows {
            let mut grid_row = vec![String::new(); num_cols];
            for cell in row {
                let cx = (cell.x0 + cell.x1) * 0.5;
                let col_idx = col_bands
                    .iter()
                    .enumerate()
                    .min_by(|(_, a), (_, b)| {
                        let da = if cx >= a.0 && cx <= a.1 {
                            0.0
                        } else {
                            (cx - (a.0 + a.1) * 0.5).abs()
                        };
                        let db = if cx >= b.0 && cx <= b.1 {
                            0.0
                        } else {
                            (cx - (b.0 + b.1) * 0.5).abs()
                        };
                        da.partial_cmp(&db).unwrap_or(std::cmp::Ordering::Equal)
                    })
                    .map(|(i, _)| i)
                    .unwrap_or(0);

                let sanitized = cell.text.replace('|', "\\|");
                if grid_row[col_idx].is_empty() {
                    grid_row[col_idx] = sanitized;
                } else {
                    grid_row[col_idx].push(' ');
                    grid_row[col_idx].push_str(&sanitized);
                }
            }
            md_rows.push(grid_row);
        }

        if md_rows.is_empty() {
            return None;
        }

        let mut out = String::new();
        out.push_str(&format!("| {} |\n", md_rows[0].join(" | ")));
        let sep = vec!["---"; num_cols].join(" | ");
        out.push_str(&format!("| {} |", sep));
        for row in md_rows.iter().skip(1) {
            out.push_str(&format!("\n| {} |", row.join(" | ")));
        }

        Some(out)
    }

    fn try_detect_single_row_table(block: &mut Block) {
        if block.lines.len() != 1 {
            return;
        }
        let spans = &block.lines[0].spans;
        if spans.len() < 2 {
            return;
        }
        let all_wide_gaps = spans
            .windows(2)
            .all(|w| (w[1].bbox.x0 - w[0].bbox.x1) >= 12.0);

        if all_wide_gaps {
            block.block_type = BlockType::Table;
            let cells: Vec<String> = spans
                .iter()
                .map(|s| s.text.trim().replace('|', "\\|"))
                .collect();
            block.text = format!("| {} |", cells.join(" | "));
        }
    }
}

impl DocumentProcessor for TableProcessor {
    fn name(&self) -> &'static str {
        "TableProcessor"
    }

    fn process(&self, document: &mut Document, _ctx: &PipelineContext) -> Result<()> {
        for page in &mut document.pages {
            for block in &mut page.blocks {
                if block.lines.is_empty() {
                    continue;
                }

                if block.block_type == BlockType::Table {
                    if Self::is_already_markdown_table(&block.text) {
                        continue;
                    }
                    if let Some(md_table) = Self::format_lines_as_markdown_table(&block.lines) {
                        block.text = md_table;
                    }
                } else if block.block_type == BlockType::Text {
                    Self::try_detect_single_row_table(block);
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::PipelineConfig;
    use crate::context::ServiceRegistry;
    use crate::schema::{bbox::BBox, page::Page, span::Span};

    fn cell_line(text: &str, x0: f64, y0: f64, x1: f64, y1: f64) -> Line {
        let bbox = BBox::new(x0, y0, x1, y1);
        Line::new(
            vec![Span::new(
                text.to_string(),
                "Helvetica".to_string(),
                12.0,
                bbox,
                vec![],
            )],
            bbox,
        )
    }

    #[test]
    fn test_reconstructs_layout_detected_table_block() {
        let lines = vec![
            cell_line("Metric", 60.0, 200.0, 140.0, 216.0),
            cell_line("Value", 300.0, 202.0, 380.0, 218.0),
            cell_line("Layout Model", 60.0, 250.0, 180.0, 266.0),
            cell_line("PP-DocLayout-L (32MB)", 300.0, 251.0, 480.0, 267.0),
            cell_line("OCR Model", 60.0, 300.0, 160.0, 316.0),
            cell_line("PP-OCRv5 Mobile", 300.0, 302.0, 460.0, 318.0),
        ];

        let table_block = Block::new(
            "p0_b1".to_string(),
            BBox::new(50.0, 190.0, 500.0, 330.0),
            BlockType::Table,
            "raw".to_string(),
            lines,
        );
        let mut doc = Document::new(
            "t.pdf".to_string(),
            vec![Page::new(0, 600.0, 800.0, vec![table_block])],
        );
        let ctx = PipelineContext::new(PipelineConfig::default(), ServiceRegistry::new());
        TableProcessor.process(&mut doc, &ctx).expect("table ok");

        let rendered = &doc.pages[0].blocks[0].text;
        assert!(rendered.contains("| Metric | Value |"));
        assert!(rendered.contains("| --- | --- |"));
        assert!(rendered.contains("| Layout Model | PP-DocLayout-L (32MB) |"));
        assert!(rendered.contains("| OCR Model | PP-OCRv5 Mobile |"));
    }
}
