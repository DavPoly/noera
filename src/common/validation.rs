//! Checks of untrusted text shared by the features.

use super::errors::ValidationError;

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
