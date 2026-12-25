//! SQL for node types.

use sqlx::{PgConnection, PgPool};

use super::type_model::NodeType;

/// All node types, in alphabetical order of their names.
///
/// # Errors
///
/// Returns an error when the query fails.
pub async fn list_types(pool: &PgPool) -> Result<Vec<NodeType>, sqlx::Error> {
    sqlx::query_as("SELECT name, description FROM node_types ORDER BY name")
        .fetch_all(pool)
        .await
}

/// Inserts a type unless its name is taken, and says whether it did.
///
/// # Errors
///
/// Returns an error when the insert fails.
pub async fn insert_type(
    connection: &mut PgConnection,
    node_type: &NodeType,
) -> Result<bool, sqlx::Error> {
    let inserted: u64 = sqlx::query(
        "INSERT INTO node_types (name, description) VALUES ($1, $2) \
         ON CONFLICT (name) DO NOTHING",
    )
    .bind(&node_type.name)
    .bind(&node_type.description)
    .execute(connection)
    .await?
    .rows_affected();
    Ok(inserted == 1)
}
