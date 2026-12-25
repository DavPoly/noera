//! SQL for node types, nodes and their chunks.

use pgvector::Vector;
use sqlx::{PgConnection, PgPool, Postgres, Transaction};
use uuid::Uuid;

use super::node_constants::MAX_LISTED_NODES;
use super::node_model::{ListRequest, NewNode, Node, NodeSummary};

/// Names of all node types, in alphabetical order.
///
/// # Errors
///
/// Returns an error when the query fails.
pub async fn list_node_types(pool: &PgPool) -> Result<Vec<String>, sqlx::Error> {
    sqlx::query_scalar("SELECT name FROM node_types ORDER BY name")
        .fetch_all(pool)
        .await
}

/// Inserts a node and returns it as stored.
///
/// # Errors
///
/// Returns an error when the insert fails.
pub async fn insert_node(
    connection: &mut PgConnection,
    node: &NewNode,
) -> Result<Node, sqlx::Error> {
    sqlx::query_as(
        "INSERT INTO nodes (node_type, title, body) VALUES ($1, $2, $3) \
         RETURNING id, node_type, title, body, revision, created_at, updated_at, deleted_at",
    )
    .bind(node.node_type())
    .bind(node.title())
    .bind(node.body())
    .fetch_one(connection)
    .await
}

/// A passage of a node with its vector.
#[derive(Debug)]
pub struct NewChunk<'a> {
    /// Node the passage belongs to.
    pub node_id: Uuid,
    /// Position of the passage within the node, starting at 0.
    pub ordinal: i32,
    /// Text of the passage.
    pub content: &'a str,
    /// Vector of the passage.
    pub embedding: Vector,
    /// Model that produced the vector.
    pub model: &'a str,
}

/// Inserts one passage of a node.
///
/// # Errors
///
/// Returns an error when the insert fails.
pub async fn insert_chunk(
    connection: &mut PgConnection,
    chunk: NewChunk<'_>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO chunks (node_id, ordinal, content, embedding, model) \
         VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(chunk.node_id)
    .bind(chunk.ordinal)
    .bind(chunk.content)
    .bind(chunk.embedding)
    .bind(chunk.model)
    .execute(connection)
    .await?;
    Ok(())
}

/// Removes every passage of a node, ahead of writing new ones.
///
/// # Errors
///
/// Returns an error when the delete fails.
pub async fn delete_chunks(
    connection: &mut PgConnection,
    node_id: Uuid,
) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM chunks WHERE node_id = $1")
        .bind(node_id)
        .execute(connection)
        .await?;
    Ok(())
}

/// The node with this id, including a deleted one.
///
/// # Errors
///
/// Returns an error when the query fails.
pub async fn find_node(pool: &PgPool, id: Uuid) -> Result<Option<Node>, sqlx::Error> {
    sqlx::query_as(
        "SELECT id, node_type, title, body, revision, created_at, updated_at, deleted_at \
         FROM nodes WHERE id = $1",
    )
    .bind(id)
    .fetch_optional(pool)
    .await
}

/// A read-only transaction in which every query sees the database as the first one did.
///
/// # Errors
///
/// Returns an error when the transaction cannot be started.
pub async fn begin_snapshot(pool: &PgPool) -> Result<Transaction<'static, Postgres>, sqlx::Error> {
    pool.begin_with("BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY")
        .await
}

/// Live or deleted nodes, the latest change first, at most [`MAX_LISTED_NODES`].
///
/// # Errors
///
/// Returns an error when the query fails.
pub async fn list_nodes(
    connection: &mut PgConnection,
    request: &ListRequest,
) -> Result<Vec<NodeSummary>, sqlx::Error> {
    sqlx::query_as(
        "SELECT id, node_type, title, revision, updated_at, deleted_at FROM nodes \
         WHERE (deleted_at IS NOT NULL) = $1 AND ($2::text IS NULL OR node_type = $2) \
         ORDER BY updated_at DESC, id LIMIT $3",
    )
    .bind(request.deleted())
    .bind(request.node_type())
    .bind(i64::from(MAX_LISTED_NODES))
    .fetch_all(connection)
    .await
}

/// How many nodes match a listing, without the cap.
///
/// # Errors
///
/// Returns an error when the query fails.
pub async fn count_nodes(
    connection: &mut PgConnection,
    request: &ListRequest,
) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT count(*) FROM nodes \
         WHERE (deleted_at IS NOT NULL) = $1 AND ($2::text IS NULL OR node_type = $2)",
    )
    .bind(request.deleted())
    .bind(request.node_type())
    .fetch_one(connection)
    .await
}
