//! Shapes of nodes and the validation of new ones.

use sqlx::types::chrono::{DateTime, Utc};
use uuid::Uuid;

use super::node_constants::{MAX_BODY_CHARS, MAX_LIST_LIMIT, MAX_TITLE_CHARS};
use crate::common::errors::ValidationError;
use crate::common::validation::check_text;

/// A stored node.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct Node {
    /// Identifier.
    pub id: Uuid,
    /// Name of the node type.
    pub node_type: String,
    /// Short name of the node.
    pub title: String,
    /// Full text.
    pub body: String,
    /// Version number, starting at 1.
    pub revision: i32,
    /// When the node was saved.
    pub created_at: DateTime<Utc>,
    /// When the node last changed.
    pub updated_at: DateTime<Utc>,
    /// When the node was deleted, if it was.
    pub deleted_at: Option<DateTime<Utc>>,
}

/// Checks that a title is not blank, not too long and can be stored.
pub(super) fn check_title(title: &str) -> Result<(), ValidationError> {
    if title.trim().is_empty() {
        return Err(ValidationError::Blank { field: "title" });
    }
    check_text("title", title, MAX_TITLE_CHARS)
}

/// Checks that a body is not too long and can be stored.
pub(super) fn check_body(body: &str) -> Result<(), ValidationError> {
    check_text("body", body, MAX_BODY_CHARS)
}

/// A node that passed validation and is ready to be saved.
#[derive(Debug, Clone)]
pub struct NewNode {
    node_type: String,
    title: String,
    body: String,
}

impl NewNode {
    /// Checks the limits of a node before it is saved.
    ///
    /// # Errors
    ///
    /// Returns [`ValidationError`] when the title is blank or longer than
    /// [`MAX_TITLE_CHARS`], the body is longer than [`MAX_BODY_CHARS`], or either holds
    /// a NUL character.
    pub fn new(node_type: String, title: String, body: String) -> Result<Self, ValidationError> {
        check_title(&title)?;
        check_body(&body)?;
        check_text("type", &node_type, MAX_TITLE_CHARS)?;
        Ok(Self {
            node_type,
            title,
            body,
        })
    }

    /// Name of the node type.
    #[must_use]
    pub fn node_type(&self) -> &str {
        &self.node_type
    }

    /// Short name of the node.
    #[must_use]
    pub fn title(&self) -> &str {
        &self.title
    }

    /// Full text.
    #[must_use]
    pub fn body(&self) -> &str {
        &self.body
    }
}

/// A page of nodes that passed validation.
#[derive(Debug, Clone)]
pub struct ListRequest {
    node_type: Option<String>,
    deleted: bool,
    limit: u32,
    offset: u32,
}

impl ListRequest {
    /// Checks the limits of a listing. `deleted` picks the deleted nodes instead of the
    /// live ones.
    ///
    /// # Errors
    ///
    /// Returns [`ValidationError`] when the limit is outside 1 to [`MAX_LIST_LIMIT`] or
    /// the type cannot be a type name.
    pub fn new(
        node_type: Option<String>,
        deleted: bool,
        limit: u32,
        offset: u32,
    ) -> Result<Self, ValidationError> {
        if let Some(node_type) = &node_type {
            check_text("type", node_type, MAX_TITLE_CHARS)?;
        }
        if !(1..=MAX_LIST_LIMIT).contains(&limit) {
            return Err(ValidationError::OutOfRange {
                field: "limit",
                min: 1,
                max: MAX_LIST_LIMIT,
            });
        }
        Ok(Self {
            node_type,
            deleted,
            limit,
            offset,
        })
    }

    /// The only type wanted, or `None` for all.
    #[must_use]
    pub fn node_type(&self) -> Option<&str> {
        self.node_type.as_deref()
    }

    /// Whether the deleted nodes are wanted.
    #[must_use]
    pub fn deleted(&self) -> bool {
        self.deleted
    }

    /// Largest number of nodes wanted.
    #[must_use]
    pub fn limit(&self) -> u32 {
        self.limit
    }

    /// Number of nodes to skip.
    #[must_use]
    pub fn offset(&self) -> u32 {
        self.offset
    }
}

/// A node as listed, without its body.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct NodeSummary {
    /// Identifier.
    pub id: Uuid,
    /// Name of the node type.
    pub node_type: String,
    /// Short name of the node.
    pub title: String,
    /// Version number.
    pub revision: i32,
    /// When the node last changed.
    pub updated_at: DateTime<Utc>,
    /// When the node was deleted, if it was.
    pub deleted_at: Option<DateTime<Utc>>,
}

/// One page of a listing.
#[derive(Debug, Clone)]
pub struct NodePage {
    /// The nodes of this page.
    pub nodes: Vec<NodeSummary>,
    /// How many nodes the listing covers over all its pages.
    pub total: i64,
    /// Offset of the next page, or `None` on the last one.
    pub next_offset: Option<u32>,
}

impl NodePage {
    /// The page that `request` asked for. `nodes` and `total` must be read from the same
    /// state of the database.
    #[must_use]
    pub fn new(request: &ListRequest, nodes: Vec<NodeSummary>, total: i64) -> Self {
        let next_offset: Option<u32> = request
            .offset
            .checked_add(request.limit)
            .filter(|next: &u32| -> bool { i64::from(*next) < total });
        Self {
            nodes,
            total,
            next_offset,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn new_note(title: &str, body: &str) -> Result<NewNode, ValidationError> {
        NewNode::new("note".to_owned(), title.to_owned(), body.to_owned())
    }

    #[test]
    fn longest_title_and_body_are_accepted() {
        // Multi-byte characters show that the limits count characters, not bytes.
        let title: String = "é".repeat(MAX_TITLE_CHARS);
        let body: String = "é".repeat(MAX_BODY_CHARS);

        assert!(new_note(&title, &body).is_ok());
    }

    #[test]
    fn shortest_title_with_empty_body_is_accepted() {
        assert!(new_note("a", "").is_ok());
    }

    #[test]
    fn blank_title_is_rejected() {
        for title in ["", "  \n"] {
            let error: Option<ValidationError> = new_note(title, "body").err();

            assert_eq!(error, Some(ValidationError::Blank { field: "title" }));
        }
    }

    #[test]
    fn text_over_the_limit_is_rejected() {
        let title: Option<ValidationError> = new_note(&"a".repeat(MAX_TITLE_CHARS + 1), "").err();
        let body: Option<ValidationError> = new_note("a", &"a".repeat(MAX_BODY_CHARS + 1)).err();

        assert_eq!(
            title,
            Some(ValidationError::TooLong {
                field: "title",
                max: 200
            })
        );
        assert_eq!(
            body,
            Some(ValidationError::TooLong {
                field: "body",
                max: 2000
            })
        );
    }

    #[test]
    fn nul_character_is_rejected() {
        let error: Option<ValidationError> = new_note("a", "a\0b").err();

        assert_eq!(error, Some(ValidationError::NulCharacter { field: "body" }));
    }
}
