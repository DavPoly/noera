//! `update_node`, driven through an MCP client.

// A failed expectation is how a test fails.
#![allow(clippy::unwrap_used)]

mod support;

use std::time::Duration;

use rmcp::model::{CallToolRequest, CallToolRequestParams, CallToolResult, ClientRequest};
use rmcp::object;
use rmcp::service::PeerRequestOptions;
use serde_json::{Value, json};
use sqlx::PgPool;
use support::mcp_client::{Client, HeldEmbedder, call, connect, connect_with, output};

async fn create(client: &Client, title: &str, body: &str) -> Value {
    let note = json!({ "title": title, "body": body });
    output(call(client, "create_node", note).await)["id"].clone()
}

async fn read(client: &Client, id: &Value) -> Value {
    output(call(client, "get_node", json!({ "id": id })).await)
}

fn error_text(result: &CallToolResult) -> String {
    assert_eq!(result.is_error, Some(true));
    result.content[0].as_text().unwrap().text.clone()
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn update_replaces_what_is_given_and_what_search_finds(pool: PgPool) {
    let client = connect(pool).await;
    let id = create(&client, "Boiler", "Serviced in March").await;
    let edit = json!({ "id": id, "expected_revision": 1, "body": "Replaced by a heatpump" });

    let updated = output(call(&client, "update_node", edit).await);

    assert_eq!(updated["revision"], 2);
    let node = read(&client, &id).await;
    assert_eq!(
        (&node["title"], &node["body"]),
        (&"Boiler".into(), &"Replaced by a heatpump".into())
    );
    let found = output(call(&client, "search", json!({ "query": "heatpump" })).await);
    assert_eq!(found["results"][0]["passage"], "Replaced by a heatpump");
    assert_eq!(found["results"].as_array().unwrap().len(), 1);
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn stale_revision_is_refused_and_changes_nothing(pool: PgPool) {
    let client = connect(pool.clone()).await;
    let id = create(&client, "Boiler", "private-content").await;
    let before = read(&client, &id).await;
    let edit = json!({ "id": id, "expected_revision": 2, "title": "New" });

    let message = error_text(&call(&client, "update_node", edit).await);

    assert!(message.contains("revision 1"), "{message}");
    assert!(!message.contains("private-content"), "{message}");
    assert_eq!(read(&client, &id).await, before);
    let versions: i64 = sqlx::query_scalar("SELECT count(*) FROM node_versions")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(versions, 0);
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn broken_inputs_are_reported_as_tool_errors(pool: PgPool) {
    let client = connect(pool).await;
    let id = create(&client, "Cake", "").await;
    let unknown = "00000000-0000-0000-0000-000000000000";

    for (tool, arguments) in [
        ("update_node", json!({ "id": id, "expected_revision": 1 })),
        (
            "update_node",
            json!({ "id": id, "expected_revision": 1, "title": " " }),
        ),
        (
            "update_node",
            json!({ "id": unknown, "expected_revision": 1, "title": "a" }),
        ),
    ] {
        let result = call(&client, tool, arguments.clone()).await;

        assert_eq!(result.is_error, Some(true), "{tool} {arguments}");
    }
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn change_that_lands_while_another_embeds_wins(pool: PgPool) {
    let client = connect(pool.clone()).await;
    let id = create(&client, "Cake", "Lemon").await;
    let (embedder, has_started, release) = HeldEmbedder::new();
    let slow = connect_with(pool, embedder).await;
    let arguments = object!({ "id": id.clone(), "expected_revision": 1, "body": "Slow" });
    let pending = tokio::spawn(async move { call(&slow, "update_node", arguments.into()).await });
    tokio::task::spawn_blocking(move || has_started.recv().unwrap())
        .await
        .unwrap();

    let quick = json!({ "id": id, "expected_revision": 1, "body": "Quick" });
    output(call(&client, "update_node", quick).await);
    release.send(()).unwrap();

    let message = error_text(&pending.await.unwrap());
    assert!(message.contains("revision 2"), "{message}");
    let node = read(&client, &id).await;
    assert_eq!(
        (&node["body"], &node["revision"]),
        (&"Quick".into(), &2.into())
    );
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn cancelled_update_is_not_stored(pool: PgPool) {
    let client = connect(pool.clone()).await;
    let id = create(&client, "Cake", "Lemon").await;
    let before = read(&client, &id).await;
    let (embedder, has_started, release) = HeldEmbedder::new();
    let slow = connect_with(pool, embedder).await;
    let arguments = object!({ "id": id.clone(), "expected_revision": 1, "body": "Apple" });
    let request = ClientRequest::CallToolRequest(CallToolRequest::new(
        CallToolRequestParams::new("update_node").with_arguments(arguments),
    ));
    let handle = slow
        .send_cancellable_request(request, PeerRequestOptions::no_options())
        .await
        .unwrap();
    tokio::task::spawn_blocking(move || has_started.recv().unwrap())
        .await
        .unwrap();

    handle.cancel(None).await.unwrap();
    // Messages are handled in order, so the answer shows the cancellation arrived.
    slow.list_all_tools().await.unwrap();
    release.send(()).unwrap();
    // The cancelled request gets no answer, so wait for the handler to finish.
    tokio::time::sleep(Duration::from_millis(500)).await;

    assert_eq!(read(&client, &id).await, before);
}
