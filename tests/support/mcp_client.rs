//! An MCP client connected to the server in memory, and an embedder that can be held.

use std::sync::{Arc, Mutex, mpsc};

use noera::common::errors::EmbeddingError;
use noera::mcp::tool_server::ToolServer;
use noera::retrieval::embedding::embedder::Embedder;
use rmcp::ServiceExt;
use rmcp::model::{CallToolRequestParams, CallToolResult};
use rmcp::service::{RoleClient, RunningService};
use serde_json::Value;
use sqlx::PgPool;
use tokio::io::DuplexStream;

use super::WordEmbedder;

pub type Client = RunningService<RoleClient, ()>;

/// Says when it was asked to embed a document, then waits until it is released.
pub struct HeldEmbedder {
    started: mpsc::Sender<()>,
    release: Mutex<mpsc::Receiver<()>>,
}

impl HeldEmbedder {
    /// The embedder, the signal that it is embedding and the handle that releases it.
    pub fn new() -> (Arc<Self>, mpsc::Receiver<()>, mpsc::Sender<()>) {
        let (started, has_started): (mpsc::Sender<()>, mpsc::Receiver<()>) = mpsc::channel();
        let (release, released): (mpsc::Sender<()>, mpsc::Receiver<()>) = mpsc::channel();
        let embedder: Arc<Self> = Arc::new(Self {
            started,
            release: Mutex::new(released),
        });
        (embedder, has_started, release)
    }
}

impl Embedder for HeldEmbedder {
    fn model_name(&self) -> &'static str {
        "held-test-model"
    }

    fn embed_document(&self, title: &str, body: &str) -> Result<Vec<f32>, EmbeddingError> {
        self.started.send(()).unwrap();
        self.release.lock().unwrap().recv().unwrap();
        WordEmbedder.embed_document(title, body)
    }

    fn embed_query(&self, query: &str) -> Result<Vec<f32>, EmbeddingError> {
        WordEmbedder.embed_query(query)
    }
}

pub async fn connect(pool: PgPool) -> Client {
    connect_with(pool, Arc::new(WordEmbedder)).await
}

pub async fn connect_with(pool: PgPool, embedder: Arc<dyn Embedder>) -> Client {
    let (server_side, client_side): (DuplexStream, DuplexStream) = tokio::io::duplex(64 * 1024);
    let server: ToolServer = ToolServer::new(pool, embedder);
    tokio::spawn(async move { server.serve(server_side).await.unwrap().waiting().await });
    ().serve(client_side).await.unwrap()
}

pub async fn call(client: &Client, tool: &'static str, arguments: Value) -> CallToolResult {
    let Value::Object(arguments): Value = arguments else {
        return CallToolResult::default();
    };
    let request: CallToolRequestParams = CallToolRequestParams::new(tool).with_arguments(arguments);
    client.call_tool(request).await.unwrap()
}

pub fn output(result: CallToolResult) -> Value {
    assert_ne!(result.is_error, Some(true), "{:?}", result.content);
    result.structured_content.unwrap()
}

/// The message of a call that was refused.
pub fn error_text(result: &CallToolResult) -> String {
    assert_eq!(result.is_error, Some(true));
    result.content[0].as_text().unwrap().text.clone()
}
