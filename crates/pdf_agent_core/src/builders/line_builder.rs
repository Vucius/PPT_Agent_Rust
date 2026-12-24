use crate::schema::line::Line;

pub struct LineBuilder;

impl LineBuilder {
    pub fn group_lines(&self, mut lines: Vec<Line>) -> Vec<Line> {
        lines.sort_by(|a, b| a.bbox.y0.partial_cmp(&b.bbox.y0).unwrap_or(std::cmp::Ordering::Equal));
        lines
    }
}
