//! The tools, driven through an MCP client.

// A failed expectation is how a test fails.
#![allow(clippy::unwrap_used)]

mod support;

use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender};
use std::time::Duration;

use rmcp::model::{
    CallToolRequest, CallToolRequestParams, CallToolResult, ClientRequest, JsonObject, Tool,
    ToolAnnotations,
};
use rmcp::object;
use rmcp::service::{PeerRequestOptions, RequestHandle, RoleClient};
use serde_json::Value;
use sqlx::PgPool;
use support::mcp_client::{Client, HeldEmbedder, call, connect, connect_with, output};

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn saved_note_is_found_and_read(pool: PgPool) {
    let client: Client = connect(pool).await;
    let note: JsonObject =
        object!({ "title": "Boiler", "body": "The boiler was serviced in March" });

    let created: Value = output(call(&client, "create_node", note.into()).await);
    let found: Value = output(call(&client, "search", object!({ "query": "boiler" }).into()).await);
    let read: Value = output(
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
    let client: Client = connect(pool).await;

    for (tool, arguments) in [
        ("create_node", object!({ "title": " ", "body": "" })),
        ("search", object!({ "query": "boiler", "limit": 21 })),
        ("get_node", object!({ "id": "not-a-uuid" })),
    ] {
        let result: CallToolResult = call(&client, tool, arguments.into()).await;

        assert_eq!(result.is_error, Some(true), "{tool}");
    }
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn every_tool_publishes_a_description_and_schemas(pool: PgPool) {
    let client: Client = connect(pool).await;

    let tools: Vec<Tool> = client.list_all_tools().await.unwrap();

    let mut names: Vec<&str> = tools
        .iter()
        .map(|tool: &Tool| -> &str { tool.name.as_ref() })
        .collect();
    names.sort_unstable();
    assert_eq!(
        names,
        [
            "connect",
            "create_node",
            "define_type",
            "delete_node",
            "disconnect",
            "get_history",
            "get_node",
            "list_nodes",
            "list_types_and_relations",
            "restore_node",
            "revert_node",
            "search",
            "update_node"
        ]
    );
    let mut destructive: Vec<&str> = tools
        .iter()
        .filter(|tool: &&Tool| -> bool {
            let hint: Option<bool> = tool
                .annotations
                .as_ref()
                .and_then(|a: &ToolAnnotations| -> Option<bool> { a.destructive_hint });
            tool.annotations
                .as_ref()
                .and_then(|a: &ToolAnnotations| -> Option<bool> { a.read_only_hint })
                == Some(false)
                && hint == Some(true)
        })
        .map(|tool: &Tool| -> &str { tool.name.as_ref() })
        .collect();
    destructive.sort_unstable();
    assert_eq!(
        destructive,
        ["delete_node", "disconnect", "revert_node", "update_node"]
    );
    assert!(
        tools.iter().all(|tool: &Tool| -> bool {
            tool.description.is_some() && tool.output_schema.is_some()
        })
    );
    for tool in &tools {
        assert!(
            tool.input_schema.contains_key("properties"),
            "{}",
            tool.name
        );
        assert_eq!(
            tool.input_schema.get("additionalProperties"),
            Some(&Value::Bool(false)),
            "{}",
            tool.name
        );
    }
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn cancelled_save_is_not_stored(pool: PgPool) {
    let (embedder, has_started, release): (Arc<HeldEmbedder>, Receiver<()>, Sender<()>) =
        HeldEmbedder::new();
    let client: Client = connect_with(pool.clone(), embedder).await;
    let arguments: JsonObject = object!({ "title": "Boiler", "body": "Serviced" });
    let request: ClientRequest = ClientRequest::CallToolRequest(CallToolRequest::new(
        CallToolRequestParams::new("create_node").with_arguments(arguments),
    ));
    let handle: RequestHandle<RoleClient> = client
        .send_cancellable_request(request, PeerRequestOptions::no_options())
        .await
        .unwrap();
    tokio::task::spawn_blocking(move || -> () { has_started.recv().unwrap() })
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
