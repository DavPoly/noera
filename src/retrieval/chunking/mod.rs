//! Splitting a Markdown body into passages.

mod markdown_outline;
pub mod passage_model;
mod passage_packer;
mod passage_splitter;

pub use passage_splitter::split_markdown;
