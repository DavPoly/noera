//! The tools that change nodes, read their history and list them.

use rmcp::handler::server::wrapper::{Json, Parameters};
use rmcp::{tool, tool_router};
use tokio_util::sync::CancellationToken;

use super::version_constants::{
    DELETE_NODE_DESCRIPTION, GET_HISTORY_DESCRIPTION, LIST_NODES_DESCRIPTION,
    RESTORE_NODE_DESCRIPTION, REVERT_NODE_DESCRIPTION, UPDATE_NODE_DESCRIPTION,
};
use super::version_model::{
    ChangeStateInput, GetHistoryInput, HistoryOutput, ListNodesInput, ListNodesOutput,
    RevertNodeInput, UpdateNodeInput,
};
use crate::common::errors::Error;
use crate::graph::node_model::{ListRequest, Node};
use crate::graph::versioning::version_model::{NodeEdit, Target};
use crate::mcp::tool_model::SavedNodeOutput;
use crate::mcp::tool_server::{ToolServer, parse_id, report};

// The tools spell out their return type: the output schema is read from it.

/// Logs the outcome of a change by id and turns it into the tool's answer.
fn changed(
    tool: &'static str,
    result: Result<Node, Error>,
) -> Result<Json<SavedNodeOutput>, String> {
    let node = result.map_err(|error| report(tool, &error))?;
    tracing::info!(node_id = %node.id, revision = node.revision, tool, "node changed");
    Ok(Json(node.into()))
}

fn target(tool: &'static str, id: &str, expected_revision: i32) -> Result<Target, String> {
    Ok(Target {
        id: parse_id(tool, id)?,
        expected_revision,
    })
}

#[tool_router(router = version_router, vis = "pub(in crate::mcp)")]
impl ToolServer {
    #[tool(
        description = UPDATE_NODE_DESCRIPTION,
        annotations(read_only_hint = false, destructive_hint = true, open_world_hint = false)
    )]
    async fn update_node(
        &self,
        Parameters(input): Parameters<UpdateNodeInput>,
        cancellation: CancellationToken,
    ) -> Result<Json<SavedNodeOutput>, String> {
        let target = target("update_node", &input.id, input.expected_revision)?;
        let edit = NodeEdit::new(input.title, input.body)
            .map_err(|error| report("update_node", &error.into()))?;
        let result = self
            .versions
            .update(target, edit, || cancellation.is_cancelled())
            .await;
        changed("update_node", result)
    }

    #[tool(
        description = DELETE_NODE_DESCRIPTION,
        annotations(read_only_hint = false, destructive_hint = true, open_world_hint = false)
    )]
    async fn delete_node(
        &self,
        Parameters(input): Parameters<ChangeStateInput>,
        cancellation: CancellationToken,
    ) -> Result<Json<SavedNodeOutput>, String> {
        let target = target("delete_node", &input.id, input.expected_revision)?;
        let result = self
            .versions
            .delete(target, || cancellation.is_cancelled())
            .await;
        changed("delete_node", result)
    }

    #[tool(
        description = RESTORE_NODE_DESCRIPTION,
        annotations(read_only_hint = false, destructive_hint = false, open_world_hint = false)
    )]
    async fn restore_node(
        &self,
        Parameters(input): Parameters<ChangeStateInput>,
        cancellation: CancellationToken,
    ) -> Result<Json<SavedNodeOutput>, String> {
        let target = target("restore_node", &input.id, input.expected_revision)?;
        let result = self
            .versions
            .restore(target, || cancellation.is_cancelled())
            .await;
        changed("restore_node", result)
    }

    #[tool(
        description = REVERT_NODE_DESCRIPTION,
        annotations(read_only_hint = false, destructive_hint = true, open_world_hint = false)
    )]
    async fn revert_node(
        &self,
        Parameters(input): Parameters<RevertNodeInput>,
        cancellation: CancellationToken,
    ) -> Result<Json<SavedNodeOutput>, String> {
        let target = target("revert_node", &input.id, input.expected_revision)?;
        let result = self
            .versions
            .revert(target, input.revision, || cancellation.is_cancelled())
            .await;
        changed("revert_node", result)
    }

    #[tool(
        description = GET_HISTORY_DESCRIPTION,
        annotations(read_only_hint = true, open_world_hint = false)
    )]
    async fn get_history(
        &self,
        Parameters(input): Parameters<GetHistoryInput>,
    ) -> Result<Json<HistoryOutput>, String> {
        let id = parse_id("get_history", &input.id)?;
        let history = self
            .versions
            .history(id, input.revision)
            .await
            .map_err(|error| report("get_history", &error))?;
        Ok(Json(history.into()))
    }

    #[tool(
        description = LIST_NODES_DESCRIPTION,
        annotations(read_only_hint = true, open_world_hint = false)
    )]
    async fn list_nodes(
        &self,
        Parameters(input): Parameters<ListNodesInput>,
    ) -> Result<Json<ListNodesOutput>, String> {
        let request = ListRequest::new(input.node_type, input.deleted, input.limit, input.offset)
            .map_err(|error| report("list_nodes", &error.into()))?;
        let nodes = self
            .nodes
            .list(request)
            .await
            .map_err(|error| report("list_nodes", &error))?;
        Ok(Json(ListNodesOutput {
            nodes: nodes.into_iter().map(Into::into).collect(),
        }))
    }
}
