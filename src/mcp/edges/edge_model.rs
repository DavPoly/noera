//! Inputs and outputs of the connection tools.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::common::constants::NAME_PATTERN;
use crate::graph::edges::edge_constants::{DEFAULT_DEPTH, MAX_DEPTH, MAX_NOTE_CHARS};
use crate::graph::edges::edge_model::{Neighbor, Neighborhood};

/// Input of `connect`.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ConnectInput {
    /// Node the connection starts at, a UUID.
    pub from: String,
    /// Node the connection points to, a UUID.
    pub to: String,
    /// Name of the relationship, in lowercase snake case.
    #[schemars(regex(pattern = NAME_PATTERN.as_str()))]
    pub relation: String,
    /// Why the two are connected. Must not be blank.
    #[schemars(length(min = 1, max = MAX_NOTE_CHARS))]
    pub note: Option<String>,
}

/// Input of `disconnect`.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DisconnectInput {
    /// Node the connection starts at, a UUID.
    pub from: String,
    /// Node the connection points to, a UUID.
    pub to: String,
    /// Name of the relationship.
    #[schemars(regex(pattern = NAME_PATTERN.as_str()))]
    pub relation: String,
}

/// The ends and relation of a connection.
#[derive(Debug, Serialize, JsonSchema)]
pub struct ConnectionOutput {
    /// Node the connection starts at.
    pub from: String,
    /// Node the connection points to.
    pub to: String,
    /// Name of the relationship.
    pub relation: String,
}

/// A connection with its note.
#[derive(Debug, Serialize, JsonSchema)]
pub struct ConnectedOutput {
    /// The connection.
    #[serde(flatten)]
    pub connection: ConnectionOutput,
    /// The note of the connection, or null.
    pub note: Option<String>,
}

/// Input of `neighbors`.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NeighborsInput {
    /// Node to start at, a UUID.
    pub id: String,
    /// Most steps away.
    #[serde(default = "default_depth")]
    #[schemars(range(min = 1, max = MAX_DEPTH))]
    pub depth: u32,
    /// Follow only this relationship.
    #[schemars(regex(pattern = NAME_PATTERN.as_str()))]
    pub relation: Option<String>,
}

fn default_depth() -> u32 {
    DEFAULT_DEPTH
}

/// Output of `neighbors`.
#[derive(Debug, Serialize, JsonSchema)]
pub struct NeighborsOutput {
    /// Nearest first.
    pub neighbors: Vec<NeighborOutput>,
    /// Number of matches, including those left out.
    pub total: i64,
}

/// One result of `neighbors`.
#[derive(Debug, Serialize, JsonSchema)]
pub struct NeighborOutput {
    /// Identifier of the node.
    pub id: String,
    /// Kind of node.
    #[serde(rename = "type")]
    pub node_type: String,
    /// Name of the node.
    pub title: String,
    /// Steps from the start.
    pub distance: i32,
    /// The last step to this node.
    pub connection: ConnectedOutput,
}

impl From<Neighborhood> for NeighborsOutput {
    fn from(found: Neighborhood) -> Self {
        Self {
            neighbors: found.neighbors.into_iter().map(Into::into).collect(),
            total: found.total,
        }
    }
}

impl From<Neighbor> for NeighborOutput {
    fn from(neighbor: Neighbor) -> Self {
        Self {
            id: neighbor.id.to_string(),
            node_type: neighbor.node_type,
            title: neighbor.title,
            distance: neighbor.distance,
            connection: ConnectedOutput {
                connection: ConnectionOutput {
                    from: neighbor.source_id.to_string(),
                    to: neighbor.target_id.to_string(),
                    relation: neighbor.relation,
                },
                note: neighbor.note,
            },
        }
    }
}
