//! SQL for nearest-neighbour search.

use pgvector::Vector;
use sqlx::PgPool;

use super::search_model::SearchHit;

/// Passages of live nodes closest to the vector, closest first.
///
/// Only vectors made by `model` are compared. Every one is compared: an approximate index
/// would pick its candidates before deleted nodes and other models are filtered out.
///
/// # Errors
///
/// Returns an error when the query fails.
pub async fn nearest_passages(
    pool: &PgPool,
    embedding: Vector,
    model: &str,
    limit: u32,
) -> Result<Vec<SearchHit>, sqlx::Error> {
    sqlx::query_as(
        "SELECT n.id AS node_id, n.node_type, n.title, c.content AS passage, \
         1 - (c.embedding <=> $1) AS score \
         FROM chunks c JOIN nodes n ON n.id = c.node_id \
         WHERE n.deleted_at IS NULL AND c.model = $2 \
         ORDER BY c.embedding <=> $1 LIMIT $3",
    )
    .bind(embedding)
    .bind(model)
    .bind(i64::from(limit))
    .fetch_all(pool)
    .await
}
