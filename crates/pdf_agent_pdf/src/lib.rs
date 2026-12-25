pub mod coordinates;
pub mod error;
pub mod native_text;
pub mod pdf_provider;
pub mod pdfium_backend;
pub mod page_render;
pub mod page_image;
pub mod page_cache;
pub mod text_normalizer;

pub use error::{Error, Result};
pub use page_cache::PageCache;
pub use page_image::{encode_page_image_png, RenderDpi};
pub use pdf_provider::PdfProvider;
pub use pdfium_backend::is_pdfium_available;
pub use text_normalizer::{garbled_ratio, is_garbled, normalize_text};
