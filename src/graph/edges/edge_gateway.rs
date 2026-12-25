//! SQL for connections and their relation names.

use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::edge_model::{ConnectionKey, Note};

/// Locks both ends against changes until the transaction ends, in id order so that two
/// calls cannot block each other. Returns each node
/// found and whether it is deleted.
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
