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
pub use pdf_provider::PdfProvider;
pub use page_cache::PageCache;
pub use text_normalizer::{normalize_text, is_garbled};
