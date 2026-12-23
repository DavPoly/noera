//! Connection pool.

use sqlx::PgPool;
use sqlx::postgres::PgPoolOptions;

use crate::common::constants::{DATABASE_ACQUIRE_TIMEOUT, MAX_DATABASE_CONNECTIONS};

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
