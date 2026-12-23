//! The tools and the handshake of the MCP server.

use std::sync::Arc;

use rmcp::handler::server::wrapper::{Json, Parameters};
use rmcp::model::{Implementation, ServerCapabilities, ServerConfig};
use rmcp::{ServerHandler, tool, tool_handler, tool_router};
use sqlx::PgPool;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use super::mcp_constants::{
    CREATE_NODE_DESCRIPTION, GET_NODE_DESCRIPTION, SEARCH_DESCRIPTION, SERVER_INSTRUCTIONS,
    SERVER_NAME,
};
use super::tool_model::{
    CreateNodeInput, CreatedNodeOutput, GetNodeInput, NodeOutput, SearchInput, SearchOutput,
};
use crate::common::errors::{EmbeddingError, Error};
use crate::graph::node_model::NewNode;
use crate::graph::node_service::NodeService;
use crate::retrieval::embedding::embedder::Embedder;
use crate::retrieval::search::search_model::SearchRequest;
use crate::retrieval::search::search_service::SearchService;

/// The MCP server of the knowledge graph.
#[derive(Clone)]
pub struct ToolServer {
    nodes: NodeService,
    search: SearchService,
}

#[tool_router]
impl ToolServer {
    /// Creates the server over a database and an embedding model.
    #[must_use]
    pub fn new(pool: PgPool, embedder: Arc<dyn Embedder>) -> Self {
        Self {
            nodes: NodeService::new(pool.clone(), Arc::clone(&embedder)),
            search: SearchService::new(pool, embedder),
        }
    }

    #[tool(
        description = CREATE_NODE_DESCRIPTION,
        annotations(read_only_hint = false, destructive_hint = false, open_world_hint = false)
    )]
    async fn create_node(
        &self,
        Parameters(input): Parameters<CreateNodeInput>,
        cancellation: CancellationToken,
    ) -> Result<Json<CreatedNodeOutput>, String> {
        let node = NewNode::new(input.node_type, input.title, input.body)
            .map_err(|error| report("create_node", &error.into()))?;
        let saved = self
            .nodes
            .create(node, || cancellation.is_cancelled())
            .await
            .map_err(|error| report("create_node", &error))?;
        tracing::info!(node_id = %saved.id, "node saved");
        Ok(Json(saved.into()))
    }

    #[tool(
        description = GET_NODE_DESCRIPTION,
        annotations(read_only_hint = true, open_world_hint = false)
    )]
    async fn get_node(
        &self,
        Parameters(input): Parameters<GetNodeInput>,
    ) -> Result<Json<NodeOutput>, String> {
        // An id that is not a UUID cannot belong to any node.
        let id =
            Uuid::parse_str(&input.id).map_err(|_| report("get_node", &Error::NodeNotFound))?;
        let node = self
            .nodes
            .get(id)
            .await
            .map_err(|error| report("get_node", &error))?;
        Ok(Json(node.into()))
    }

    #[tool(
        description = SEARCH_DESCRIPTION,
        annotations(read_only_hint = true, open_world_hint = false)
    )]
    async fn search(
        &self,
        Parameters(input): Parameters<SearchInput>,
    ) -> Result<Json<SearchOutput>, String> {
        let request = SearchRequest::new(input.query, input.limit)
            .map_err(|error| report("search", &error.into()))?;
        let hits = self
            .search
            .search(request)
            .await
            .map_err(|error| report("search", &error))?;
        tracing::info!(results = hits.len(), "search finished");
        Ok(Json(SearchOutput {
            results: hits.into_iter().map(Into::into).collect(),
        }))
    }
}

/// Logs failures of the server itself and returns the message for the client.
fn report(tool: &'static str, error: &Error) -> String {
    let message = error.to_string();
    // The other variants are mistakes of the caller.
    if matches!(
        error,
        Error::Database(_) | Error::Embedding(EmbeddingError::Model(_))
    ) {
        tracing::error!(tool, %message, "tool failed");
    }
    message
}

#[tool_handler]
impl ServerHandler for ToolServer {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new(SERVER_NAME, env!("CARGO_PKG_VERSION")))
            .with_instructions(SERVER_INSTRUCTIONS)
    }
}
