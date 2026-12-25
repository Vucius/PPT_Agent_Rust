use crate::schema::bbox::BBox;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TableCell {
    pub text: String,
    pub row: usize,
    pub col: usize,
    pub rowspan: usize,
    pub colspan: usize,
    pub bbox: BBox,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TableStructure {
    pub rows: usize,
    pub cols: usize,
    pub cells: Vec<TableCell>,
}

impl TableStructure {
    pub fn new(rows: usize, cols: usize, cells: Vec<TableCell>) -> Self {
        Self { rows, cols, cells }
    }

    pub fn to_markdown(&self) -> String {
        if self.rows == 0 || self.cols == 0 {
            return String::new();
        }
        let mut grid = vec![vec![String::new(); self.cols]; self.rows];
        for cell in &self.cells {
            if cell.row < self.rows && cell.col < self.cols {
                grid[cell.row][cell.col] = cell.text.replace('|', "\\|").replace('\n', " ");
            }
        }

        let mut lines = Vec::new();
        // Header row
        lines.push(format!("| {} |", grid[0].join(" | ")));
        // Separator row
        let sep = vec!["---"; self.cols].join(" | ");
        lines.push(format!("| {} |", sep));
        // Data rows
        for row in grid.iter().take(self.rows).skip(1) {
            lines.push(format!("| {} |", row.join(" | ")));
        }
        lines.join("\n")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_table_structure_to_markdown() {
        let cell00 = TableCell { text: "H1".into(), row: 0, col: 0, rowspan: 1, colspan: 1, bbox: BBox::new(0., 0., 1., 1.) };
        let cell01 = TableCell { text: "H2".into(), row: 0, col: 1, rowspan: 1, colspan: 1, bbox: BBox::new(0., 0., 1., 1.) };
        let cell10 = TableCell { text: "V1".into(), row: 1, col: 0, rowspan: 1, colspan: 1, bbox: BBox::new(0., 0., 1., 1.) };
        let cell11 = TableCell { text: "V2".into(), row: 1, col: 1, rowspan: 1, colspan: 1, bbox: BBox::new(0., 0., 1., 1.) };

        let table = TableStructure::new(2, 2, vec![cell00, cell01, cell10, cell11]);
        let md = table.to_markdown();
        assert!(md.contains("| H1 | H2 |"));
        assert!(md.contains("| --- | --- |"));
        assert!(md.contains("| V1 | V2 |"));
    }
}
