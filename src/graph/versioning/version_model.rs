//! Shapes of changes to nodes.

use uuid::Uuid;

use crate::common::errors::ValidationError;
use crate::graph::node_model::{check_body, check_title};

/// The node a change is meant for, as the caller last saw it.
#[derive(Debug, Clone, Copy)]
pub struct Target {
    /// Identifier of the node.
    pub id: Uuid,
    /// Revision the node must be at for the change to happen.
    pub expected_revision: i32,
}

/// New values for a node that passed validation.
#[derive(Debug, Clone)]
pub struct NodeEdit {
    title: Option<String>,
    body: Option<String>,
}

impl NodeEdit {
    /// Checks the new values; a value left out stays as it is.
    ///
    /// # Errors
    ///
    /// Returns [`ValidationError`] when neither value is given, or one breaks the limits
    /// that apply to a new node.
    pub fn new(title: Option<String>, body: Option<String>) -> Result<Self, ValidationError> {
        if title.is_none() && body.is_none() {
            return Err(ValidationError::NothingToChange);
        }
        title.as_deref().map(check_title).transpose()?;
        body.as_deref().map(check_body).transpose()?;
        Ok(Self { title, body })
    }

    /// Title and body after the change, given those before it.
    #[must_use]
    pub fn apply(self, title: String, body: String) -> (String, String) {
        (self.title.unwrap_or(title), self.body.unwrap_or(body))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edit_without_values_is_rejected() {
        let error = NodeEdit::new(None, None).err();

        assert_eq!(error, Some(ValidationError::NothingToChange));
    }

    #[test]
    fn blank_title_is_rejected() {
        let error = NodeEdit::new(Some(" ".to_owned()), None).err();

        assert_eq!(error, Some(ValidationError::Blank { field: "title" }));
    }

    #[test]
    fn value_left_out_is_kept() {
        let edit = NodeEdit::new(None, Some(String::new())).ok();

        let changed = edit.map(|edit| edit.apply("Old".to_owned(), "Body".to_owned()));

        assert_eq!(changed, Some(("Old".to_owned(), String::new())));
    }
}
