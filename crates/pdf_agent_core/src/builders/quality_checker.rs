use crate::schema::bbox::BBox;
use crate::schema::block::Block;
use crate::schema::block_type::BlockType;
use crate::schema::line::Line;

/// Minimum fraction of detected textual layout blocks that must be covered by clean native lines
/// before trusting native extraction at the page level (per marker_analysis.md §3.1).
pub const LAYOUT_COVERAGE_THRESHOLD: f64 = 0.25;

/// Maximum tolerated garbled-character ratio before degrading native text to OCR.
pub const GARBLED_RATIO_THRESHOLD: f64 = 0.30;

/// Maximum tolerated ratio of severely overlapping native lines before degrading to OCR.
pub const LINE_OVERLAP_RATIO_THRESHOLD: f64 = 0.25;

#[derive(Debug, Clone, PartialEq)]
pub struct PageQualityReport {
    pub garbled_ratio: f64,
    pub overlap_ratio: f64,
    pub layout_coverage_ratio: f64,
    pub degrade_full_page: bool,
    /// Indices into `layout_blocks` representing regions (such as embedded scanned tables,
    /// formulas, or text blocks) that lack valid native lines and require regional 192-DPI crop OCR.
    pub uncovered_block_indices: Vec<usize>,
}

pub struct QualityChecker;

impl QualityChecker {
    /// Evaluates extracted native PDF lines against detected layout blocks using three gates:
    /// 1. Font/CMap garbled glyph inspection (PUA, replacement `\u{FFFD}`, control/symbol noise)
    /// 2. Severe native line bounding-box overlap detection
    /// 3. Layout-block coverage ratio + identification of uncovered local regions
    pub fn assess_page(native_lines: &[Line], layout_blocks: &[Block]) -> PageQualityReport {
        if native_lines.is_empty() {
            return PageQualityReport {
                garbled_ratio: 1.0,
                overlap_ratio: 0.0,
                layout_coverage_ratio: 0.0,
                degrade_full_page: true,
                uncovered_block_indices: Vec::new(),
            };
        }

        let garbled_ratio = Self::compute_lines_garbled_ratio(native_lines);
        let overlap_ratio = Self::compute_line_overlap_ratio(native_lines);

        let (layout_coverage_ratio, uncovered_block_indices, has_textual_layout) =
            Self::evaluate_layout_coverage(native_lines, layout_blocks);

        let low_coverage = has_textual_layout && layout_coverage_ratio < LAYOUT_COVERAGE_THRESHOLD;
        let degrade_full_page = garbled_ratio > GARBLED_RATIO_THRESHOLD
            || overlap_ratio > LINE_OVERLAP_RATIO_THRESHOLD
            || low_coverage;

        PageQualityReport {
            garbled_ratio,
            overlap_ratio,
            layout_coverage_ratio,
            degrade_full_page,
            uncovered_block_indices: if degrade_full_page {
                Vec::new()
            } else {
                uncovered_block_indices
            },
        }
    }

    pub fn is_line_garbled(line: &Line) -> bool {
        Self::text_garbled_ratio(&line.text()) > GARBLED_RATIO_THRESHOLD
    }

    pub fn text_garbled_ratio(text: &str) -> f64 {
        let non_ws: Vec<char> = text.chars().filter(|c| !c.is_whitespace()).collect();
        if non_ws.is_empty() {
            return 1.0;
        }

        let mut hard_bad = 0usize;
        let mut readable = 0usize;

        for &c in &non_ws {
            let code = c as u32;
            let is_pua = (0xE000..=0xF8FF).contains(&code)
                || (0xF0000..=0xFFFFD).contains(&code)
                || (0x100000..=0x10FFFD).contains(&code)
                || (0xFDD0..=0xFDEF).contains(&code)
                || code == 0xFFFE
                || code == 0xFFFF;

            if c == '\u{FFFD}'
                || (c.is_control() && c != '\n' && c != '\r' && c != '\t')
                || is_pua
            {
                hard_bad += 1;
            } else if c.is_alphanumeric() || Self::is_standard_punct(c) {
                readable += 1;
            }
        }

        let hard_ratio = hard_bad as f64 / non_ws.len() as f64;
        let unreadable_ratio = 1.0 - (readable as f64 / non_ws.len() as f64);
        if non_ws.len() >= 8 && unreadable_ratio > 0.65 {
            hard_ratio.max(unreadable_ratio)
        } else {
            hard_ratio
        }
    }

    fn compute_lines_garbled_ratio(lines: &[Line]) -> f64 {
        let combined: String = lines
            .iter()
            .map(|l| l.text())
            .collect::<Vec<_>>()
            .join(" ");
        Self::text_garbled_ratio(&combined)
    }

    fn compute_line_overlap_ratio(lines: &[Line]) -> f64 {
        if lines.len() < 3 {
            return 0.0;
        }

        let mut multi_overlap_lines = 0usize;
        for (i, line_a) in lines.iter().enumerate() {
            let area_a = (line_a.bbox.width().max(0.0)) * (line_a.bbox.height().max(0.0));
            if area_a <= 1.0 {
                continue;
            }

            let mut overlap_neighbors = 0usize;
            for (j, line_b) in lines.iter().enumerate() {
                if i == j {
                    continue;
                }
                let inter = Self::bbox_intersection_area(&line_a.bbox, &line_b.bbox);
                if inter <= 0.0 {
                    continue;
                }
                let area_b = (line_b.bbox.width().max(0.0)) * (line_b.bbox.height().max(0.0));
                let min_area = area_a.min(area_b);
                if min_area > 0.0 && (inter / min_area) > 0.45 {
                    overlap_neighbors += 1;
                }
            }

            // More than 1 severe overlap with other distinct lines indicates broken positioning.
            if overlap_neighbors >= 2 {
                multi_overlap_lines += 1;
            }
        }

        multi_overlap_lines as f64 / lines.len() as f64
    }

