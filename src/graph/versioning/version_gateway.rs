//! SQL for changing nodes and keeping their earlier versions.
//!
//! A change locks the node, archives the current row, then rewrites it, all in one
//! transaction.

use sqlx::PgConnection;
use uuid::Uuid;

use crate::graph::node_model::Node;

/// The node with this id, locked against other changes until the transaction ends.
///
/// # Errors
///
/// Returns an error when the query fails.
pub async fn lock_node(
    connection: &mut PgConnection,
    id: Uuid,
) -> Result<Option<Node>, sqlx::Error> {
    sqlx::query_as(
        "SELECT id, node_type, title, body, revision, created_at, updated_at, deleted_at \
         FROM nodes WHERE id = $1 FOR UPDATE",
    )
    .bind(id)
    .fetch_optional(connection)
    .await
}

/// Copies the current row of a node into its earlier versions.
///
/// # Errors
///
/// Returns an error when the insert fails.
pub async fn archive_node(connection: &mut PgConnection, id: Uuid) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO node_versions (node_id, revision, title, body, updated_at, deleted_at) \
         SELECT id, revision, title, body, updated_at, deleted_at FROM nodes WHERE id = $1",
    )
    .bind(id)
    .execute(connection)
    .await?;
    Ok(())
}

/// Sets title and body as the next revision.
///
/// # Errors
///
/// Returns an error when the update fails.
pub async fn rewrite_node(
    connection: &mut PgConnection,
    id: Uuid,
    title: &str,
    body: &str,
) -> Result<Node, sqlx::Error> {
    sqlx::query_as(
        "UPDATE nodes SET title = $2, body = $3, revision = revision + 1, updated_at = now() \
         WHERE id = $1 \
         RETURNING id, node_type, title, body, revision, created_at, updated_at, deleted_at",
    )
    .bind(id)
    .bind(title)
    .bind(body)
    .fetch_one(connection)
    .await
}
