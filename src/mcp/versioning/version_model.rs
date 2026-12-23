//! Inputs and outputs of the tools that change nodes and read their history.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::graph::node_constants::{MAX_BODY_CHARS, MAX_TITLE_CHARS};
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
    /// Version number.
    pub revision: i32,
    /// Title at that revision.
    pub title: String,
    /// Full text at that revision.
    pub body: String,
    /// When that revision was made (RFC 3339, UTC).
    pub updated_at: String,
    /// Whether the node was deleted at that revision.
    pub deleted: bool,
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
            revision: version.revision,
            title: version.title,
            body: version.body,
            updated_at: version.updated_at.to_rfc3339(),
            deleted: version.deleted,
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
