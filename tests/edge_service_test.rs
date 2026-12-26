//! Connecting and disconnecting nodes against a real Postgres.

// A failed expectation is how a test fails.
#![allow(clippy::unwrap_used)]

use std::time::Duration;

use noera::common::errors::Error;
use noera::graph::edges::edge_model::{ConnectionKey, Note};
use noera::graph::edges::edge_service::EdgeService;
use sqlx::{PgPool, Postgres, Transaction};
use tokio::task::JoinHandle;
use uuid::Uuid;

const RELATION: &str = "cites";
/// Pause between two looks at which sessions wait for a lock.
const LOCK_POLL_INTERVAL: Duration = Duration::from_millis(10);
/// Sessions waiting for a lock once `disconnect` does.
const DISCONNECT_BLOCKED: i64 = 1;
/// Sessions waiting for a lock once `connect` also does, behind `disconnect`.
const BOTH_BLOCKED: i64 = 2;

/// Note and whether it is disconnected, of a stored connection.
type StoredEdge = (Option<String>, bool);

/// A stored connection that has a note.
fn stored_edge(note: &str, is_disconnected: bool) -> StoredEdge {
    (Some(note.to_owned()), is_disconnected)
}

/// The "old" connection left disconnected, and the "new" one in force.
fn old_replaced_by_new() -> [StoredEdge; 2] {
    [stored_edge("old", true), stored_edge("new", false)]
}

struct Fixture {
    pool: PgPool,
    service: EdgeService,
    key: ConnectionKey,
    ends: [Uuid; 2],
}

impl Fixture {
    async fn new(pool: PgPool) -> Self {
        let ends: [Uuid; 2] = sqlx::query_scalar(
            "INSERT INTO nodes (node_type, title, body) \
             VALUES ('note', 'A', ''), ('note', 'B', '') RETURNING id",
        )
        .fetch_all(&pool)
        .await
        .unwrap()
        .try_into()
        .unwrap();
        Self {
            service: EdgeService::new(pool.clone()),
            key: ConnectionKey::new(ends[0], ends[1], RELATION).unwrap(),
            pool,
            ends,
        }
    }

    async fn connect(&self, note: Option<&str>) -> Result<Option<String>, Error> {
        let note: Option<Note> = note.map(|text: &str| -> Note { Note::new(text).unwrap() });
        let key: ConnectionKey = self.key.clone();
        self.service.connect(key, note, || -> bool { false }).await
    }

    async fn disconnect(&self) -> Result<(), Error> {
        let key: ConnectionKey = self.key.clone();
        self.service.disconnect(key, || -> bool { false }).await
    }

    /// Starts `disconnect` in its own task.
    fn spawn_disconnect(&self) -> JoinHandle<Result<(), Error>> {
        let (service, key): (EdgeService, ConnectionKey) = (self.service.clone(), self.key.clone());
        tokio::spawn(async move { service.disconnect(key, || -> bool { false }).await })
    }

    /// Starts `connect` without a note in its own task.
    fn spawn_connect(&self) -> JoinHandle<Result<Option<String>, Error>> {
        let (service, key): (EdgeService, ConnectionKey) = (self.service.clone(), self.key.clone());
        tokio::spawn(async move { service.connect(key, None, || -> bool { false }).await })
    }

