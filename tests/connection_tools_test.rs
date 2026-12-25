//! The connection tools, driven through an MCP client.

// A failed expectation is how a test fails.
#![allow(clippy::unwrap_used)]

mod support;

use serde_json::{Value, json};
use sqlx::PgPool;
use support::mcp_client::{Client, call, connect, error_text, output};

/// Arguments that connect two newly saved notes.
async fn two_notes(client: &Client) -> Value {
    let mut ids: Vec<Value> = Vec::new();
    for title in ["A", "B"] {
        let note: Value = json!({ "title": title, "body": "" });
        ids.push(output(call(client, "create_node", note).await)["id"].clone());
    }
    json!({ "from": ids[0], "to": ids[1], "relation": "cites" })
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn connection_is_made_dropped_and_brought_back(pool: PgPool) {
    let client: Client = connect(pool).await;
    let ends: Value = two_notes(&client).await;
    let mut noted: Value = ends.clone();
    noted["note"] = json!(" why ");
    let mut expected: Value = ends.clone();
    expected["note"] = json!("why");

    let connected: Value = output(call(&client, "connect", noted).await);
    let disconnected: Value = output(call(&client, "disconnect", ends.clone()).await);
    let revived: Value = output(call(&client, "connect", ends.clone()).await);

    assert_eq!(connected, expected);
    assert_eq!(disconnected, ends);
    assert_eq!(revived, expected);
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn relation_names_are_listed_with_the_types(pool: PgPool) {
    let client: Client = connect(pool).await;
    let ends: Value = two_notes(&client).await;
    output(call(&client, "connect", ends).await);

    let listed: Value = output(call(&client, "list_types", json!({})).await);

    assert_eq!(listed["relations"], json!(["cites"]));
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn refused_connections_are_reported_as_tool_errors(pool: PgPool) {
    let client: Client = connect(pool).await;
    let ends: Value = two_notes(&client).await;

    for (tool, field, value, expected) in [
        ("connect", "to", ends["from"].clone(), "itself"),
        ("connect", "to", json!("not-an-id"), "no node"),
        ("connect", "relation", json!("Depends on"), "relation must"),
        ("connect", "note", json!("  "), "blank"),
        ("disconnect", "relation", json!("cites"), "not connected"),
    ] {
        let mut arguments: Value = ends.clone();
        arguments[field] = value;

        let message: String = error_text(&call(&client, tool, arguments).await);

        assert!(message.contains(expected), "{message}");
    }
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn unknown_arguments_are_refused(pool: PgPool) {
    let client: Client = connect(pool).await;
    let mut arguments: Value = two_notes(&client).await;
    arguments["extra"] = json!(1);

    for tool in ["connect", "disconnect"] {
        let message: String = error_text(&call(&client, tool, arguments.clone()).await);

        assert!(message.contains("unknown field `extra`"), "{message}");
    }
}
