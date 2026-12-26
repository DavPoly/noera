//! The node type tools, driven through an MCP client.

// A failed expectation is how a test fails.
#![allow(clippy::unwrap_used)]

mod support;

use rmcp::model::Tool;
use serde_json::{Value, json};
use sqlx::PgPool;
use support::mcp_client::{Client, call, connect, error_text, output};

/// The entry under `key` in the input schema of the tool called `name`.
fn schema_entry<'tools>(tools: &'tools [Tool], name: &str, key: &str) -> Option<&'tools Value> {
    tools
        .iter()
        .find(|tool: &&Tool| -> bool { tool.name == name })
        .and_then(|tool: &Tool| -> Option<&Value> { tool.input_schema.get(key) })
}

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
    let recipe_type: Option<&Value> =
        types["types"]
            .as_array()
            .and_then(|listed_types: &Vec<Value>| -> Option<&Value> {
                listed_types
                    .iter()
                    .find(|listed_type: &&Value| -> bool { listed_type["name"] == "recipe" })
            });
    assert_eq!(recipe_type, Some(&defined));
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
async fn published_schema_holds_the_type_name_pattern(pool: PgPool) {
    let client: Client = connect(pool).await;

    let tools: Vec<Tool> = client.list_all_tools().await.unwrap();

    let pattern: Option<&Value> = schema_entry(&tools, "define_type", "properties")
        .map(|properties: &Value| -> &Value { &properties["name"]["pattern"] });
    assert_eq!(pattern, Some(&json!("^[a-z][a-z0-9_]{0,49}$")));
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn unknown_arguments_are_refused(pool: PgPool) {
    let client: Client = connect(pool).await;

    for (tool, arguments) in [
        (
            "define_type",
            json!({ "name": "todo", "description": "Tasks", "extra": 1 }),
        ),
        ("list_types", json!({ "extra": 1 })),
    ] {
        let message: String = error_text(&call(&client, tool, arguments).await);

        assert!(message.contains("unknown field `extra`"), "{message}");
    }
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn published_input_schemas_refuse_additional_properties(pool: PgPool) {
    let client: Client = connect(pool).await;

    let tools: Vec<Tool> = client.list_all_tools().await.unwrap();

    for name in ["define_type", "list_types"] {
        let additional: Option<&Value> = schema_entry(&tools, name, "additionalProperties");
        assert_eq!(additional, Some(&json!(false)), "{name}");
    }
}
