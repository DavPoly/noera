//! SQL for connections and their relation names.

use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::edge_model::{ConnectionKey, Note};

/// Locks both ends against changes until the transaction ends, in id order so that two
/// calls cannot block each other. Returns each node found and whether it is deleted.
pub async fn lock_ends(
    connection: &mut PgConnection,
    key: &ConnectionKey,
) -> Result<Vec<(Uuid, bool)>, sqlx::Error> {
    sqlx::query_as(
        "SELECT id, deleted_at IS NOT NULL FROM nodes WHERE id IN ($1, $2) ORDER BY id FOR UPDATE",
    )
    .bind(key.source_id)
    .bind(key.target_id)
    .fetch_all(connection)
    .await
}

/// Adds a relation name unless it exists.
pub async fn insert_relation(connection: &mut PgConnection, name: &str) -> Result<(), sqlx::Error> {
    sqlx::query("INSERT INTO edge_types (name) VALUES ($1) ON CONFLICT (name) DO NOTHING")
        .bind(name)
        .execute(connection)
        .await?;
    Ok(())
}

/// All relation names, in alphabetical order.
pub async fn list_relations(pool: &PgPool) -> Result<Vec<String>, sqlx::Error> {
    sqlx::query_scalar("SELECT name FROM edge_types ORDER BY name")
        .fetch_all(pool)
        .await
}

/// Inserts a connection unless the two are connected this way already, and says whether
/// it did.
pub async fn insert_edge(
    connection: &mut PgConnection,
    key: &ConnectionKey,
    note: Option<&Note>,
) -> Result<bool, sqlx::Error> {
    let inserted: u64 = sqlx::query(
        "INSERT INTO edges (source_id, target_id, relation, note) VALUES ($1, $2, $3, $4) \
         ON CONFLICT (source_id, relation, target_id) WHERE deleted_at IS NULL DO NOTHING",
    )
    .bind(key.source_id)
    .bind(key.target_id)
    .bind(&key.relation)
    .bind(note.map(Note::as_str))
    .execute(connection)
    .await?
    .rows_affected();
    Ok(inserted == 1)
}

/// Brings back the latest disconnected connection and returns its note, unless there is
/// none or the two are connected this way already.
pub async fn revive_edge(
    connection: &mut PgConnection,
    key: &ConnectionKey,
) -> Result<Option<Option<String>>, sqlx::Error> {
    sqlx::query_scalar(
        "UPDATE edges SET deleted_at = NULL WHERE id = ( \
         SELECT id FROM edges WHERE source_id = $1 AND target_id = $2 AND relation = $3 \
         AND deleted_at IS NOT NULL ORDER BY deleted_at DESC LIMIT 1 \
         ) AND NOT EXISTS ( \
         SELECT 1 FROM edges WHERE source_id = $1 AND target_id = $2 AND relation = $3 \
         AND deleted_at IS NULL \
         ) RETURNING note",
    )
    .bind(key.source_id)
    .bind(key.target_id)
    .bind(&key.relation)
    .fetch_optional(connection)
    .await
}

/// Marks a connection disconnected, and says whether there was one.
pub async fn delete_edge(
    connection: &mut PgConnection,
    key: &ConnectionKey,
) -> Result<bool, sqlx::Error> {
    let deleted: u64 = sqlx::query(
        "UPDATE edges SET deleted_at = clock_timestamp() \
         WHERE source_id = $1 AND target_id = $2 AND relation = $3 AND deleted_at IS NULL",
    )
    .bind(key.source_id)
    .bind(key.target_id)
    .bind(&key.relation)
    .execute(connection)
    .await?
    .rows_affected();
    Ok(deleted == 1)
}
