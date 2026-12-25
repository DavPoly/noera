//! Limits of node types.

/// Largest number of characters in a type name.
pub const MAX_TYPE_NAME_CHARS: usize = 50;
/// Lowercase snake case starting with a letter, at most [`MAX_TYPE_NAME_CHARS`] long.
pub const TYPE_NAME_PATTERN: &str = "^[a-z][a-z0-9_]{0,49}$";
/// Largest number of characters in a type description, after trimming.
pub const MAX_TYPE_DESCRIPTION_CHARS: usize = 500;
