use crate::context::pipeline_context::PipelineContext;
use crate::error::Result;
use crate::processors::traits::DocumentProcessor;
use crate::schema::block::Block;
use crate::schema::document::Document;

/// Orders page blocks in natural reading order using recursive XY-Cut projection
/// (handles full-width headers/footers combined with 2-column or 3-column paper bodies).
pub struct OrderProcessor;

impl OrderProcessor {
    fn xy_cut_order(mut blocks: Vec<Block>, depth: usize) -> Vec<Block> {
        if blocks.len() <= 1 || depth >= 10 {
            Self::sort_leaf(&mut blocks);
            return blocks;
        }

        // 1. Check for a clean multi-column vertical gutter (`>= 16pt`) where at least TWO
        //    columns are genuine vertical columns (each having >= 2 stacked blocks or >= 60pt height).
        if let Some(columns) = Self::split_by_axis(&blocks, false, 16.0) {
            let genuine_cols = columns
                .iter()
                .filter(|col| {
                    if col.len() >= 2 {
                        return true;
                    }
                    let y0 = col
                        .iter()
                        .map(|&i| blocks[i].bbox.y0)
                        .fold(f64::INFINITY, f64::min);
                    let y1 = col
                        .iter()
                        .map(|&i| blocks[i].bbox.y1)
                        .fold(f64::NEG_INFINITY, f64::max);
                    (y1 - y0) >= 60.0
                })
                .count();
            if genuine_cols >= 2 {
                let mut result = Vec::with_capacity(blocks.len());
                for col_indices in columns {
                    let sub: Vec<Block> =
                        col_indices.into_iter().map(|i| blocks[i].clone()).collect();
                    result.extend(Self::xy_cut_order(sub, depth + 1));
                }
                return result;
            }
        }

        // 2. Partition around wide/full-width elements (`width > 55%` of region width) so
        //    full-width titles, figures, and footers are separated without slicing multi-column bands.
        let min_x = blocks.iter().map(|b| b.bbox.x0).fold(f64::INFINITY, f64::min);
        let max_x = blocks.iter().map(|b| b.bbox.x1).fold(f64::NEG_INFINITY, f64::max);
        let region_w = (max_x - min_x).max(1.0);
        let has_wide_block = blocks.iter().any(|b| b.bbox.width() > region_w * 0.55);

        if has_wide_block {
            if let Some(strips) = Self::split_around_wide_blocks(&blocks, region_w * 0.55) {
                let mut result = Vec::with_capacity(blocks.len());
                for strip_indices in strips {
                    let sub: Vec<Block> =
                        strip_indices.into_iter().map(|i| blocks[i].clone()).collect();
                    result.extend(Self::xy_cut_order(sub, depth + 1));
                }
                return result;
            }
        }

        // 3. Fallback horizontal strip split for normal single-column vertical flow
        if let Some(strips) = Self::split_by_axis(&blocks, true, 4.0) {
            let mut result = Vec::with_capacity(blocks.len());
            for strip_indices in strips {
                let sub: Vec<Block> =
                    strip_indices.into_iter().map(|i| blocks[i].clone()).collect();
                result.extend(Self::xy_cut_order(sub, depth + 1));
            }
            return result;
        }

        Self::sort_leaf(&mut blocks);
        blocks
    }

    /// Groups consecutive narrow blocks between wide full-width anchors (titles/tables/footers)
    /// so multi-column bands remain intact for column-first XY-Cut ordering.
    fn split_around_wide_blocks(blocks: &[Block], wide_thresh: f64) -> Option<Vec<Vec<usize>>> {
        let mut order: Vec<usize> = (0..blocks.len()).collect();
        order.sort_by(|&a, &b| {
            blocks[a]
                .bbox
                .y0
                .partial_cmp(&blocks[b].bbox.y0)
                .unwrap_or(std::cmp::Ordering::Equal)
        });

        let mut bands: Vec<Vec<usize>> = Vec::new();
        let mut narrow_buf: Vec<usize> = Vec::new();

        for idx in order {
            if blocks[idx].bbox.width() > wide_thresh {
                if !narrow_buf.is_empty() {
                    bands.push(std::mem::take(&mut narrow_buf));
                }
                bands.push(vec![idx]);
            } else {
                narrow_buf.push(idx);
            }
        }
        if !narrow_buf.is_empty() {
            bands.push(narrow_buf);
        }

        if bands.len() >= 2 {
            Some(bands)
        } else {
            None
        }
    }

