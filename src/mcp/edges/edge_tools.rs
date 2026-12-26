//! The tools that connect, disconnect and walk nodes.

use rmcp::handler::server::wrapper::{Json, Parameters};
use rmcp::{tool, tool_router};
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use super::edge_constants::{CONNECT_DESCRIPTION, DISCONNECT_DESCRIPTION, NEIGHBORS_DESCRIPTION};
use super::edge_model::{
    ConnectInput, ConnectedOutput, ConnectionOutput, DisconnectInput, NeighborsInput,
    NeighborsOutput,
};
use crate::common::errors::{Error, ValidationError};
use crate::graph::edges::edge_model::{ConnectionKey, NeighborRequest, Neighborhood, Note};
use crate::mcp::tool_server::{ToolServer, parse_id, parse_uuid, report};

/// The id of one end. Text that is not a UUID cannot belong to any node.
fn parse_end(tool: &'static str, end: &'static str, id: &str) -> Result<Uuid, String> {
    parse_uuid(tool, id, &Error::MissingEnd { end })
}

/// The checked ends and relation of a call, and how they are answered.
fn parse_connection(
    tool: &'static str,
    from: &str,
    to: &str,
    relation: String,
) -> Result<(ConnectionKey, ConnectionOutput), String> {
    let (from, to): (Uuid, Uuid) = (parse_end(tool, "from", from)?, parse_end(tool, "to", to)?);
    let key: ConnectionKey = ConnectionKey::new(from, to, &relation)
        .map_err(|error: ValidationError| -> String { report(tool, &error.into()) })?;
    let output: ConnectionOutput = ConnectionOutput {
        from: from.to_string(),
        to: to.to_string(),
        relation,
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
            parse_connection("connect", &input.from, &input.to, input.relation)?;
        let note: Option<Note> = input
            .note
            .map(|text: String| -> Result<Note, ValidationError> { Note::new(&text) })
            .transpose()
            .map_err(|error: ValidationError| -> String { report("connect", &error.into()) })?;
        let saved_note: Option<String> = self
            .edges
            .connect(key, note, || -> bool { cancellation.is_cancelled() })
            .await
            .map_err(|error: Error| -> String { report("connect", &error) })?;
        tracing::info!(from = %connection.from, to = %connection.to, "nodes connected");
        Ok(Json(ConnectedOutput {
            connection,
            note: saved_note,
        }))
    }

    #[tool(
        description = DISCONNECT_DESCRIPTION,
        annotations(read_only_hint = false, destructive_hint = true, open_world_hint = false)
    )]
    async fn disconnect(
        &self,
        Parameters(input): Parameters<DisconnectInput>,
        cancellation: CancellationToken,
    ) -> Result<Json<ConnectionOutput>, String> {
        let (key, connection): (ConnectionKey, ConnectionOutput) =
            parse_connection("disconnect", &input.from, &input.to, input.relation)?;
        self.edges
            .disconnect(key, || -> bool { cancellation.is_cancelled() })
            .await
            .map_err(|error: Error| -> String { report("disconnect", &error) })?;
        tracing::info!(from = %connection.from, to = %connection.to, "nodes disconnected");
        Ok(Json(connection))
    }

    #[tool(
        description = NEIGHBORS_DESCRIPTION,
        annotations(read_only_hint = true, open_world_hint = false)
    )]
    async fn neighbors(
        &self,
        Parameters(input): Parameters<NeighborsInput>,
    ) -> Result<Json<NeighborsOutput>, String> {
        let id: Uuid = parse_id("neighbors", &input.id)?;
        let request: NeighborRequest = NeighborRequest::new(id, input.depth, input.relation)
            .map_err(|error: ValidationError| -> String { report("neighbors", &error.into()) })?;
        let found: Neighborhood = self
            .edges
            .neighbors(request)
            .await
            .map_err(|error: Error| -> String { report("neighbors", &error) })?;
        Ok(Json(found.into()))
    }
}
