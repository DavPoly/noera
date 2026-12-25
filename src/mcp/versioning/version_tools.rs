//! The tools that change nodes, read their history and list them.

use rmcp::handler::server::wrapper::{Json, Parameters};
use rmcp::{tool, tool_router};
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use super::version_constants::{
    DELETE_NODE_DESCRIPTION, GET_HISTORY_DESCRIPTION, LIST_NODES_DESCRIPTION,
    RESTORE_NODE_DESCRIPTION, REVERT_NODE_DESCRIPTION, UPDATE_NODE_DESCRIPTION,
};
use super::version_model::{
    ChangeStateInput, GetHistoryInput, HistoryOutput, ListNodesInput, ListNodesOutput,
    RevertNodeInput, UpdateNodeInput,
};
use crate::common::errors::{Error, ValidationError};
use crate::graph::node_model::{ListRequest, Node, NodeSummary};
use crate::graph::versioning::version_model::{History, NodeEdit, Target};
use crate::mcp::tool_model::SavedNodeOutput;
use crate::mcp::tool_server::{ToolServer, parse_id, report};

// The tools spell out their return type: the output schema is read from it.

/// Logs the outcome of a change by id and turns it into the tool's answer.
fn changed(
    tool: &'static str,
    result: Result<Node, Error>,
) -> Result<Json<SavedNodeOutput>, String> {
    let node: Node = result.map_err(|error: Error| -> String { report(tool, &error) })?;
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
        let target: Target = target("update_node", &input.id, input.expected_revision)?;
        let edit: NodeEdit = NodeEdit::new(input.title, input.body)
            .map_err(|error: ValidationError| -> String { report("update_node", &error.into()) })?;
        let result: Result<Node, Error> = self
            .versions
            .update(target, edit, || -> bool { cancellation.is_cancelled() })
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
        let target: Target = target("delete_node", &input.id, input.expected_revision)?;
        let result: Result<Node, Error> = self
            .versions
            .delete(target, || -> bool { cancellation.is_cancelled() })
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
        let target: Target = target("restore_node", &input.id, input.expected_revision)?;
        let result: Result<Node, Error> = self
            .versions
            .restore(target, || -> bool { cancellation.is_cancelled() })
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
        let target: Target = target("revert_node", &input.id, input.expected_revision)?;
        let result: Result<Node, Error> = self
            .versions
            .revert(target, input.revision, || -> bool {
                cancellation.is_cancelled()
            })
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
        let id: Uuid = parse_id("get_history", &input.id)?;
        let history: History = self
            .versions
            .history(id, input.revision)
            .await
            .map_err(|error: Error| -> String { report("get_history", &error) })?;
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
        let request: ListRequest =
            ListRequest::new(input.node_type, input.deleted, input.limit, input.offset).map_err(
                |error: ValidationError| -> String { report("list_nodes", &error.into()) },
            )?;
        let nodes: Vec<NodeSummary> = self
            .nodes
            .list(request)
            .await
            .map_err(|error: Error| -> String { report("list_nodes", &error) })?;
        Ok(Json(ListNodesOutput {
            nodes: nodes.into_iter().map(Into::into).collect(),
        }))
    }
}
