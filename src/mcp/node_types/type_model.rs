//! Inputs and outputs of the node type tools.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::common::constants::NAME_PATTERN;
use crate::graph::node_types::type_constants::MAX_TYPE_DESCRIPTION_CHARS;
use crate::graph::node_types::type_model::NodeType;

/// Input of `define_type`.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DefineTypeInput {
    /// Name of the type, in lowercase snake case.
    #[schemars(regex(pattern = NAME_PATTERN.as_str()))]
    pub name: String,
    /// What belongs in this type. Must not be blank.
    #[schemars(length(min = 1, max = MAX_TYPE_DESCRIPTION_CHARS))]
    pub description: String,
}

/// Input of `list_types_and_relations`, which takes none.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
// Some clients refuse an object schema without `properties`.
#[schemars(extend("properties" = {}))]
pub struct ListTypesAndRelationsInput {}

/// One node type.
#[derive(Debug, Serialize, JsonSchema)]
pub struct TypeOutput {
    /// Name of the type.
    pub name: String,
    /// What belongs in it.
    pub description: String,
}

impl From<NodeType> for TypeOutput {
    fn from(node_type: NodeType) -> Self {
        Self {
            name: node_type.name,
            description: node_type.description,
        }
    }
}

/// Output of `list_types_and_relations`.
#[derive(Debug, Serialize, JsonSchema)]
pub struct ListTypesAndRelationsOutput {
    /// Every type, ordered by name.
    pub types: Vec<TypeOutput>,
    /// Every relationship name ever used to connect nodes, in alphabetical order.
    pub relations: Vec<String>,
}
