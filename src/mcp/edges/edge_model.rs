//! Inputs and outputs of the connection tools.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::common::constants::NAME_PATTERN;
use crate::graph::edges::edge_constants::MAX_NOTE_CHARS;

/// The two ends of a connection, part of the input of `connect` and `disconnect`.
#[derive(Debug, Deserialize, JsonSchema)]
pub struct EndsInput {
    /// Node the connection starts at, a UUID.
    pub from: String,
    /// Node the connection points to, a UUID.
    pub to: String,
}

/// Input of `connect`.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ConnectInput {
    /// The nodes to connect or disconnect.
    #[serde(flatten)]
    pub ends: EndsInput,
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
    /// The nodes to connect or disconnect.
    #[serde(flatten)]
    pub ends: EndsInput,
    /// Name of the relationship.
    #[schemars(regex(pattern = NAME_PATTERN.as_str()))]
    pub relation: String,
}

/// Output of `disconnect`, and part of the output of `connect`.
#[derive(Debug, Serialize, JsonSchema)]
pub struct ConnectionOutput {
    /// Node the connection starts at.
    pub from: String,
    /// Node the connection points to.
    pub to: String,
    /// Name of the relationship.
    pub relation: String,
}

/// Output of `connect`.
#[derive(Debug, Serialize, JsonSchema)]
pub struct ConnectedOutput {
    /// The connection made.
    #[serde(flatten)]
    pub connection: ConnectionOutput,
    /// The note of the connection, or null.
    pub note: Option<String>,
}
