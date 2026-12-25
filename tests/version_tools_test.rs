//! The tools that change and list nodes, driven through an MCP client.

// A failed expectation is how a test fails.
#![allow(clippy::unwrap_used)]

mod support;

use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender};
use std::time::Duration;

use noera::graph::node_constants::MAX_LIST_LIMIT;
use noera::graph::versioning::version_constants::MAX_HISTORY_VERSIONS;
use rmcp::model::{
    CallToolRequest, CallToolRequestParams, CallToolResult, ClientRequest, JsonObject,
};
use rmcp::object;
use rmcp::service::{PeerRequestOptions, RequestHandle, RoleClient};
use serde_json::{Value, json};
use sqlx::PgPool;
use support::mcp_client::{Client, HeldEmbedder, call, connect, connect_with, output};
use tokio::task::JoinHandle;

async fn create(client: &Client, title: &str, body: &str) -> Value {
    let note: Value = json!({ "title": title, "body": body });
    output(call(client, "create_node", note).await)["id"].clone()
}

async fn found_ids(client: &Client, query: &str) -> Vec<Value> {
    let found: Value = output(call(client, "search", json!({ "query": query })).await);
    let results: &Vec<Value> = found["results"].as_array().unwrap();
    results
        .iter()
        .map(|hit: &Value| -> Value { hit["node_id"].clone() })
        .collect()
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
    let client: Client = connect(pool).await;
    let id: Value = create(&client, "Boiler", "Serviced in March").await;
    let edit: Value = json!({ "id": id, "expected_revision": 1, "body": "Replaced by a heatpump" });

    let updated: Value = output(call(&client, "update_node", edit).await);

    assert_eq!(updated["revision"], 2);
    let node: Value = read(&client, &id).await;
    assert_eq!(
        (&node["title"], &node["body"]),
        (&"Boiler".into(), &"Replaced by a heatpump".into())
    );
    let found: Value = output(call(&client, "search", json!({ "query": "heatpump" })).await);
    assert_eq!(found["results"][0]["passage"], "Replaced by a heatpump");
    assert_eq!(found["results"].as_array().unwrap().len(), 1);
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn stale_revision_is_refused_and_changes_nothing(pool: PgPool) {
    let client: Client = connect(pool.clone()).await;
    let id: Value = create(&client, "Boiler", "private-content").await;
    let before: Value = read(&client, &id).await;

    for (tool, arguments) in [
        (
            "update_node",
            json!({ "id": id, "expected_revision": 2, "title": "New" }),
        ),
        ("delete_node", json!({ "id": id, "expected_revision": 0 })),
        ("restore_node", json!({ "id": id, "expected_revision": 2 })),
        (
            "revert_node",
            json!({ "id": id, "expected_revision": 2, "revision": 1 }),
        ),
    ] {
        let message: String = error_text(&call(&client, tool, arguments).await);

        assert!(message.contains("revision 1"), "{tool}: {message}");
        assert!(!message.contains("private-content"), "{message}");
    }
    assert_eq!(read(&client, &id).await, before);
    let versions: i64 = sqlx::query_scalar("SELECT count(*) FROM node_versions")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(versions, 0);
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn deleted_note_leaves_search_until_restored(pool: PgPool) {
    let client: Client = connect(pool).await;
    let id: Value = create(&client, "Boiler", "Serviced").await;

    let deleted: Value = output(
        call(
            &client,
            "delete_node",
            json!({ "id": id, "expected_revision": 1 }),
        )
        .await,
    );

    assert_eq!(deleted["revision"], 2);
    assert!(found_ids(&client, "boiler").await.is_empty());
    assert_ne!(read(&client, &id).await["deleted_at"], Value::Null);
    let repeated: Value = json!({ "id": id, "expected_revision": 2 });
    let message: String = error_text(&call(&client, "delete_node", repeated).await);
    assert!(message.contains("already deleted"), "{message}");
    assert!(!message.contains("restore_node"), "{message}");
    for (tool, arguments) in [
        (
            "update_node",
            json!({ "id": id, "expected_revision": 2, "title": "New" }),
        ),
        (
            "revert_node",
            json!({ "id": id, "expected_revision": 2, "revision": 1 }),
        ),
    ] {
        let message: String = error_text(&call(&client, tool, arguments).await);
        assert!(message.contains("restore_node"), "{tool}: {message}");
    }
    let restore: Value = json!({ "id": id, "expected_revision": 2 });
    assert_eq!(
        output(call(&client, "restore_node", restore).await)["revision"],
        3
    );
    assert_eq!(
        found_ids(&client, "boiler").await,
        std::slice::from_ref(&id)
    );
    let again: Value = json!({ "id": id, "expected_revision": 3 });
    let message: String = error_text(&call(&client, "restore_node", again).await);
    assert!(message.contains("not deleted"), "{message}");
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn revert_brings_back_earlier_text_for_search(pool: PgPool) {
    let client: Client = connect(pool).await;
    let id: Value = create(&client, "Cake", "Lemon").await;
    let edit: Value = json!({ "id": id, "expected_revision": 1, "title": "Pie", "body": "Apple" });
    output(call(&client, "update_node", edit).await);

    let revert: Value = json!({ "id": id, "expected_revision": 2, "revision": 1 });
    let reverted: Value = output(call(&client, "revert_node", revert).await);

    assert_eq!(
        (&reverted["title"], &reverted["revision"]),
        (&"Cake".into(), &3.into())
    );
    let found: Value = output(call(&client, "search", json!({ "query": "lemon" })).await);
    assert_eq!(found["results"][0]["passage"], "Lemon");
    for revision in [3, 9] {
        let revert: Value = json!({ "id": id, "expected_revision": 3, "revision": revision });
        let message: String = error_text(&call(&client, "revert_node", revert).await);
        assert!(message.contains("get_history"), "{message}");
    }
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn history_lists_newest_first_and_reads_one_version(pool: PgPool) {
    let client: Client = connect(pool).await;
    let id: Value = create(&client, "Cake", "Lemon").await;
    let edit: Value = json!({ "id": id, "expected_revision": 1, "title": "Pie" });
    output(call(&client, "update_node", edit).await);
    output(
        call(
            &client,
            "delete_node",
            json!({ "id": id, "expected_revision": 2 }),
        )
        .await,
    );

    let history: Value = output(call(&client, "get_history", json!({ "id": id })).await);
    let first: Value =
        output(call(&client, "get_history", json!({ "id": id, "revision": 1 })).await);

    assert_eq!(history["current_revision"], 3);
    assert_eq!(history["version"], Value::Null);
    let rows: Vec<Value> = history["versions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row: &Value| -> Value { json!([row["revision"], row["title"], row["deleted"]]) })
        .collect();
    assert_eq!(
        rows,
        [
            json!([3, "Pie", true]),
            json!([2, "Pie", false]),
            json!([1, "Cake", false])
        ]
    );
    assert_eq!(
        (&first["version"]["title"], &first["version"]["body"]),
        (&"Cake".into(), &"Lemon".into())
    );
    let missing: CallToolResult =
        call(&client, "get_history", json!({ "id": id, "revision": 4 })).await;
    assert!(error_text(&missing).contains("revision"));
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn history_is_cut_at_the_version_limit(pool: PgPool) {
    let client: Client = connect(pool).await;
    let id: Value = create(&client, "Cake", "Lemon").await;
    for revision in 1..=MAX_HISTORY_VERSIONS {
        let edit: Value = json!({ "id": id, "expected_revision": revision, "title": "Cake" });
        output(call(&client, "update_node", edit).await);
    }

    let history: Value = output(call(&client, "get_history", json!({ "id": id })).await);

    let versions: &Vec<Value> = history["versions"].as_array().unwrap();
    assert_eq!(versions.len(), MAX_HISTORY_VERSIONS as usize);
    let oldest: &Value = &versions[versions.len() - 1];
    assert_eq!(
        (&versions[0]["revision"], &oldest["revision"]),
        (&(MAX_HISTORY_VERSIONS + 1).into(), &2.into())
    );
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn list_filters_by_state_and_type_and_pages(pool: PgPool) {
    let client: Client = connect(pool).await;
    let first: Value = create(&client, "First", "").await;
    let second: Value = create(&client, "Second", "").await;
    let third: Value = create(&client, "Third", "").await;
    output(
        call(
            &client,
            "delete_node",
            json!({ "id": second, "expected_revision": 1 }),
        )
        .await,
    );
    let edit: Value = json!({ "id": first, "expected_revision": 1, "body": "changed" });
    output(call(&client, "update_node", edit).await);

    for (arguments, expected) in [
        (json!({}), vec![&first, &third]),
        (json!({ "type": "note", "limit": 1 }), vec![&first]),
        (json!({ "limit": 1, "offset": 1 }), vec![&third]),
        (json!({ "offset": 2 }), vec![]),
        (json!({ "deleted": true }), vec![&second]),
    ] {
        let listed: Value = output(call(&client, "list_nodes", arguments.clone()).await);
        let ids: Vec<&Value> = listed["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|node: &Value| -> &Value { &node["id"] })
            .collect();
        assert_eq!(ids, expected, "{arguments}");
    }
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn list_counts_all_matches_and_points_to_the_next_page(pool: PgPool) {
    sqlx::raw_sql(
        "INSERT INTO node_types (name, description) VALUES ('task', 'Something to do'); \
         INSERT INTO nodes (node_type, title, body, deleted_at) VALUES \
         ('note', 'a', '', NULL), ('note', 'b', '', NULL), ('note', 'c', '', NULL), \
         ('note', 'd', '', NULL), ('task', 'e', '', NULL), ('note', 'f', '', now())",
    )
    .execute(&pool)
    .await
    .unwrap();
    let client: Client = connect(pool).await;

    for (arguments, length, total, next_offset) in [
        (json!({ "limit": 2, "offset": 2 }), 2, 5, json!(4)),
        (json!({ "limit": 5 }), 5, 5, Value::Null),
        (json!({ "limit": 2, "offset": 9 }), 0, 5, Value::Null),
        (json!({ "type": "note", "limit": 3 }), 3, 4, json!(3)),
        (json!({ "type": "task" }), 1, 1, Value::Null),
        (json!({ "deleted": true }), 1, 1, Value::Null),
        (
            json!({ "type": "task", "deleted": true }),
            0,
            0,
            Value::Null,
        ),
    ] {
        let listed: Value = output(call(&client, "list_nodes", arguments.clone()).await);
        let nodes: &Vec<Value> = listed["nodes"].as_array().unwrap();

        assert_eq!(
            (nodes.len(), &listed["total"], &listed["next_offset"]),
            (length, &json!(total), &next_offset),
            "{arguments}"
        );
    }
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn broken_inputs_are_reported_as_tool_errors(pool: PgPool) {
    let client: Client = connect(pool).await;
    let id: Value = create(&client, "Cake", "").await;
    let unknown: &str = "00000000-0000-0000-0000-000000000000";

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
        (
            "delete_node",
            json!({ "id": "not-a-uuid", "expected_revision": 1 }),
        ),
        ("get_history", json!({ "id": unknown })),
        ("list_nodes", json!({ "limit": 0 })),
        ("list_nodes", json!({ "limit": MAX_LIST_LIMIT + 1 })),
        ("list_nodes", json!({ "type": "recipe" })),
    ] {
        let result: CallToolResult = call(&client, tool, arguments.clone()).await;

        assert_eq!(result.is_error, Some(true), "{tool} {arguments}");
    }
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn change_that_lands_while_another_embeds_wins(pool: PgPool) {
    let client: Client = connect(pool.clone()).await;
    let id: Value = create(&client, "Cake", "Lemon").await;
    let (embedder, has_started, release): (Arc<HeldEmbedder>, Receiver<()>, Sender<()>) =
        HeldEmbedder::new();
    let slow: Client = connect_with(pool, embedder).await;
    let arguments: JsonObject =
        object!({ "id": id.clone(), "expected_revision": 1, "body": "Slow" });
    let pending: JoinHandle<CallToolResult> =
        tokio::spawn(async move { call(&slow, "update_node", arguments.into()).await });
    tokio::task::spawn_blocking(move || -> () { has_started.recv().unwrap() })
        .await
        .unwrap();

    let quick: Value = json!({ "id": id, "expected_revision": 1, "body": "Quick" });
    output(call(&client, "update_node", quick).await);
    release.send(()).unwrap();

    let message: String = error_text(&pending.await.unwrap());
    assert!(message.contains("revision 2"), "{message}");
    let node: Value = read(&client, &id).await;
    assert_eq!(
        (&node["body"], &node["revision"]),
        (&"Quick".into(), &2.into())
    );
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn delete_that_lands_while_an_update_embeds_wins(pool: PgPool) {
    let client: Client = connect(pool.clone()).await;
    let id: Value = create(&client, "Cake", "Lemon").await;
    let (embedder, has_started, release): (Arc<HeldEmbedder>, Receiver<()>, Sender<()>) =
        HeldEmbedder::new();
    let slow: Client = connect_with(pool, embedder).await;
    let arguments: JsonObject =
        object!({ "id": id.clone(), "expected_revision": 1, "body": "Slow" });
    let pending: JoinHandle<CallToolResult> =
        tokio::spawn(async move { call(&slow, "update_node", arguments.into()).await });
    tokio::task::spawn_blocking(move || -> () { has_started.recv().unwrap() })
        .await
        .unwrap();

    let delete: Value = json!({ "id": id, "expected_revision": 1 });
    output(call(&client, "delete_node", delete).await);
    release.send(()).unwrap();

    let message: String = error_text(&pending.await.unwrap());
    assert!(message.contains("revision 2"), "{message}");
    let node: Value = read(&client, &id).await;
    assert_eq!(
        (&node["body"], &node["revision"]),
        (&"Lemon".into(), &2.into())
    );
    assert_ne!(node["deleted_at"], Value::Null);
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn cancelled_update_is_not_stored(pool: PgPool) {
    let client: Client = connect(pool.clone()).await;
    let id: Value = create(&client, "Cake", "Lemon").await;
    let before: Value = read(&client, &id).await;
    let (embedder, has_started, release): (Arc<HeldEmbedder>, Receiver<()>, Sender<()>) =
        HeldEmbedder::new();
    let slow: Client = connect_with(pool, embedder).await;
    let arguments: JsonObject =
        object!({ "id": id.clone(), "expected_revision": 1, "body": "Apple" });
    let request: ClientRequest = ClientRequest::CallToolRequest(CallToolRequest::new(
        CallToolRequestParams::new("update_node").with_arguments(arguments),
    ));
    let handle: RequestHandle<RoleClient> = slow
        .send_cancellable_request(request, PeerRequestOptions::no_options())
        .await
        .unwrap();
    tokio::task::spawn_blocking(move || -> () { has_started.recv().unwrap() })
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
