pub mod layout_box;
pub mod detection_box;
pub mod recognition_result;

pub use detection_box::{DetectionBox, DetectionLabel};
pub use layout_box::{class_name, LayoutBox};
pub use recognition_result::{CharBox, RecognitionResult};
