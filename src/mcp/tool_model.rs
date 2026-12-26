//! Inputs and outputs of the tools, from which their JSON schemas are generated.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sqlx::types::chrono::{DateTime, Utc};

use crate::graph::node_constants::{DEFAULT_NODE_TYPE, MAX_BODY_CHARS, MAX_TITLE_CHARS};
use crate::graph::node_model::Node;
use crate::retrieval::search::search_constants::{
    DEFAULT_RESULT_LIMIT, MAX_QUERY_CHARS, MAX_RESULT_LIMIT,
};
use crate::retrieval::search::search_model::SearchHit;

/// Input of `create_node`.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateNodeInput {
    /// Kind of node.
    #[serde(rename = "type", default = "default_node_type")]
    pub node_type: String,
    /// Short, specific name of the node. Must not be blank.
    #[schemars(length(min = 1, max = MAX_TITLE_CHARS))]
    pub title: String,
    /// Full text to remember. May be empty.
    #[schemars(length(max = MAX_BODY_CHARS))]
    pub body: String,
}

fn default_node_type() -> String {
    DEFAULT_NODE_TYPE.to_owned()
}

/// Output of `create_node` and of every tool that changes a node.
#[derive(Debug, Serialize, JsonSchema)]
pub struct SavedNodeOutput {
    /// Identifier of the node.
    pub id: String,
    /// Kind of node.
    #[serde(rename = "type")]
    pub node_type: String,
    /// Name of the node.
    pub title: String,
    /// Version number.
    pub revision: i32,
}

impl From<Node> for SavedNodeOutput {
    fn from(node: Node) -> Self {
        Self {
            id: node.id.to_string(),
            node_type: node.node_type,
            title: node.title,
            revision: node.revision,
        }
    }
}

/// Input of `get_node`.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GetNodeInput {
    /// Identifier of the node, a UUID.
    pub id: String,
}

/// Output of `get_node`.
#[derive(Debug, Serialize, JsonSchema)]
pub struct NodeOutput {
    /// Identifier of the node.
    pub id: String,
    /// Kind of node.
    #[serde(rename = "type")]
    pub node_type: String,
    /// Name of the node.
    pub title: String,
    /// Full text.
    pub body: String,
    /// Version number.
    pub revision: i32,
    /// When the node was saved (RFC 3339, UTC).
    pub created_at: String,
    /// When the node last changed (RFC 3339, UTC).
    pub updated_at: String,
    /// When the node was deleted, or null.
    pub deleted_at: Option<String>,
}

impl From<Node> for NodeOutput {
    fn from(node: Node) -> Self {
        Self {
            id: node.id.to_string(),
            node_type: node.node_type,
            title: node.title,
            body: node.body,
            revision: node.revision,
            created_at: node.created_at.to_rfc3339(),
            updated_at: node.updated_at.to_rfc3339(),
            deleted_at: node
                .deleted_at
                .map(|time: DateTime<Utc>| -> String { time.to_rfc3339() }),
        }
    }
}

/// Input of `search`.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SearchInput {
    /// What to look for, as a sentence or phrase. Must not be blank.
    #[schemars(length(min = 1, max = MAX_QUERY_CHARS))]
    pub query: String,
    /// Largest number of results.
    #[serde(default = "default_result_limit")]
    #[schemars(range(min = 1, max = MAX_RESULT_LIMIT))]
    pub limit: u32,
}

fn default_result_limit() -> u32 {
    DEFAULT_RESULT_LIMIT
}

/// Output of `search`.
#[derive(Debug, Serialize, JsonSchema)]
pub struct SearchOutput {
    /// Matching passages, best first.
    pub results: Vec<SearchResultOutput>,
}

/// One result of `search`.
#[derive(Debug, Serialize, JsonSchema)]
pub struct SearchResultOutput {
    /// Identifier of the node.
    pub node_id: String,
    /// Kind of node.
    #[serde(rename = "type")]
    pub node_type: String,
    /// Name of the node.
    pub title: String,
    /// Matching text of the node.
    pub passage: String,
    /// Cosine similarity to the query; higher is closer.
    pub score: f64,
}

impl From<SearchHit> for SearchResultOutput {
    fn from(hit: SearchHit) -> Self {
        Self {
            node_id: hit.node_id.to_string(),
            node_type: hit.node_type,
            title: hit.title,
            passage: hit.passage,
            score: hit.score,
        }
    }
}