    /// Projects block intervals onto the Y axis (`horizontal_cut = true`) or X axis (`false`)
    /// and splits wherever there is a clean gutter `>= min_gap`.
    fn split_by_axis(
        blocks: &[Block],
        horizontal_cut: bool,
        min_gap: f64,
    ) -> Option<Vec<Vec<usize>>> {
        let mut indexed: Vec<(usize, f64, f64)> = blocks
            .iter()
            .enumerate()
            .map(|(i, b)| {
                if horizontal_cut {
                    (i, b.bbox.y0, b.bbox.y1)
                } else {
                    (i, b.bbox.x0, b.bbox.x1)
                }
            })
            .collect();

        indexed.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));

        let mut groups: Vec<Vec<usize>> = Vec::new();
        let mut cur_group = vec![indexed[0].0];
        let mut cur_end = indexed[0].2;

        for (idx, start, end) in indexed.into_iter().skip(1) {
            if start >= cur_end + min_gap {
                groups.push(cur_group);
                cur_group = vec![idx];
                cur_end = end;
            } else {
                cur_group.push(idx);
                cur_end = cur_end.max(end);
            }
        }
        groups.push(cur_group);

        if groups.len() >= 2 {
            Some(groups)
        } else {
            None
        }
    }

    fn sort_leaf(blocks: &mut [Block]) {
        blocks.sort_by(|a, b| {
            let y_tolerance = 5.0;
            if (a.bbox.y0 - b.bbox.y0).abs() < y_tolerance {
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
    }
}

impl DocumentProcessor for OrderProcessor {
    fn name(&self) -> &'static str {
        "OrderProcessor"
    }

    fn process(&self, document: &mut Document, _ctx: &PipelineContext) -> Result<()> {
        for page in &mut document.pages {
            let blocks = std::mem::take(&mut page.blocks);
            page.blocks = Self::xy_cut_order(blocks, 0);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::context::pipeline_context::PipelineContext;
    use crate::schema::{bbox::BBox, block::Block, block_type::BlockType, page::Page};

    fn make_block(id: &str, x0: f64, y0: f64, x1: f64, y1: f64) -> Block {
        Block::new(
            id.to_string(),
            BBox::new(x0, y0, x1, y1),
            BlockType::Text,
            "test".to_string(),
            vec![],
        )
    }

    #[test]
    fn test_order_processor() {
        let b1 = make_block("b1", 100.0, 50.0, 110.0, 60.0); // Right, Top
        let b2 = make_block("b2", 10.0, 50.0, 20.0, 60.0); // Left, Top
        let b3 = make_block("b3", 10.0, 100.0, 20.0, 110.0); // Left, Bottom
        let b4 = make_block("b4", 50.0, 52.0, 60.0, 62.0); // Middle, Top (within tolerance)

        let page = Page::new(0, 800.0, 600.0, vec![b1, b2, b3, b4]);
        let mut doc = Document::new("test.pdf".to_string(), vec![page]);
        let ctx = PipelineContext::new(
            crate::config::PipelineConfig::default(),
            crate::context::ServiceRegistry::new(),
        );

        OrderProcessor.process(&mut doc, &ctx).expect("order ok");

        let ordered_ids: Vec<String> = doc.pages[0].blocks.iter().map(|b| b.id.clone()).collect();
        assert_eq!(ordered_ids, vec!["b2", "b4", "b1", "b3"]);
    }

    #[test]
    fn test_xy_cut_two_column_academic_paper_order() {
        // Full-width title, interleaved 2-column body (left col overlaps right col vertically), full-width footer
        let title = make_block("title", 50.0, 40.0, 550.0, 90.0);
        let left1 = make_block("left1", 50.0, 120.0, 280.0, 220.0);
        let right1 = make_block("right1", 315.0, 125.0, 550.0, 230.0);
        let left2 = make_block("left2", 50.0, 240.0, 280.0, 360.0);
        let right2 = make_block("right2", 315.0, 245.0, 550.0, 355.0);
        let footer = make_block("footer", 50.0, 400.0, 550.0, 440.0);

        // Intentionally shuffled input order
        let page = Page::new(
            0,
            600.0,
            800.0,
            vec![right2, left2, footer, right1, title, left1],
        );
        let mut doc = Document::new("paper.pdf".to_string(), vec![page]);
        let ctx = PipelineContext::new(
            crate::config::PipelineConfig::default(),
            crate::context::ServiceRegistry::new(),
        );

        OrderProcessor.process(&mut doc, &ctx).expect("xy-cut ok");
        let ids: Vec<String> = doc.pages[0].blocks.iter().map(|b| b.id.clone()).collect();
        assert_eq!(
            ids,
            vec!["title", "left1", "left2", "right1", "right2", "footer"]
        );
    }
}
