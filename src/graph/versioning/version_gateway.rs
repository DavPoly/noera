//! SQL for changing nodes and keeping their earlier versions.
//!
//! A change locks the node, archives the current row, then rewrites it, all in one
//! transaction.

use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::version_model::{Version, VersionSummary};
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

/// Marks a node deleted or live as the next revision.
///
/// # Errors
///
/// Returns an error when the update fails.
pub async fn set_deleted(
    connection: &mut PgConnection,
    id: Uuid,
    deleted: bool,
) -> Result<Node, sqlx::Error> {
    sqlx::query_as(
        "UPDATE nodes SET deleted_at = CASE WHEN $2 THEN now() END, \
         revision = revision + 1, updated_at = now() WHERE id = $1 \
         RETURNING id, node_type, title, body, revision, created_at, updated_at, deleted_at",
    )
    .bind(id)
    .bind(deleted)
    .fetch_one(connection)
    .await
}

/// Title and body of an earlier version.
///
/// # Errors
///
/// Returns an error when the query fails.
pub async fn find_earlier_text(
    connection: &mut PgConnection,
    id: Uuid,
    revision: i32,
) -> Result<Option<(String, String)>, sqlx::Error> {
    sqlx::query_as("SELECT title, body FROM node_versions WHERE node_id = $1 AND revision = $2")
        .bind(id)
        .bind(revision)
        .fetch_optional(connection)
        .await
}

/// The newest versions of a node, the current one first. Empty when there is no such node.
///
/// # Errors
///
/// Returns an error when the query fails.
pub async fn list_versions(
    pool: &PgPool,
    id: Uuid,
    limit: u32,
) -> Result<Vec<VersionSummary>, sqlx::Error> {
    sqlx::query_as(
        "SELECT revision, title, updated_at, deleted_at IS NOT NULL AS deleted FROM ( \
         SELECT revision, title, updated_at, deleted_at FROM nodes WHERE id = $1 \
         UNION ALL \
         SELECT revision, title, updated_at, deleted_at FROM node_versions WHERE node_id = $1 \
         ) AS versions ORDER BY revision DESC LIMIT $2",
    )
    .bind(id)
    .bind(i64::from(limit))
    .fetch_all(pool)
    .await
}

/// One version of a node, the current one included.
///
/// # Errors
///
/// Returns an error when the query fails.
pub async fn find_version(
    pool: &PgPool,
    id: Uuid,
    revision: i32,
) -> Result<Option<Version>, sqlx::Error> {
    sqlx::query_as(
        "SELECT revision, title, body, updated_at, deleted_at IS NOT NULL AS deleted FROM ( \
         SELECT revision, title, body, updated_at, deleted_at FROM nodes WHERE id = $1 \
         UNION ALL \
         SELECT revision, title, body, updated_at, deleted_at FROM node_versions \
         WHERE node_id = $1 \
         ) AS versions WHERE revision = $2",
    )
    .bind(id)
    .bind(revision)
    .fetch_optional(pool)
    .await
}
