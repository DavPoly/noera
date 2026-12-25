//! The node type tools, driven through an MCP client.

// A failed expectation is how a test fails.
#![allow(clippy::unwrap_used)]

mod support;

use rmcp::model::Tool;
use serde_json::{Value, json};
use sqlx::PgPool;
use support::mcp_client::{Client, call, connect, error_text, output};

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn note_is_saved_and_listed_under_a_new_type(pool: PgPool) {
    let client: Client = connect(pool).await;
    let note: Value = json!({ "type": "recipe", "title": "Cake", "body": "Lemon" });
    let message: String = error_text(&call(&client, "create_node", note.clone()).await);
    assert!(message.contains("list_types"), "{message}");

    let recipe: Value = json!({ "name": "recipe", "description": " Dishes " });
    let defined: Value = output(call(&client, "define_type", recipe).await);
    let created: Value = output(call(&client, "create_node", note).await);

    assert_eq!(
        defined,
        json!({ "name": "recipe", "description": "Dishes" })
    );
    let listed: Value = output(call(&client, "list_nodes", json!({ "type": "recipe" })).await);
    assert_eq!(listed["nodes"][0]["id"], created["id"]);
    assert_eq!(listed["total"], 1);
    let types: Value = output(call(&client, "list_types", json!({})).await);
    assert_eq!(types["types"][1], defined);
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn refused_definitions_are_reported_as_tool_errors(pool: PgPool) {
    let client: Client = connect(pool).await;

    for (name, description, expected) in [
        ("note", "Other", "already exists"),
        ("To-do", "Tasks", "underscore"),
        ("todo", "  ", "blank"),
    ] {
        let arguments: Value = json!({ "name": name, "description": description });

        let message: String = error_text(&call(&client, "define_type", arguments).await);

        assert!(message.contains(expected), "{message}");
    }
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn published_schema_states_the_type_name_rules(pool: PgPool) {
    let client: Client = connect(pool).await;

    let tools: Vec<Tool> = client.list_all_tools().await.unwrap();

    let name: Option<&Value> = tools
        .iter()
        .find(|tool: &&Tool| -> bool { tool.name == "define_type" })
        .and_then(|tool: &Tool| -> Option<&Value> { tool.input_schema.get("properties") })
        .map(|properties: &Value| -> &Value { &properties["name"] });
    assert_eq!(
        name,
        Some(&json!({
            "description": "Name of the type: only `a-z`, `0-9` and `_`, starting with a letter.",
            "type": "string",
            "minLength": 1,
            "maxLength": 50
        }))
    );
}
