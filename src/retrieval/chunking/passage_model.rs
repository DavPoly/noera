//! The shape of one passage.

/// A part of a Markdown body that is small enough to embed on its own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Passage {
    /// Titles of the enclosing headings and of the passage's own heading, outermost first.
    /// Empty before the first heading. A title longer than the passage limit is cut to it.
    pub heading_path: Vec<String>,
    /// Source text of the body, the heading line included.
    pub content: String,
}
