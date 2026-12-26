//! Shapes of connections and the validation of new ones.

use uuid::Uuid;

use super::edge_constants::{MAX_DEPTH, MAX_NOTE_CHARS};
use crate::common::errors::ValidationError;
use crate::common::validation::{check_name, check_text};

/// What tells one connection from another: its two ends and its relation.
#[derive(Debug, Clone)]
pub struct ConnectionKey {
    pub(super) source_id: Uuid,
    pub(super) target_id: Uuid,
    pub(super) relation: String,
}

impl ConnectionKey {
    /// Checks the relation name and that the ends differ.
    ///
    /// # Errors
    ///
    /// Returns [`ValidationError`] when the relation does not follow the rule of type
    /// names, or both ends are the same node.
    pub fn new(source_id: Uuid, target_id: Uuid, relation: &str) -> Result<Self, ValidationError> {
        check_name("relation", relation)?;
        if source_id == target_id {
            return Err(ValidationError::SelfConnection);
        }
        Ok(Self {
            source_id,
            target_id,
            relation: relation.to_owned(),
        })
    }
}

/// A walk along connections that passed validation.
#[derive(Debug, Clone)]
pub struct NeighborRequest {
    pub(super) start_id: Uuid,
    pub(super) depth: u32,
    pub(super) relation: Option<String>,
}

impl NeighborRequest {
    /// Checks the number of steps and the name of the only relation to follow.
    ///
    /// # Errors
    ///
    /// Returns [`ValidationError`] when the depth is not 1 to [`MAX_DEPTH`], or the
    /// relation does not follow the rule of type names.
    pub fn new(
        start_id: Uuid,
        depth: u32,
        relation: Option<String>,
    ) -> Result<Self, ValidationError> {
        if !(1..=MAX_DEPTH).contains(&depth) {
            return Err(ValidationError::OutOfRange {
                field: "depth",
                min: 1,
                max: MAX_DEPTH,
            });
        }
        if let Some(relation) = &relation {
            check_name("relation", relation)?;
        }
        Ok(Self {
            start_id,
            depth,
            relation,
        })
    }
}

/// A node reached from the start, and the connection that reached it.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct Neighbor {
    /// Identifier of the node.
    pub id: Uuid,
    /// Name of the node type.
    pub node_type: String,
    /// Short name of the node.
    pub title: String,
    /// Fewest steps from the start.
    pub distance: i32,
    /// Node the connection starts at.
    pub source_id: Uuid,
    /// Node the connection points to.
    pub target_id: Uuid,
    /// Name of the relationship.
    pub relation: String,
    /// Why the two are connected.
    pub note: Option<String>,
    /// How many nodes were reached, including those left out.
    pub(super) total: i64,
}

/// The result of a walk.
#[derive(Debug, Clone)]
pub struct Neighborhood {
    /// Nearest first, then by title and id, at most
    /// [`MAX_NEIGHBORS`](super::edge_constants::MAX_NEIGHBORS).
    pub neighbors: Vec<Neighbor>,
    /// How many nodes were reached, including those left out.
    pub total: i64,
}

/// A disconnected connection that was brought back.
#[derive(Debug, sqlx::FromRow)]
pub struct RevivedEdge {
    /// The note it had, if any.
    pub(super) note: Option<String>,
}

/// The note of a connection, trimmed and checked.
#[derive(Debug, Clone)]
pub struct Note(String);

impl Note {
    /// Trims and checks a note.
    ///
    /// # Errors
    ///
    /// Returns [`ValidationError`] when the trimmed note is blank, longer than
    /// [`MAX_NOTE_CHARS`] or holds a NUL character.
    pub fn new(text: &str) -> Result<Self, ValidationError> {
        let text: &str = text.trim();
        if text.is_empty() {
            return Err(ValidationError::Blank { field: "note" });
        }
        check_text("note", text, MAX_NOTE_CHARS)?;
        Ok(Self(text.to_owned()))
    }

    pub(super) fn as_str(&self) -> &str {
        &self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(relation: &str) -> Result<ConnectionKey, ValidationError> {
        ConnectionKey::new(Uuid::from_u128(1), Uuid::from_u128(2), relation)
    }

    #[test]
    fn relation_outside_the_type_name_rule_is_rejected() {
        assert!(key("Depends on").is_err());
    }

    #[test]
    fn node_cannot_be_connected_to_itself() {
        let id: Uuid = Uuid::from_u128(1);

        let error: Option<ValidationError> = ConnectionKey::new(id, id, "cites").err();

        assert_eq!(error, Some(ValidationError::SelfConnection));
    }

    #[test]
    fn note_is_trimmed_before_the_length_limit_applies() {
        let longest: String = "é".repeat(MAX_NOTE_CHARS);

        let note: Result<Note, ValidationError> = Note::new(&format!(" {longest}\n"));

        assert_eq!(note.as_ref().map(Note::as_str), Ok(longest.as_str()));
    }

    #[test]
    fn blank_or_too_long_note_is_rejected() {
        for note in [" \n", &"é".repeat(MAX_NOTE_CHARS + 1)] {
            assert!(Note::new(note).is_err());
        }
    }
}
