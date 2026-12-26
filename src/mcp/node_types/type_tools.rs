//! The tools that define and list node types.

use rmcp::handler::server::wrapper::{Json, Parameters};
use rmcp::{tool, tool_router};
use tokio_util::sync::CancellationToken;

use super::type_constants::{DEFINE_TYPE_DESCRIPTION, LIST_TYPES_AND_RELATIONS_DESCRIPTION};
use super::type_model::{
    DefineTypeInput, ListTypesAndRelationsInput, ListTypesAndRelationsOutput, TypeOutput,
};
use crate::common::errors::{Error, ValidationError};
use crate::graph::node_types::type_model::{NewNodeType, NodeType};
use crate::mcp::tool_server::{ToolServer, report};

#[tool_router(router = type_router, vis = "pub(in crate::mcp)")]
impl ToolServer {
    #[tool(
        description = DEFINE_TYPE_DESCRIPTION,
        annotations(read_only_hint = false, destructive_hint = false, open_world_hint = false)
    )]
    async fn define_type(
        &self,
        Parameters(input): Parameters<DefineTypeInput>,
        cancellation: CancellationToken,
    ) -> Result<Json<TypeOutput>, String> {
        let new_type: NewNodeType = NewNodeType::new(&input.name, &input.description)
            .map_err(|error: ValidationError| -> String { report("define_type", &error.into()) })?;
        let defined: NodeType = self
            .types
            .define(new_type, || -> bool { cancellation.is_cancelled() })
            .await
            .map_err(|error: Error| -> String { report("define_type", &error) })?;
        tracing::info!("node type defined");
        Ok(Json(defined.into()))
    }

    #[tool(
        description = LIST_TYPES_AND_RELATIONS_DESCRIPTION,
        annotations(read_only_hint = true, open_world_hint = false)
    )]
    async fn list_types_and_relations(
        &self,
        Parameters(ListTypesAndRelationsInput {}): Parameters<ListTypesAndRelationsInput>,
    ) -> Result<Json<ListTypesAndRelationsOutput>, String> {
        let types: Vec<NodeType> = self
            .types
            .list()
            .await
            .map_err(|error: Error| -> String { report("list_types_and_relations", &error) })?;
        let relations: Vec<String> = self
            .edges
            .relations()
            .await
            .map_err(|error: Error| -> String { report("list_types_and_relations", &error) })?;
        Ok(Json(ListTypesAndRelationsOutput {
            types: types.into_iter().map(Into::into).collect(),
            relations,
        }))
    }
}
