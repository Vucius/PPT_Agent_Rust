use crate::builders::quality_checker::QualityChecker;
use crate::schema::block::Block;
use crate::schema::block_type::BlockType;
use crate::schema::line::Line;

pub struct StructureBuilder;

impl StructureBuilder {
    pub fn build_structure(
        &self,
        page_idx: usize,
        layout_blocks: Vec<Block>,
        lines: Vec<Line>,
    ) -> Vec<Block> {
        self.build_structure_with_threshold(page_idx, layout_blocks, lines, 0.75)
    }

    pub fn build_structure_with_threshold(
        &self,
        page_idx: usize,
        mut layout_blocks: Vec<Block>,
        lines: Vec<Line>,
        low_conf_threshold: f32,
    ) -> Vec<Block> {
        let mut blocks = Vec::new();

        if layout_blocks.is_empty() {
            for (idx, line) in lines.into_iter().enumerate() {
                let id = format!("p{}_b{}", page_idx, idx);
                let conf = Self::infer_line_confidence(&line);
                let needs_review =
                    conf < low_conf_threshold || QualityChecker::is_line_garbled(&line);
                let text = line.text();
                let bbox = line.bbox;
                let block = Block::new(id, bbox, BlockType::Text, text, vec![line])
                    .with_confidence(conf)
                    .with_needs_review(needs_review);
                blocks.push(block);
            }
            let mut ordered = Self::sort_blocks_reading_order(blocks);
            for (idx, block) in ordered.iter_mut().enumerate() {
                block.id = format!("p{}_b{}", page_idx, idx);
            }
            return ordered;
        }

        let mut assigned_lines: Vec<Vec<Line>> = vec![Vec::new(); layout_blocks.len()];
        let mut leftover_lines: Vec<Line> = Vec::new();

        for line in lines {
            let mut best_block_idx: Option<usize> = None;
            let mut best_score = 0.0f64;

            for (b_idx, block) in layout_blocks.iter().enumerate() {
                if block.block_type == BlockType::Image {
                    continue;
                }
                if QualityChecker::line_belongs_to_box(&line.bbox, &block.bbox) {
                    let inter = QualityChecker::bbox_intersection_area(&line.bbox, &block.bbox);
                    let score = inter.max(1.0);
                    if score > best_score {
                        best_score = score;
                        best_block_idx = Some(b_idx);
                    }
                }
            }

            if let Some(target_idx) = best_block_idx {
                assigned_lines[target_idx].push(line);
            } else {
                leftover_lines.push(line);
            }
        }

        let mut next_block_seq = 0usize;

        for (mut block, mut block_lines) in layout_blocks.drain(..).zip(assigned_lines) {
            if !block_lines.is_empty() {
                block_lines.sort_by(|a, b| {
                    let dy = (a.bbox.y0 - b.bbox.y0).abs();
                    let row_tol = (a.bbox.height().min(b.bbox.height()) * 0.45).clamp(4.0, 12.0);
                    if dy <= row_tol {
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

                let mut min_line_conf = 1.0f32;
                let mut any_garbled = false;
                let mut has_ocr_line = false;
                for l in &block_lines {
                    if l.spans.iter().any(|s| s.font_name.starts_with("OCR(conf=")) {
                        has_ocr_line = true;
                    }
                    min_line_conf = min_line_conf.min(Self::infer_line_confidence(l));
                    if QualityChecker::is_line_garbled(l) {
                        any_garbled = true;
                    }
                }

                block.id = format!("p{}_b{}", page_idx, next_block_seq);
                next_block_seq += 1;
                block.text = block_lines
                    .iter()
                    .map(|l| l.text())
                    .collect::<Vec<_>>()
                    .join("\n");
                block.lines = block_lines;
                if has_ocr_line {
                    block.confidence = block.confidence.min(min_line_conf);
                    block.needs_review =
                        block.needs_review || any_garbled || block.confidence < low_conf_threshold;
                } else {
                    // Pure native text blocks are high-confidence unless garbled or low-confidence table
                    let low_native_table =
                        block.block_type == BlockType::Table && block.confidence < 0.50;
                    block.confidence = if any_garbled { 0.30 } else { 1.0 };
                    block.needs_review = any_garbled || low_native_table;
                }
                blocks.push(block);
            } else if block.block_type == BlockType::Image {
                block.id = format!("p{}_b{}", page_idx, next_block_seq);
                next_block_seq += 1;
                blocks.push(block);
            }
        }

        for line in leftover_lines {
            let id = format!("p{}_b{}", page_idx, next_block_seq);
            next_block_seq += 1;
            let conf = Self::infer_line_confidence(&line);
            let needs_review = conf < low_conf_threshold || QualityChecker::is_line_garbled(&line);
            let text = line.text();
            let bbox = line.bbox;
            let block = Block::new(id, bbox, BlockType::Text, text, vec![line])
                .with_confidence(conf)
                .with_needs_review(needs_review);
            blocks.push(block);
        }

        let mut ordered = Self::sort_blocks_reading_order(blocks);
        for (idx, block) in ordered.iter_mut().enumerate() {
            block.id = format!("p{}_b{}", page_idx, idx);
        }
        ordered
    }

    /// Column-aware XY-Cut reading order:
    /// - Full-width blocks (spanning > 55% of content width) act as horizontal band dividers
    ///   (e.g. paper title, abstract, full-width tables).
    /// - Within each band between dividers, if blocks separate cleanly into left/right columns
    ///   around the horizontal midpoint with minimal cross-column overlap, left column is read
    ///   top-to-bottom followed by right column top-to-bottom.
    pub fn sort_blocks_reading_order(mut blocks: Vec<Block>) -> Vec<Block> {
        if blocks.len() <= 1 {
            return blocks;
        }

        let min_x = blocks
            .iter()
            .map(|b| b.bbox.x0)
            .fold(f64::INFINITY, f64::min);
        let max_x = blocks
            .iter()
            .map(|b| b.bbox.x1)
            .fold(f64::NEG_INFINITY, f64::max);
        let content_w = (max_x - min_x).max(1.0);
        let mid_x = (min_x + max_x) * 0.5;

        blocks.sort_by(|a, b| {
            let dy = (a.bbox.y0 - b.bbox.y0).abs();
            if dy < 6.0 {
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

        let mut result = Vec::with_capacity(blocks.len());
        let mut band: Vec<Block> = Vec::new();

        for block in blocks {
            let is_wide = block.bbox.width() > content_w * 0.55;
            if is_wide {
                if !band.is_empty() {
                    result.extend(Self::sort_band_columns(std::mem::take(&mut band), mid_x));
                }
                result.push(block);
            } else {
                band.push(block);
            }
        }
        if !band.is_empty() {
            result.extend(Self::sort_band_columns(band, mid_x));
        }

        result
    }

    fn sort_band_columns(mut band: Vec<Block>, mid_x: f64) -> Vec<Block> {
        if band.len() <= 1 {
            return band;
        }

        let mut left = Vec::new();
        let mut right = Vec::new();
        let mut spanning = false;

        for b in &band {
            let cx = (b.bbox.x0 + b.bbox.x1) * 0.5;
            if b.bbox.x0 < mid_x - 8.0 && b.bbox.x1 > mid_x + 8.0 {
                spanning = true;
                break;
            }
            if cx <= mid_x {
                left.push(b.bbox);
            } else {
                right.push(b.bbox);
            }
        }

        let has_two_columns = !spanning && !left.is_empty() && !right.is_empty() && {
            let left_min_y = left.iter().map(|b| b.y0).fold(f64::INFINITY, f64::min);
            let left_max_y = left.iter().map(|b| b.y1).fold(f64::NEG_INFINITY, f64::max);
            let right_min_y = right.iter().map(|b| b.y0).fold(f64::INFINITY, f64::min);
            let right_max_y = right.iter().map(|b| b.y1).fold(f64::NEG_INFINITY, f64::max);
            left_min_y < right_max_y && right_min_y < left_max_y
        };

        if !has_two_columns {
            return band;
        }

        let (mut left_blocks, mut right_blocks): (Vec<Block>, Vec<Block>) = band
            .drain(..)
            .partition(|b| ((b.bbox.x0 + b.bbox.x1) * 0.5) <= mid_x);

        let cmp_y = |a: &Block, b: &Block| {
            a.bbox
                .y0
                .partial_cmp(&b.bbox.y0)
                .unwrap_or(std::cmp::Ordering::Equal)
        };
        left_blocks.sort_by(cmp_y);
        right_blocks.sort_by(cmp_y);

        left_blocks.extend(right_blocks);
        left_blocks
    }

    /// Parses optional OCR confidence embedded in `Span.font_name` (e.g. `"OCR(conf=0.82)"`).
    fn infer_line_confidence(line: &Line) -> f32 {
        let mut min_conf = 1.0f32;
        for span in &line.spans {
            if let Some(rest) = span.font_name.strip_prefix("OCR(conf=") {
                if let Some(num_str) = rest.strip_suffix(')') {
                    if let Ok(parsed) = num_str.parse::<f32>() {
                        min_conf = min_conf.min(parsed.clamp(0.0, 1.0));
                    }
                }
            }
        }
        min_conf
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::bbox::BBox;

    #[test]
    fn test_two_column_reading_order_with_wide_title() {
        let title = Block::new(
            "t".to_string(),
            BBox::new(40.0, 20.0, 560.0, 60.0),
            BlockType::Heading1,
            "Paper Title".to_string(),
            vec![],
        );
        let l1 = Block::new(
            "l1".to_string(),
            BBox::new(40.0, 100.0, 280.0, 200.0),
            BlockType::Text,
            "Left 1".to_string(),
            vec![],
        );
        let r1 = Block::new(
            "r1".to_string(),
            BBox::new(320.0, 100.0, 560.0, 200.0),
            BlockType::Text,
            "Right 1".to_string(),
            vec![],
        );
        let l2 = Block::new(
            "l2".to_string(),
            BBox::new(40.0, 220.0, 280.0, 320.0),
            BlockType::Text,
            "Left 2".to_string(),
            vec![],
        );
        let r2 = Block::new(
            "r2".to_string(),
            BBox::new(320.0, 220.0, 560.0, 320.0),
            BlockType::Text,
            "Right 2".to_string(),
            vec![],
        );

        let ordered = StructureBuilder::sort_blocks_reading_order(vec![r2, l1, title, r1, l2]);
        let texts: Vec<&str> = ordered.iter().map(|b| b.text.as_str()).collect();
        assert_eq!(
            texts,
            vec!["Paper Title", "Left 1", "Left 2", "Right 1", "Right 2"]
        );
    }
}
