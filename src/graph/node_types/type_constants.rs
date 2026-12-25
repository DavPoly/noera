//! Limits of node types.

use std::sync::LazyLock;

/// Largest number of characters in a type name.
pub const MAX_TYPE_NAME_CHARS: usize = 50;
/// Lowercase snake case starting with a letter, at most [`MAX_TYPE_NAME_CHARS`] long.
pub static TYPE_NAME_PATTERN: LazyLock<String> = LazyLock::new(|| -> String {
    let max_after_first: usize = MAX_TYPE_NAME_CHARS - 1;
    format!("^[a-z][a-z0-9_]{{0,{max_after_first}}}$")
});
/// Largest number of characters in a type description, after trimming.
pub const MAX_TYPE_DESCRIPTION_CHARS: usize = 500;
