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
async fn connect_returns_the_connection_with_its_trimmed_note(pool: PgPool) {
    let client: Client = connect(pool).await;
    let mut arguments: Value = two_notes(&client).await;
    arguments["note"] = json!(" why ");

    let connected: Value = output(call(&client, "connect", arguments.clone()).await);

    arguments["note"] = json!("why");
    assert_eq!(connected, arguments);
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn disconnect_returns_the_connection(pool: PgPool) {
    let client: Client = connect(pool).await;
    let ends: Value = two_notes(&client).await;
    output(call(&client, "connect", ends.clone()).await);

    let disconnected: Value = output(call(&client, "disconnect", ends.clone()).await);

    assert_eq!(disconnected, ends);
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn relation_names_are_listed_with_the_types(pool: PgPool) {
    let client: Client = connect(pool).await;
    let ends: Value = two_notes(&client).await;
    output(call(&client, "connect", ends).await);

    let listed: Value = output(call(&client, "list_types_and_relations", json!({})).await);

    assert_eq!(listed["relations"], json!(["cites"]));
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn refused_end_is_named(pool: PgPool) {
    let client: Client = connect(pool).await;
    let ends: Value = two_notes(&client).await;

    for end in ["from", "to"] {
        let mut arguments: Value = ends.clone();
        arguments[end] = json!("not-an-id");

        let message: String = error_text(&call(&client, "connect", arguments).await);

        assert!(message.contains(&format!("`{end}` id")), "{message}");
    }
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn broken_rules_are_reported_as_tool_errors(pool: PgPool) {
    let client: Client = connect(pool).await;
    let ends: Value = two_notes(&client).await;

    for (field, value, expected) in [
        ("to", ends["from"].clone(), "itself"),
        ("relation", json!("Depends on"), "relation must"),
        ("note", json!("  "), "blank"),
    ] {
        let mut arguments: Value = ends.clone();
        arguments[field] = value;

        let message: String = error_text(&call(&client, "connect", arguments).await);

        assert!(message.contains(expected), "{message}");
    }
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn refused_disconnection_is_reported_as_a_tool_error(pool: PgPool) {
    let client: Client = connect(pool).await;
    let ends: Value = two_notes(&client).await;

    let message: String = error_text(&call(&client, "disconnect", ends).await);

    assert!(message.contains("not connected"), "{message}");
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn unknown_arguments_are_refused(pool: PgPool) {
    let client: Client = connect(pool).await;
    let ends: Value = two_notes(&client).await;

    for tool in ["connect", "disconnect"] {
        for name in ["extra", "form", "nte", "ends"] {
            let mut arguments: Value = ends.clone();
            arguments[name] = json!("x");

            let message: String = error_text(&call(&client, tool, arguments).await);

            let expected: String = format!("unknown field `{name}`");
            assert!(message.contains(&expected), "{tool}: {message}");
        }
    }
}
