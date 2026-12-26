//! Limits of connections.

/// Largest number of characters in the note of a connection, after trimming.
pub const MAX_NOTE_CHARS: usize = 500;
/// Steps followed from a node when none are given.
pub const DEFAULT_DEPTH: u32 = 1;
/// Most steps that can be followed from a node.
pub const MAX_DEPTH: u32 = 3;
/// Largest number of neighbors returned.
pub const MAX_NEIGHBORS: u32 = 100;
