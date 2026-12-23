//! Inputs of the tools that change nodes.

use schemars::JsonSchema;
use serde::Deserialize;

use crate::graph::node_constants::{MAX_BODY_CHARS, MAX_TITLE_CHARS};

/// Input of `update_node`.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateNodeInput {
    /// Identifier of the node, a UUID.
    pub id: String,
    /// Revision the change was made from.
    pub expected_revision: i32,
    /// New title. Must not be blank.
    #[schemars(length(min = 1, max = MAX_TITLE_CHARS))]
    pub title: Option<String>,
    /// New full text.
    #[schemars(length(max = MAX_BODY_CHARS))]
    pub body: Option<String>,
}