    /// Every stored connection, oldest first.
    async fn stored(&self) -> Vec<StoredEdge> {
        sqlx::query_as("SELECT note, deleted_at IS NOT NULL FROM edges ORDER BY created_at")
            .fetch_all(&self.pool)
            .await
            .unwrap()
    }
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn connecting_saves_the_direction_and_the_relation_name(pool: PgPool) {
    let fixture: Fixture = Fixture::new(pool).await;

    fixture.connect(Some("why")).await.unwrap();

    let ends: (Uuid, Uuid) = sqlx::query_as("SELECT source_id, target_id FROM edges")
        .fetch_one(&fixture.pool)
        .await
        .unwrap();
    assert_eq!([ends.0, ends.1], fixture.ends);
    assert_eq!(fixture.service.relations().await.unwrap(), [RELATION]);
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn existing_connection_is_refused_and_unchanged(pool: PgPool) {
    let fixture: Fixture = Fixture::new(pool).await;
    fixture.connect(None).await.unwrap();

    for note in [None, Some("other")] {
        let repeated: Result<Option<String>, Error> = fixture.connect(note).await;

        assert!(matches!(repeated, Err(Error::AlreadyConnected)));
    }
    assert_eq!(fixture.stored().await, [(None, false)]);
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn opposite_directions_are_two_connections(pool: PgPool) {
    let mut fixture: Fixture = Fixture::new(pool).await;
    fixture.connect(None).await.unwrap();
    fixture.key = ConnectionKey::new(fixture.ends[1], fixture.ends[0], RELATION).unwrap();

    fixture.connect(None).await.unwrap();

    assert_eq!(fixture.stored().await, [(None, false), (None, false)]);
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn missing_end_is_refused_by_name(pool: PgPool) {
    let mut fixture: Fixture = Fixture::new(pool).await;
    let [from, to]: [Uuid; 2] = fixture.ends;

    for (end, source, target) in [("from", Uuid::nil(), to), ("to", from, Uuid::nil())] {
        fixture.key = ConnectionKey::new(source, target, RELATION).unwrap();

        let refused: Result<Option<String>, Error> = fixture.connect(None).await;

        assert!(matches!(refused, Err(Error::MissingEnd { end: named }) if named == end));
    }
    assert!(fixture.service.relations().await.unwrap().is_empty());
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn deleted_end_is_refused_by_name(pool: PgPool) {
    let fixture: Fixture = Fixture::new(pool).await;

    for (end, id) in ["from", "to"].into_iter().zip(fixture.ends) {
        sqlx::query("UPDATE nodes SET deleted_at = CASE WHEN id = $1 THEN now() END")
            .bind(id)
            .execute(&fixture.pool)
            .await
            .unwrap();

        let refused: Result<Option<String>, Error> = fixture.connect(None).await;

        assert!(matches!(refused, Err(Error::DeletedEnd { end: named }) if named == end));
    }
    assert!(fixture.stored().await.is_empty());
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn cancelled_connection_saves_nothing(pool: PgPool) {
    let fixture: Fixture = Fixture::new(pool).await;

    let cancelled: Result<Option<String>, Error> = fixture
        .service
        .connect(fixture.key.clone(), None, || -> bool { true })
        .await;

    assert!(matches!(cancelled, Err(Error::Cancelled)));
    assert!(fixture.stored().await.is_empty());
    assert!(fixture.service.relations().await.unwrap().is_empty());
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn connecting_again_without_a_note_revives_the_old_one(pool: PgPool) {
    let fixture: Fixture = Fixture::new(pool).await;
    fixture.connect(Some("why")).await.unwrap();
    fixture.disconnect().await.unwrap();

    let note: Option<String> = fixture.connect(None).await.unwrap();

    assert_eq!(note.as_deref(), Some("why"));
    assert_eq!(fixture.stored().await, [stored_edge("why", false)]);
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn connecting_again_with_a_note_keeps_the_old_one_in_history(pool: PgPool) {
    let fixture: Fixture = Fixture::new(pool).await;
    fixture.connect(Some("old")).await.unwrap();
    fixture.disconnect().await.unwrap();

    fixture.connect(Some("new")).await.unwrap();

    assert_eq!(fixture.stored().await, old_replaced_by_new());
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn cancelled_revival_leaves_the_connection_disconnected(pool: PgPool) {
    let fixture: Fixture = Fixture::new(pool).await;
    fixture.connect(Some("why")).await.unwrap();
    fixture.disconnect().await.unwrap();

    let cancelled: Result<Option<String>, Error> = fixture
        .service
        .connect(fixture.key.clone(), None, || -> bool { true })
        .await;

    assert!(matches!(cancelled, Err(Error::Cancelled)));
    assert_eq!(fixture.stored().await, [stored_edge("why", true)]);
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn reviving_brings_back_only_the_latest_disconnected_one(pool: PgPool) {
    let fixture: Fixture = Fixture::new(pool).await;
    for text in ["old", "new"] {
        fixture.connect(Some(text)).await.unwrap();
        fixture.disconnect().await.unwrap();
    }

    let note: Option<String> = fixture.connect(None).await.unwrap();

    assert_eq!(note.as_deref(), Some("new"));
    assert_eq!(fixture.stored().await, old_replaced_by_new());
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn disconnecting_twice_is_refused(pool: PgPool) {
    let fixture: Fixture = Fixture::new(pool).await;
    fixture.connect(None).await.unwrap();
    fixture.disconnect().await.unwrap();

    let repeated: Result<(), Error> = fixture.disconnect().await;

    assert!(matches!(repeated, Err(Error::NotConnected)));
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn disconnecting_in_the_wrong_direction_is_refused(pool: PgPool) {
    let mut fixture: Fixture = Fixture::new(pool).await;
    fixture.connect(None).await.unwrap();
    fixture.key = ConnectionKey::new(fixture.ends[1], fixture.ends[0], RELATION).unwrap();

    let reversed: Result<(), Error> = fixture.disconnect().await;

    assert!(matches!(reversed, Err(Error::NotConnected)));
    assert_eq!(fixture.stored().await, [(None, false)]);
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn deleted_node_can_be_disconnected(pool: PgPool) {
    let fixture: Fixture = Fixture::new(pool).await;
    fixture.connect(None).await.unwrap();
    sqlx::query("UPDATE nodes SET deleted_at = now() WHERE id = $1")
        .bind(fixture.ends[1])
        .execute(&fixture.pool)
        .await
        .unwrap();

    fixture.disconnect().await.unwrap();

    assert_eq!(fixture.stored().await, [(None, true)]);
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn cancelled_disconnection_keeps_the_connection(pool: PgPool) {
    let fixture: Fixture = Fixture::new(pool).await;
    fixture.connect(None).await.unwrap();

    let cancelled: Result<(), Error> = fixture
        .service
        .disconnect(fixture.key.clone(), || -> bool { true })
        .await;

    assert!(matches!(cancelled, Err(Error::Cancelled)));
    assert_eq!(fixture.stored().await, [(None, false)]);
}

/// Waits until this many sessions of the test database wait for a lock, or `task` ends.
async fn wait_for_blocked<T>(pool: &PgPool, sessions: i64, task: &JoinHandle<T>) {
    let mut blocked: i64 = 0;
    while blocked < sessions && !task.is_finished() {
        blocked = sqlx::query_scalar(
            "SELECT count(*) FROM pg_stat_activity \
             WHERE datname = current_database() AND wait_event_type = 'Lock'",
        )
        .fetch_one(pool)
        .await
        .unwrap();
        tokio::time::sleep(LOCK_POLL_INTERVAL).await;
    }
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn connect_racing_a_disconnect_keeps_the_note(pool: PgPool) {
    let fixture: Fixture = Fixture::new(pool).await;
    fixture.connect(Some("why")).await.unwrap();
    // Holding the connection's row stops `disconnect` halfway through.
    let mut blocker: Transaction<Postgres> = fixture.pool.begin().await.unwrap();
    sqlx::query("SELECT 1 FROM edges FOR UPDATE")
        .execute(&mut *blocker)
        .await
        .unwrap();
    let disconnecting: JoinHandle<Result<(), Error>> = fixture.spawn_disconnect();
    wait_for_blocked(&fixture.pool, DISCONNECT_BLOCKED, &disconnecting).await;
    let connecting: JoinHandle<Result<Option<String>, Error>> = fixture.spawn_connect();
    wait_for_blocked(&fixture.pool, BOTH_BLOCKED, &connecting).await;

    blocker.rollback().await.unwrap();

    disconnecting.await.unwrap().unwrap();
    let note: Option<String> = connecting.await.unwrap().unwrap();
    assert_eq!(note.as_deref(), Some("why"));
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn revival_follows_the_order_of_disconnections(pool: PgPool) {
    let fixture: Fixture = Fixture::new(pool).await;
    fixture.connect(Some("old")).await.unwrap();
    // Holding the ends makes `disconnect` start before "old" is disconnected.
    let mut blocker: Transaction<Postgres> = fixture.pool.begin().await.unwrap();
    sqlx::query("SELECT 1 FROM nodes FOR UPDATE")
        .execute(&mut *blocker)
        .await
        .unwrap();
    let disconnecting: JoinHandle<Result<(), Error>> = fixture.spawn_disconnect();
    wait_for_blocked(&fixture.pool, DISCONNECT_BLOCKED, &disconnecting).await;
    sqlx::query("UPDATE edges SET deleted_at = clock_timestamp()")
        .execute(&mut *blocker)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO edges (source_id, target_id, relation, note) \
         SELECT source_id, target_id, relation, 'new' FROM edges",
    )
    .execute(&mut *blocker)
    .await
    .unwrap();
    blocker.commit().await.unwrap();
    disconnecting.await.unwrap().unwrap();

    let note: Option<String> = fixture.connect(None).await.unwrap();

    assert_eq!(note.as_deref(), Some("new"));
}