    fn evaluate_layout_coverage(
        native_lines: &[Line],
        layout_blocks: &[Block],
    ) -> (f64, Vec<usize>, bool) {
        if layout_blocks.is_empty() {
            return (1.0, Vec::new(), false);
        }

        let mut textual_blocks = 0usize;
        let mut covered_blocks = 0usize;
        let mut uncovered_indices = Vec::new();

        for (idx, block) in layout_blocks.iter().enumerate() {
            if matches!(block.block_type, BlockType::Image | BlockType::Unknown) {
                continue;
            }

            textual_blocks += 1;
            let mut valid_overlapping_lines = 0usize;

            for line in native_lines {
                if Self::line_belongs_to_box(&line.bbox, &block.bbox) && !Self::is_line_garbled(line)
                {
                    valid_overlapping_lines += 1;
                }
            }

            if valid_overlapping_lines >= 1 {
                covered_blocks += 1;
            } else {
                uncovered_indices.push(idx);
            }
        }

        if textual_blocks == 0 {
            return (1.0, Vec::new(), false);
        }

        let ratio = covered_blocks as f64 / textual_blocks as f64;
        (ratio, uncovered_indices, true)
    }

    pub fn line_belongs_to_box(line_box: &BBox, region_box: &BBox) -> bool {
        let cx = (line_box.x0 + line_box.x1) * 0.5;
        let cy = (line_box.y0 + line_box.y1) * 0.5;
        if region_box.contains(cx, cy) {
            return true;
        }
        let inter = Self::bbox_intersection_area(line_box, region_box);
        let line_area = (line_box.width().max(0.0)) * (line_box.height().max(0.0));
        line_area > 0.0 && (inter / line_area) >= 0.35
    }

    pub fn bbox_intersection_area(a: &BBox, b: &BBox) -> f64 {
        let ix0 = a.x0.max(b.x0);
        let iy0 = a.y0.max(b.y0);
        let ix1 = a.x1.min(b.x1);
        let iy1 = a.y1.min(b.y1);
        if ix1 > ix0 && iy1 > iy0 {
            (ix1 - ix0) * (iy1 - iy0)
        } else {
            0.0
        }
    }

    fn is_standard_punct(c: char) -> bool {
        matches!(
            c,
            '.' | ',' | ';' | ':' | '!' | '?' | '\'' | '"' | '(' | ')' | '[' | ']' | '{' | '}'
                | '-' | '–' | '—' | '_' | '/' | '\\' | '+' | '=' | '*' | '&' | '%' | '$' | '#'
                | '@' | '<' | '>' | '|' | '~' | '`'
                | '。' | '，' | '、' | '；' | '：' | '？' | '！' | '（' | '）' | '【' | '】'
                | '《' | '》' | '“' | '”' | '‘' | '’' | '—' | '…' | '·'
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::span::Span;

    fn make_line(text: &str, x0: f64, y0: f64, x1: f64, y1: f64) -> Line {
        let bbox = BBox::new(x0, y0, x1, y1);
        let span = Span::new(text.to_string(), "Helvetica".to_string(), 12.0, bbox, vec![]);
        Line::new(vec![span], bbox)
    }

    #[test]
    fn test_clean_native_page_with_embedded_scanned_table() {
        let lines = vec![
            make_line("1. Introduction to the quarterly report", 40.0, 40.0, 400.0, 56.0),
            make_line("Revenue grew steadily across all regions.", 40.0, 70.0, 420.0, 86.0),
        ];

        let layout = vec![
            Block::new(
                "b0".to_string(),
                BBox::new(35.0, 35.0, 450.0, 100.0),
                BlockType::Text,
                String::new(),
                vec![],
            ),
            // Scanned table image region with zero native text lines
            Block::new(
                "b1".to_string(),
                BBox::new(35.0, 150.0, 520.0, 380.0),
                BlockType::Table,
                String::new(),
                vec![],
            ),
        ];

        let report = QualityChecker::assess_page(&lines, &layout);
        assert!(!report.degrade_full_page);
        assert_eq!(report.uncovered_block_indices, vec![1]);
    }

    #[test]
    fn test_garbled_pua_font_triggers_full_page_degrade() {
        let lines = vec![make_line(
            "\u{E011}\u{E012}\u{E013}\u{E014}\u{E015}\u{FFFD}",
            40.0,
            40.0,
            300.0,
            56.0,
        )];
        let report = QualityChecker::assess_page(&lines, &[]);
        assert!(report.degrade_full_page);
    }

    #[test]
    fn test_low_layout_coverage_triggers_full_page_degrade() {
        // Only 1 footer line extracted natively out of 5 detected text blocks (< 25% coverage)
        let lines = vec![make_line("Page 1", 280.0, 780.0, 320.0, 795.0)];
        let layout = (0..5)
            .map(|i| {
                let y = 50.0 + (i as f64) * 120.0;
                Block::new(
                    format!("b{}", i),
                    BBox::new(40.0, y, 540.0, y + 80.0),
                    BlockType::Text,
                    String::new(),
                    vec![],
                )
            })
            .collect::<Vec<_>>();

        let report = QualityChecker::assess_page(&lines, &layout);
        assert!(report.degrade_full_page);
    }
}