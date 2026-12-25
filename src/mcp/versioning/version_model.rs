//! Inputs and outputs of the tools that change and list nodes.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sqlx::types::chrono::{DateTime, Utc};

use crate::graph::node_constants::{
    DEFAULT_LIST_LIMIT, MAX_BODY_CHARS, MAX_LIST_LIMIT, MAX_TITLE_CHARS,
};
use crate::graph::node_model::{NodePage, NodeSummary};
use crate::graph::versioning::version_model::{History, Version, VersionSummary};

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

/// Input of `delete_node` and `restore_node`.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ChangeStateInput {
    /// Identifier of the node, a UUID.
    pub id: String,
    /// Revision the node is at now.
    pub expected_revision: i32,
}

/// Input of `revert_node`.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RevertNodeInput {
    /// Identifier of the node, a UUID.
    pub id: String,
    /// Earlier revision whose title and body to bring back.
    pub revision: i32,
    /// Revision the node is at now.
    pub expected_revision: i32,
}

/// Input of `get_history`.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GetHistoryInput {
    /// Identifier of the node, a UUID.
    pub id: String,
    /// Revision to return with its body.
    pub revision: Option<i32>,
}

/// Output of `get_history`.
#[derive(Debug, Serialize, JsonSchema)]
pub struct HistoryOutput {
    /// Revision the node is at now.
    pub current_revision: i32,
    /// The newest versions, the current one first.
    pub versions: Vec<VersionSummaryOutput>,
    /// The version asked for, or null.
    pub version: Option<VersionOutput>,
}

/// One version in a history.
#[derive(Debug, Serialize, JsonSchema)]
pub struct VersionSummaryOutput {
    /// Version number.
    pub revision: i32,
    /// Title at that revision.
    pub title: String,
    /// When that revision was made (RFC 3339, UTC).
    pub updated_at: String,
    /// Whether the node was deleted at that revision.
    pub deleted: bool,
}

/// One version with its body.
#[derive(Debug, Serialize, JsonSchema)]
pub struct VersionOutput {
    /// Everything but the body.
    #[serde(flatten)]
    pub summary: VersionSummaryOutput,
    /// Full text at that revision.
    pub body: String,
}

impl From<VersionSummary> for VersionSummaryOutput {
    fn from(version: VersionSummary) -> Self {
        Self {
            revision: version.revision,
            title: version.title,
            updated_at: version.updated_at.to_rfc3339(),
            deleted: version.deleted,
        }
    }
}

impl From<Version> for VersionOutput {
    fn from(version: Version) -> Self {
        Self {
            summary: version.summary.into(),
            body: version.body,
        }
    }
}

impl From<History> for HistoryOutput {
    fn from(history: History) -> Self {
        Self {
            current_revision: history.current_revision,
            versions: history.versions.into_iter().map(Into::into).collect(),
            version: history.version.map(Into::into),
        }
    }
}

/// Input of `list_nodes`.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ListNodesInput {
    /// Only nodes of this type.
    #[serde(rename = "type")]
    pub node_type: Option<String>,
    /// List the deleted nodes instead of the live ones.
    #[serde(default)]
    pub deleted: bool,
    /// Largest number of nodes.
    #[serde(default = "default_list_limit")]
    #[schemars(range(min = 1, max = MAX_LIST_LIMIT))]
    pub limit: u32,
    /// Number of nodes to skip.
    #[serde(default)]
    pub offset: u32,
}

fn default_list_limit() -> u32 {
    DEFAULT_LIST_LIMIT
}

/// Output of `list_nodes`.
#[derive(Debug, Serialize, JsonSchema)]
pub struct ListNodesOutput {
    /// The nodes, the latest change first.
    pub nodes: Vec<ListedNodeOutput>,
    /// Number of matching nodes over all pages.
    pub total: i64,
    /// Offset of the next page, or null on the last page.
    pub next_offset: Option<u32>,
}

impl From<NodePage> for ListNodesOutput {
    fn from(page: NodePage) -> Self {
        Self {
            nodes: page.nodes.into_iter().map(Into::into).collect(),
            total: page.total,
            next_offset: page.next_offset,
        }
    }
}

/// One node of a list.
#[derive(Debug, Serialize, JsonSchema)]
pub struct ListedNodeOutput {
    /// Identifier of the node.
    pub id: String,
    /// Kind of node.
    #[serde(rename = "type")]
    pub node_type: String,
    /// Name of the node.
    pub title: String,
    /// Version number.
    pub revision: i32,
    /// When the node last changed (RFC 3339, UTC).
    pub updated_at: String,
    /// When the node was deleted, or null.
    pub deleted_at: Option<String>,
}

impl From<NodeSummary> for ListedNodeOutput {
    fn from(node: NodeSummary) -> Self {
        Self {
            id: node.id.to_string(),
            node_type: node.node_type,
            title: node.title,
            revision: node.revision,
            updated_at: node.updated_at.to_rfc3339(),
            deleted_at: node
                .deleted_at
                .map(|time: DateTime<Utc>| -> String { time.to_rfc3339() }),
        }
    }
}
