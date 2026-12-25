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
                let needs_review = conf < low_conf_threshold || QualityChecker::is_line_garbled(&line);
                let text = line.text();
                let bbox = line.bbox;
                let block = Block::new(id, bbox, BlockType::Text, text, vec![line])
                    .with_confidence(conf)
                    .with_needs_review(needs_review);
                blocks.push(block);
            }
            return blocks;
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

        for (mut block, mut block_lines) in layout_blocks.drain(..).zip(assigned_lines.into_iter()) {
            if !block_lines.is_empty() {
                block_lines.sort_by(|a, b| {
                    a.bbox
                        .y0
                        .partial_cmp(&b.bbox.y0)
                        .unwrap_or(std::cmp::Ordering::Equal)
                });

                let mut min_line_conf = 1.0f32;
                let mut any_garbled = false;
                for l in &block_lines {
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
                block.confidence = block.confidence.min(min_line_conf);
                block.needs_review =
                    block.needs_review || any_garbled || block.confidence < low_conf_threshold;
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

        blocks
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
