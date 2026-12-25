//! Connection pool and schema migrations.

use sqlx::PgPool;
use sqlx::migrate::{MigrateError, Migrator};
use sqlx::postgres::PgPoolOptions;

use crate::common::constants::{DATABASE_ACQUIRE_TIMEOUT, MAX_DATABASE_CONNECTIONS};

/// The schema migrations built into the program.
pub static MIGRATOR: Migrator = sqlx::migrate!();

fn pool_options() -> PgPoolOptions {
    PgPoolOptions::new()
        .max_connections(MAX_DATABASE_CONNECTIONS)
        .acquire_timeout(DATABASE_ACQUIRE_TIMEOUT)
}

/// Creates a pool that connects on first use, so start-up never waits for the database.
///
/// # Errors
///
/// Returns an error when the URL cannot be parsed.
pub fn connect_on_demand(database_url: &str) -> Result<PgPool, sqlx::Error> {
    pool_options().connect_lazy(database_url)
}

/// Connects now and applies every pending migration.
///
/// # Errors
///
/// Returns an error when the database is unreachable or a migration fails.
pub async fn connect_and_migrate(database_url: &str) -> Result<(), MigrateError> {
    let pool: PgPool = pool_options().connect(database_url).await?;
    MIGRATOR.run(&pool).await?;
    pool.close().await;
    Ok(())
}
