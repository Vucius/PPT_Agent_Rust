pub mod block_fix;
pub mod table_merge;
pub mod math_fix;
pub mod text_rewrite;

pub use block_fix::build_block_fix_prompt;
pub use table_merge::build_table_merge_prompt;
pub use math_fix::build_math_fix_prompt;
pub use text_rewrite::build_text_rewrite_prompt;
