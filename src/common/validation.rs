//! Checks of untrusted text shared by the features.

use std::sync::LazyLock;

use regex::Regex;

use super::constants::{MAX_NAME_CHARS, NAME_PATTERN};
use super::errors::ValidationError;

// The pattern is a constant and the tests compile it, so a failure is a programming error.
#[allow(clippy::expect_used)]
static NAME_REGEX: LazyLock<Regex> = LazyLock::new(|| -> Regex {
    Regex::new(&NAME_PATTERN).expect("NAME_PATTERN is a valid regex")
});

/// Checks a name of a node type or a relation.
///
/// # Errors
///
/// Returns [`ValidationError`] when the name does not match [`NAME_PATTERN`].
pub fn check_name(field: &'static str, name: &str) -> Result<(), ValidationError> {
    if NAME_REGEX.is_match(name) {
        Ok(())
    } else {
        Err(ValidationError::InvalidName {
            field,
            max: MAX_NAME_CHARS,
        })
    }
}

/// Checks the length of a text and that Postgres can store it.
///
/// # Errors
///
/// Returns [`ValidationError`] when the text is too long or holds a NUL character.
pub fn check_text(field: &'static str, text: &str, max: usize) -> Result<(), ValidationError> {
    if text.chars().count() > max {
        return Err(ValidationError::TooLong { field, max });
    }
    if text.contains('\0') {
        return Err(ValidationError::NulCharacter { field });
    }
    Ok(())
}
