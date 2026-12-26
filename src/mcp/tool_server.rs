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
    CreateNodeInput, GetNodeInput, NodeOutput, SavedNodeOutput, SearchInput, SearchOutput,
};
use crate::common::errors::{EmbeddingError, Error, ValidationError};
use crate::graph::edges::edge_service::EdgeService;
use crate::graph::node_model::{NewNode, Node};
use crate::graph::node_service::NodeService;
use crate::graph::node_types::type_service::TypeService;
use crate::graph::versioning::version_service::VersionService;
use crate::retrieval::embedding::embedder::Embedder;
use crate::retrieval::search::search_model::{SearchHit, SearchRequest};
use crate::retrieval::search::search_service::SearchService;

/// The MCP server of the knowledge graph.
#[derive(Clone)]
pub struct ToolServer {
    pub(super) nodes: NodeService,
    pub(super) versions: VersionService,
    pub(super) types: TypeService,
    pub(super) edges: EdgeService,
    search: SearchService,
}

#[tool_router]
impl ToolServer {
    /// Creates the server over a database and an embedding model.
    #[must_use]
    pub fn new(pool: PgPool, embedder: Arc<dyn Embedder>) -> Self {
        Self {
            nodes: NodeService::new(pool.clone(), Arc::clone(&embedder)),
            versions: VersionService::new(pool.clone(), Arc::clone(&embedder)),
            types: TypeService::new(pool.clone()),
            edges: EdgeService::new(pool.clone()),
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
    ) -> Result<Json<SavedNodeOutput>, String> {
        let node: NewNode = NewNode::new(input.node_type, input.title, input.body)
            .map_err(|error: ValidationError| -> String { report("create_node", &error.into()) })?;
        let saved: Node = self
            .nodes
            .create(node, || -> bool { cancellation.is_cancelled() })
            .await
            .map_err(|error: Error| -> String { report("create_node", &error) })?;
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
        let id: Uuid = parse_id("get_node", &input.id)?;
        let node: Node = self
            .nodes
            .get(id)
            .await
            .map_err(|error: Error| -> String { report("get_node", &error) })?;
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
        let request: SearchRequest = SearchRequest::new(input.query, input.limit)
            .map_err(|error: ValidationError| -> String { report("search", &error.into()) })?;
        let hits: Vec<SearchHit> = self
            .search
            .search(request)
            .await
            .map_err(|error: Error| -> String { report("search", &error) })?;
        tracing::info!(results = hits.len(), "search finished");
        Ok(Json(SearchOutput {
            results: hits.into_iter().map(Into::into).collect(),
        }))
    }
}

/// The id of a node. Text that is not a UUID cannot belong to any node.
pub(super) fn parse_id(tool: &'static str, id: &str) -> Result<Uuid, String> {
    parse_uuid(tool, id, &Error::NodeNotFound)
}

/// Reads a UUID, answering text that is not one with `error`.
pub(super) fn parse_uuid(tool: &'static str, id: &str, error: &Error) -> Result<Uuid, String> {
    Uuid::parse_str(id).map_err(|_: uuid::Error| -> String { report(tool, error) })
}

/// Logs failures of the server itself and returns the message for the client.
pub(super) fn report(tool: &'static str, error: &Error) -> String {
    let message: String = error.to_string();
    // The other variants are mistakes of the caller.
    if matches!(
        error,
        Error::Database(_) | Error::Embedding(EmbeddingError::Model(_))
    ) {
        tracing::error!(tool, %message, "tool failed");
    }
    message
}

#[tool_handler(
    router = (Self::tool_router()
        + Self::version_router()
        + Self::type_router()
        + Self::edge_router())
)]
impl ServerHandler for ToolServer {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new(SERVER_NAME, env!("CARGO_PKG_VERSION")))
            .with_instructions(SERVER_INSTRUCTIONS)
    }
}
