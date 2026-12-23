//! The tools, driven through an MCP client.

// A failed expectation is how a test fails.
#![allow(clippy::unwrap_used)]

mod support;

use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;

use noera::common::errors::EmbeddingError;
use noera::mcp::tool_server::ToolServer;
use noera::retrieval::embedding::embedder::Embedder;
use rmcp::model::{CallToolRequest, CallToolRequestParams, CallToolResult, ClientRequest};
use rmcp::service::{PeerRequestOptions, RoleClient, RunningService};
use rmcp::{ServiceExt, object};
use serde_json::Value;
use sqlx::PgPool;
use support::WordEmbedder;

type Client = RunningService<RoleClient, ()>;

/// Says when it was asked to embed a document, then waits until it is released.
struct HeldEmbedder {
    started: mpsc::Sender<()>,
    release: Mutex<mpsc::Receiver<()>>,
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

async fn connect(pool: PgPool) -> Client {
    connect_with(pool, Arc::new(WordEmbedder)).await
}

async fn connect_with(pool: PgPool, embedder: Arc<dyn Embedder>) -> Client {
    let (server_side, client_side) = tokio::io::duplex(64 * 1024);
    let server = ToolServer::new(pool, embedder);
    tokio::spawn(async move { server.serve(server_side).await.unwrap().waiting().await });
    ().serve(client_side).await.unwrap()
}

async fn call(client: &Client, tool: &'static str, arguments: Value) -> CallToolResult {
    let Value::Object(arguments) = arguments else {
        return CallToolResult::default();
    };
    let request = CallToolRequestParams::new(tool).with_arguments(arguments);
    client.call_tool(request).await.unwrap()
}

fn output(result: CallToolResult) -> Value {
    assert_ne!(result.is_error, Some(true), "{:?}", result.content);
    result.structured_content.unwrap()
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn saved_note_is_found_and_read(pool: PgPool) {
    let client = connect(pool).await;
    let note = object!({ "title": "Boiler", "body": "The boiler was serviced in March" });

    let created = output(call(&client, "create_node", note.into()).await);
    let found = output(call(&client, "search", object!({ "query": "boiler" }).into()).await);
    let read = output(
        call(
            &client,
            "get_node",
            object!({ "id": created["id"].clone() }).into(),
        )
        .await,
    );

    assert_eq!(
        (&created["type"], &created["revision"]),
        (&"note".into(), &1.into())
    );
    assert_eq!(found["results"][0]["node_id"], created["id"]);
    assert_eq!(read["body"], "The boiler was serviced in March");
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn broken_limits_are_reported_as_tool_errors(pool: PgPool) {
    let client = connect(pool).await;

    for (tool, arguments) in [
        ("create_node", object!({ "title": " ", "body": "" })),
        ("search", object!({ "query": "boiler", "limit": 21 })),
        ("get_node", object!({ "id": "not-a-uuid" })),
    ] {
        let result = call(&client, tool, arguments.into()).await;

        assert_eq!(result.is_error, Some(true), "{tool}");
    }
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn every_tool_publishes_a_description_and_schemas(pool: PgPool) {
    let client = connect(pool).await;

    let tools = client.list_all_tools().await.unwrap();

    let mut names: Vec<&str> = tools.iter().map(|tool| tool.name.as_ref()).collect();
    names.sort_unstable();
    assert_eq!(names, ["create_node", "get_node", "search"]);
    assert!(
        tools
            .iter()
            .all(|tool| tool.description.is_some() && tool.output_schema.is_some())
    );
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn cancelled_save_is_not_stored(pool: PgPool) {
    let (started, has_started) = mpsc::channel();
    let (release, released) = mpsc::channel();
    let embedder = HeldEmbedder {
        started,
        release: Mutex::new(released),
    };
    let client = connect_with(pool.clone(), Arc::new(embedder)).await;
    let arguments = object!({ "title": "Boiler", "body": "Serviced" });
    let request = ClientRequest::CallToolRequest(CallToolRequest::new(
        CallToolRequestParams::new("create_node").with_arguments(arguments),
    ));
    let handle = client
        .send_cancellable_request(request, PeerRequestOptions::no_options())
        .await
        .unwrap();
    tokio::task::spawn_blocking(move || has_started.recv().unwrap())
        .await
        .unwrap();

    handle.cancel(None).await.unwrap();
    // Messages are handled in order, so the answer shows the cancellation arrived.
    client.list_all_tools().await.unwrap();
    release.send(()).unwrap();
    // The cancelled request gets no answer, so wait for the handler to finish.
    tokio::time::sleep(Duration::from_millis(500)).await;

    let saved: i64 = sqlx::query_scalar("SELECT count(*) FROM nodes")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(saved, 0);
}
