use crate::schema::block::Block;
use crate::schema::block_type::BlockType;
use crate::schema::line::Line;

pub struct StructureBuilder;

impl StructureBuilder {
    pub fn build_structure(
        &self,
        page_idx: usize,
        layout_blocks: Vec<Block>,
        mut lines: Vec<Line>,
    ) -> Vec<Block> {
        let mut blocks = Vec::new();

        if layout_blocks.is_empty() {
            for (idx, line) in lines.into_iter().enumerate() {
                let id = format!("p{}_b{}", page_idx, idx);
                let text = line.text();
                let bbox = line.bbox.clone();
                let block = Block::new(id, bbox, BlockType::Text, text, vec![line]);
                blocks.push(block);
            }
        } else {
            for mut block in layout_blocks {
                let mut block_lines = Vec::new();
                let bx0 = block.bbox.x0;
                let by0 = block.bbox.y0;
                let bx1 = block.bbox.x1;
                let by1 = block.bbox.y1;

                let mut i = 0;
                while i < lines.len() {
                    let lbox = &lines[i].bbox;
                    let cx = (lbox.x0 + lbox.x1) / 2.0;
                    let cy = (lbox.y0 + lbox.y1) / 2.0;

                    if cx >= bx0 && cx <= bx1 && cy >= by0 && cy <= by1 {
                        block_lines.push(lines.remove(i));
                    } else {
                        i += 1;
                    }
                }

                if !block_lines.is_empty() {
                    block.lines = block_lines;
                    let text = block.lines.iter().map(|l| l.text()).collect::<Vec<_>>().join("\n");
                    block.text = text;
                    blocks.push(block);
                } else if block.block_type == BlockType::Image {
                    blocks.push(block);
                }
            }

            for (idx, line) in lines.into_iter().enumerate() {
                let id = format!("p{}_leftover_b{}", page_idx, idx);
                let text = line.text();
                let bbox = line.bbox.clone();
                let block = Block::new(id, bbox, BlockType::Text, text, vec![line]);
                blocks.push(block);
            }
        }

        blocks
    }
}
