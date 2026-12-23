//! Splitting a Markdown body into passages.

mod markdown_outline;
pub mod passage_model;
mod passage_packer;

use markdown_outline::outline;
use passage_model::Passage;
use passage_packer::Packer;

/// Splits a Markdown body into passages of at most `max_chars` characters.
///
/// A passage starts at each heading that is not inside a block quote or list. A longer section is
/// cut between top-level blocks, then lines, then words, then characters. Contents are slices of
/// `body` in order, none of them blank, and together they hold all its non-whitespace text.
///
/// A `max_chars` of 0 allows no text at all, so it returns no passages.
///
/// ```
/// use noera::retrieval::chunking::split_markdown;
///
/// let passages = split_markdown("# Trip\n\n## Food\n\nRamen.", 100);
/// assert_eq!(passages[1].heading_path, ["Trip", "Food"]);
/// assert_eq!(passages[1].content, "## Food\n\nRamen.");
/// ```
#[must_use]
pub fn split_markdown(body: &str, max_chars: usize) -> Vec<Passage> {
    if max_chars == 0 {
        return Vec::new();
    }
    let mut packer = Packer::new(body, max_chars);
    let mut passages = Vec::new();
    for section in outline(body, max_chars) {
        for content in packer.pack(&section) {
            let heading_path = section.heading_path.clone();
            passages.push(Passage {
                heading_path,
                content: content.to_owned(),
            });
        }
    }
    passages
}
