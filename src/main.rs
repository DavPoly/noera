//! `noera` serves MCP over stdio; `noera setup` prepares the database and the model.
//!
//! Both read `DATABASE_URL`. Standard output carries only the protocol.

use std::error::Error;
use std::io;
use std::process::ExitCode;
use std::sync::Arc;

use noera::common::config::Config;
use noera::common::database;
use noera::common::errors::{EmbeddingError, describe_database_error};
use noera::mcp::tool_server::ToolServer;
use noera::retrieval::embedding::embedder::Embedder;
use noera::retrieval::embedding::embedding_constants::PROBE_QUERY;
use noera::retrieval::embedding::gemma_embedder::GemmaEmbedder;
use rmcp::ServiceExt;
use rmcp::service::ServerInitializeError;
use rmcp::service::{RoleServer, RunningService};
use sqlx::PgPool;
use sqlx::migrate::MigrateError;
use tracing_subscriber::Registry;
use tracing_subscriber::filter::Targets;
use tracing_subscriber::fmt::format::{DefaultFields, Format};
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;

/// Only this program's events are logged: libraries may log whole requests.
const LOG_TARGET: &str = "noera";
const SETUP_COMMAND: &str = "setup";
const USAGE: &str = "usage: noera         serve MCP over stdio
       noera setup   create the database tables and download the model
both need the DATABASE_URL environment variable";

#[tokio::main]
async fn main() -> ExitCode {
    let log_layer: tracing_subscriber::fmt::Layer<
        Registry,
        DefaultFields,
        Format,
        fn() -> io::Stderr,
    > = tracing_subscriber::fmt::layer()
        .with_ansi(false)
        .with_writer(io::stderr);
    tracing_subscriber::registry()
        .with(log_layer)
        .with(Targets::new().with_target(LOG_TARGET, tracing::Level::INFO))
        .init();

    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let outcome: Result<(), Box<dyn Error>> = match arguments.as_slice() {
        [] => serve().await,
        [command] if command == SETUP_COMMAND => setup().await,
        _ => Err(USAGE.into()),
    };
    match outcome {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("noera: {error}");
            ExitCode::FAILURE
        }
    }
}

fn load_config() -> Result<Config, Box<dyn Error>> {
    let config: Config = Config::from_env()?;
    config.enter_model_cache_dir()?;
    Ok(config)
}

async fn serve() -> Result<(), Box<dyn Error>> {
    let config: Config = load_config()?;
    let pool: PgPool = database::connect_on_demand(&config.database_url)
        .map_err(|error: sqlx::Error| -> String { describe_database_error(&error) })?;
    let server: ToolServer = ToolServer::new(pool, Arc::new(GemmaEmbedder::default()));
    let running: RunningService<RoleServer, ToolServer> =
        server.serve(rmcp::transport::stdio()).await.map_err(
            |error: ServerInitializeError| -> &'static str { describe_handshake_error(&error) },
        )?;
    running.waiting().await?;
    Ok(())
}

/// The library's own message can quote what the client sent, so it is not printed.
fn describe_handshake_error(error: &ServerInitializeError) -> &'static str {
    match error {
        ServerInitializeError::ExpectedInitializeRequest(_) => {
            "the first message from the client must be `initialize`"
        }
        ServerInitializeError::ConnectionClosed(_) => {
            "the client closed the connection before it sent `initialize`"
        }
        _ => "the MCP handshake failed",
    }
}

async fn setup() -> Result<(), Box<dyn Error>> {
    let config: Config = load_config()?;
    database::connect_and_migrate(&config.database_url)
        .await
        .map_err(|error: MigrateError| -> String {
            match error {
                MigrateError::Execute(source) => describe_database_error(&source),
                other => other.to_string(),
            }
        })?;
    tracing::info!("database is ready; downloading and loading the model");
    tokio::task::spawn_blocking(|| -> Result<Vec<f32>, EmbeddingError> {
        GemmaEmbedder::default().embed_query(PROBE_QUERY)
    })
    .await??;
    tracing::info!("setup finished");
    Ok(())
}
