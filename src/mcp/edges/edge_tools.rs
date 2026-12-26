//! The tools that connect and disconnect nodes.

use rmcp::handler::server::wrapper::{Json, Parameters};
use rmcp::{tool, tool_router};
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use super::edge_constants::{CONNECT_DESCRIPTION, DISCONNECT_DESCRIPTION};
use super::edge_model::{ConnectInput, ConnectedOutput, ConnectionInput, ConnectionOutput};
use crate::common::errors::{Error, ValidationError};
use crate::graph::edges::edge_model::{ConnectionKey, Note};
use crate::mcp::tool_server::{ToolServer, parse_uuid, report};

/// The id of one end. Text that is not a UUID cannot belong to any node.
fn parse_end(tool: &'static str, end: &'static str, id: &str) -> Result<Uuid, String> {
    parse_uuid(tool, id, &Error::MissingEnd { end })
}

/// The checked connection of a call, and how it is answered.
fn parse_connection(
    tool: &'static str,
    input: ConnectionInput,
) -> Result<(ConnectionKey, ConnectionOutput), String> {
    let from: Uuid = parse_end(tool, "from", &input.from)?;
    let to: Uuid = parse_end(tool, "to", &input.to)?;
    let key: ConnectionKey = ConnectionKey::new(from, to, &input.relation)
        .map_err(|error: ValidationError| -> String { report(tool, &error.into()) })?;
    let output: ConnectionOutput = ConnectionOutput {
        from: from.to_string(),
        to: to.to_string(),
        relation: input.relation,
    };
    Ok((key, output))
}

#[tool_router(router = edge_router, vis = "pub(in crate::mcp)")]
impl ToolServer {
    #[tool(
        description = CONNECT_DESCRIPTION,
        annotations(read_only_hint = false, destructive_hint = false, open_world_hint = false)
    )]
    async fn connect(
        &self,
        Parameters(input): Parameters<ConnectInput>,
        cancellation: CancellationToken,
    ) -> Result<Json<ConnectedOutput>, String> {
        let (key, connection): (ConnectionKey, ConnectionOutput) =
            parse_connection("connect", input.connection)?;
        let note: Option<Note> = input
            .note
            .map(|text: String| -> Result<Note, ValidationError> { Note::new(&text) })
            .transpose()
            .map_err(|error: ValidationError| -> String { report("connect", &error.into()) })?;
        let note: Option<String> = self
            .edges
            .connect(key, note, || -> bool { cancellation.is_cancelled() })
            .await
            .map_err(|error: Error| -> String { report("connect", &error) })?;
        tracing::info!(from = %connection.from, to = %connection.to, "nodes connected");
        Ok(Json(ConnectedOutput { connection, note }))
    }

    #[tool(
        description = DISCONNECT_DESCRIPTION,
        annotations(read_only_hint = false, destructive_hint = true, open_world_hint = false)
    )]
    async fn disconnect(
        &self,
        Parameters(input): Parameters<ConnectionInput>,
        cancellation: CancellationToken,
    ) -> Result<Json<ConnectionOutput>, String> {
        let (key, connection): (ConnectionKey, ConnectionOutput) =
            parse_connection("disconnect", input)?;
        self.edges
            .disconnect(key, || -> bool { cancellation.is_cancelled() })
            .await
            .map_err(|error: Error| -> String { report("disconnect", &error) })?;
        tracing::info!(from = %connection.from, to = %connection.to, "nodes disconnected");
        Ok(Json(connection))
    }
}
