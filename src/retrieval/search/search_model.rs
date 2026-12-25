//! A validated search request and its results.

use uuid::Uuid;

use super::search_constants::{MAX_QUERY_CHARS, MAX_RESULT_LIMIT};
use crate::common::errors::ValidationError;
use crate::common::validation::check_text;

/// A search that passed validation.
#[derive(Debug, Clone)]
pub struct SearchRequest {
    query: String,
    limit: u32,
}

impl SearchRequest {
    /// Checks the limits of a search.
    ///
    /// # Errors
    ///
    /// Returns [`ValidationError`] when the query is blank, too long or holds a NUL
    /// character, or the limit is outside 1 to [`MAX_RESULT_LIMIT`].
    pub fn new(query: String, limit: u32) -> Result<Self, ValidationError> {
        if query.trim().is_empty() {
            return Err(ValidationError::Blank { field: "query" });
        }
        check_text("query", &query, MAX_QUERY_CHARS)?;
        if !(1..=MAX_RESULT_LIMIT).contains(&limit) {
            return Err(ValidationError::OutOfRange {
                field: "limit",
                min: 1,
                max: MAX_RESULT_LIMIT,
            });
        }
        Ok(Self { query, limit })
    }

    /// Text to search for.
    #[must_use]
    pub fn query(&self) -> &str {
        &self.query
    }

    /// Largest number of results wanted.
    #[must_use]
    pub fn limit(&self) -> u32 {
        self.limit
    }
}

/// A passage that matched a search.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct SearchHit {
    /// Node the passage belongs to.
    pub node_id: Uuid,
    /// Name of the node type.
    pub node_type: String,
    /// Title of the node.
    pub title: String,
    /// Text of the passage.
    pub passage: String,
    /// Cosine similarity to the query; higher is closer.
    pub score: f64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn query_and_limit_at_their_bounds_are_accepted() {
        assert!(SearchRequest::new("é".repeat(MAX_QUERY_CHARS), 1).is_ok());
        assert!(SearchRequest::new("a".to_owned(), MAX_RESULT_LIMIT).is_ok());
    }

    #[test]
    fn blank_or_long_query_is_rejected() {
        let blank: Option<ValidationError> = SearchRequest::new("   ".to_owned(), 5).err();
        let long: Option<ValidationError> =
            SearchRequest::new("a".repeat(MAX_QUERY_CHARS + 1), 5).err();

        assert_eq!(blank, Some(ValidationError::Blank { field: "query" }));
        assert_eq!(
            long,
            Some(ValidationError::TooLong {
                field: "query",
                max: 2000
            })
        );
    }

    #[test]
    fn query_with_a_nul_character_is_rejected() {
        let error: Option<ValidationError> = SearchRequest::new("a\0b".to_owned(), 5).err();

        assert_eq!(
            error,
            Some(ValidationError::NulCharacter { field: "query" })
        );
    }

    #[test]
    fn limit_outside_the_range_is_rejected() {
        for limit in [0, MAX_RESULT_LIMIT + 1] {
            let error: Option<ValidationError> = SearchRequest::new("a".to_owned(), limit).err();

            assert!(matches!(error, Some(ValidationError::OutOfRange { .. })));
        }
    }
}
