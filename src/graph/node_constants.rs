//! Limits and defaults of nodes.

/// Largest number of characters in a title.
pub const MAX_TITLE_CHARS: usize = 200;
/// Largest number of characters in a body. It is low until long notes are split into
/// passages: the memory and time to embed one passage grow steeply with its length.
pub const MAX_BODY_CHARS: usize = 2000;
/// Node type used when none is given.
pub const DEFAULT_NODE_TYPE: &str = "note";
/// Largest number of nodes a listing returns.
pub const MAX_LISTED_NODES: u32 = 500;
