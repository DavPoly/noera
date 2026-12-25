//! Connecting nodes against a real Postgres.

// A failed expectation is how a test fails.
#![allow(clippy::unwrap_used)]

use noera::common::errors::Error;
use noera::graph::edges::edge_model::{ConnectionKey, Note};
use noera::graph::edges::edge_service::EdgeService;
use sqlx::PgPool;
use uuid::Uuid;

const RELATION: &str = "cites";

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

    /// Note and whether it is disconnected, of every stored connection, oldest first.
    async fn stored(&self) -> Vec<(Option<String>, bool)> {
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
