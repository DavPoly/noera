//! Shapes of node types and the validation of new ones.

use super::type_constants::{MAX_TYPE_DESCRIPTION_CHARS, MAX_TYPE_NAME_CHARS};
use crate::common::errors::ValidationError;
use crate::common::validation::check_text;

/// A category of nodes.
#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct NodeType {
    /// Name that nodes refer to.
    pub name: String,
    /// What belongs in this type.
    pub description: String,
}

/// A node type that passed validation and is ready to be saved.
#[derive(Debug, Clone)]
pub struct NewNodeType(NodeType);

impl NewNodeType {
    /// Checks the name and trims the description.
    ///
    /// # Errors
    ///
    /// Returns [`ValidationError`] when the name is not 1 to [`MAX_TYPE_NAME_CHARS`] characters
    /// of `a-z`, `0-9` and `_` starting with a letter, or the trimmed description is blank,
    /// longer than [`MAX_TYPE_DESCRIPTION_CHARS`] or holds a NUL character.
    pub fn new(name: &str, description: &str) -> Result<Self, ValidationError> {
        if !is_type_name(name) {
            return Err(ValidationError::InvalidTypeName {
                max: MAX_TYPE_NAME_CHARS,
            });
        }
        let description: &str = description.trim();
        if description.is_empty() {
            return Err(ValidationError::Blank {
                field: "description",
            });
        }
        check_text("description", description, MAX_TYPE_DESCRIPTION_CHARS)?;
        Ok(Self(NodeType {
            name: name.to_owned(),
            description: description.to_owned(),
        }))
    }

    /// The type as it will be stored.
    #[must_use]
    pub fn node_type(&self) -> &NodeType {
        &self.0
    }

    /// Gives up the type.
    #[must_use]
    pub fn into_node_type(self) -> NodeType {
        self.0
    }
}

fn is_type_name(name: &str) -> bool {
    // Every accepted character is one byte, so the byte length is the character count.
    name.len() <= MAX_TYPE_NAME_CHARS
        && name.starts_with(|first: char| -> bool { first.is_ascii_lowercase() })
        && name.bytes().all(|byte: u8| -> bool {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_'
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snake_case_name_up_to_the_limit_is_accepted() {
        for name in ["a", "to_do2", &"a".repeat(MAX_TYPE_NAME_CHARS)] {
            assert!(NewNodeType::new(name, "d").is_ok(), "{name}");
        }
    }

    #[test]
    fn name_outside_snake_case_or_over_the_limit_is_rejected() {
        let too_long: String = "a".repeat(MAX_TYPE_NAME_CHARS + 1);
        for name in ["", "To", "2a", "_a", "a-b", "a b", "é", "a\n", &too_long] {
            let error: Option<ValidationError> = NewNodeType::new(name, "d").err();

            let expected: ValidationError = ValidationError::InvalidTypeName {
                max: MAX_TYPE_NAME_CHARS,
            };
            assert_eq!(error, Some(expected), "{name:?}");
        }
    }

    #[test]
    fn description_is_trimmed_before_the_length_limit_applies() {
        let longest: String = "é".repeat(MAX_TYPE_DESCRIPTION_CHARS);

        let trimmed: Option<String> = NewNodeType::new("a", &format!(" {longest}\n"))
            .ok()
            .map(|new_type: NewNodeType| -> String { new_type.into_node_type().description });

        assert_eq!(trimmed.as_deref(), Some(longest.as_str()));
    }

    #[test]
    fn blank_too_long_or_nul_description_is_rejected() {
        let too_long: String = "é".repeat(MAX_TYPE_DESCRIPTION_CHARS + 1);
        for description in [" \n", &too_long, "a\0b"] {
            assert!(NewNodeType::new("a", description).is_err());
        }
    }
}
