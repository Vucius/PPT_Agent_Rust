use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
pub struct BBox {
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
}

impl BBox {
    pub fn new(x0: f64, y0: f64, x1: f64, y1: f64) -> Self {
        Self { x0, y0, x1, y1 }
    }

    pub fn width(&self) -> f64 {
        self.x1 - self.x0
    }

    pub fn height(&self) -> f64 {
        self.y1 - self.y0
    }

    pub fn merge(&self, other: &BBox) -> Self {
        Self {
            x0: self.x0.min(other.x0),
            y0: self.y0.min(other.y0),
            x1: self.x1.max(other.x1),
            y1: self.y1.max(other.y1),
        }
    }

    pub fn overlaps(&self, other: &BBox) -> bool {
        self.x0 < other.x1 && self.x1 > other.x0 && self.y0 < other.y1 && self.y1 > other.y0
    }

    pub fn contains(&self, x: f64, y: f64) -> bool {
        x >= self.x0 && x <= self.x1 && y >= self.y0 && y <= self.y1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_bbox_width_height() {
        let box1 = BBox::new(10.0, 20.0, 110.0, 70.0);
        assert_eq!(box1.width(), 100.0);
        assert_eq!(box1.height(), 50.0);
    }

    #[test]
    fn test_bbox_merge() {
        let box1 = BBox::new(0.0, 0.0, 10.0, 10.0);
        let box2 = BBox::new(5.0, 5.0, 20.0, 30.0);
        let merged = box1.merge(&box2);
        assert_eq!(merged.x0, 0.0);
        assert_eq!(merged.y0, 0.0);
        assert_eq!(merged.x1, 20.0);
        assert_eq!(merged.y1, 30.0);
    }

    #[test]
    fn test_bbox_overlaps() {
        let box1 = BBox::new(0.0, 0.0, 10.0, 10.0);
        let box2 = BBox::new(5.0, 5.0, 15.0, 15.0);
        let box3 = BBox::new(20.0, 20.0, 30.0, 30.0);
        assert!(box1.overlaps(&box2));
        assert!(!box1.overlaps(&box3));
    }

    #[test]
    fn test_bbox_contains() {
        let box1 = BBox::new(0.0, 0.0, 10.0, 10.0);
        assert!(box1.contains(5.0, 5.0));
        assert!(box1.contains(0.0, 0.0));
        assert!(box1.contains(10.0, 10.0));
        assert!(!box1.contains(15.0, 5.0));
    }
}
