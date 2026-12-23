//! Updating nodes: kept versions, failed changes and upgrading a database with notes.

// A failed expectation is how a test fails.
#![allow(clippy::unwrap_used)]

mod support;

use std::sync::{Arc, Barrier};

use noera::common::database::MIGRATOR;
use noera::common::errors::{EmbeddingError, Error};
use noera::graph::node_model::{NewNode, Node};
use noera::graph::node_service::NodeService;
use noera::graph::versioning::version_model::{NodeEdit, Target};
use noera::graph::versioning::version_service::VersionService;
use noera::retrieval::embedding::embedder::Embedder;
use sqlx::PgPool;
use support::WordEmbedder;

struct FailingEmbedder;

impl Embedder for FailingEmbedder {
    fn model_name(&self) -> &'static str {
        "failing-test-model"
    }

    fn embed_document(&self, _title: &str, _body: &str) -> Result<Vec<f32>, EmbeddingError> {
        Err(EmbeddingError::Model("no model".to_owned()))
    }

    fn embed_query(&self, _query: &str) -> Result<Vec<f32>, EmbeddingError> {
        self.embed_document("", "")
    }
}

/// Holds every caller until all of them are embedding, so their changes collide.
struct BarrierEmbedder(Barrier);

impl Embedder for BarrierEmbedder {
    fn model_name(&self) -> &'static str {
        "barrier-test-model"
    }

    fn embed_document(&self, title: &str, body: &str) -> Result<Vec<f32>, EmbeddingError> {
        self.0.wait();
        WordEmbedder.embed_document(title, body)
    }

    fn embed_query(&self, query: &str) -> Result<Vec<f32>, EmbeddingError> {
        WordEmbedder.embed_query(query)
    }
}

/// Stops its caller once when embedding starts and once more until it is released.
struct PausedEmbedder(Barrier);

impl Embedder for PausedEmbedder {
    fn model_name(&self) -> &'static str {
        "paused-test-model"
    }

    fn embed_document(&self, title: &str, body: &str) -> Result<Vec<f32>, EmbeddingError> {
        self.0.wait();
        self.0.wait();
        WordEmbedder.embed_document(title, body)
    }

    fn embed_query(&self, query: &str) -> Result<Vec<f32>, EmbeddingError> {
        WordEmbedder.embed_query(query)
    }
}

async fn meet(embedder: &Arc<PausedEmbedder>) {
    let embedder = Arc::clone(embedder);
    tokio::task::spawn_blocking(move || embedder.0.wait())
        .await
        .unwrap();
}

async fn kept_bodies(pool: &PgPool) -> Vec<String> {
    sqlx::query_scalar("SELECT body FROM node_versions ORDER BY revision")
        .fetch_all(pool)
        .await
        .unwrap()
}

async fn save(pool: &PgPool) -> Node {
    let node = NewNode::new("note".to_owned(), "Cake".to_owned(), "Lemon".to_owned()).unwrap();
    NodeService::new(pool.clone(), Arc::new(WordEmbedder))
        .create(node, || false)
        .await
        .unwrap()
}

fn first_revision(node: &Node) -> Target {
    Target {
        id: node.id,
        expected_revision: 1,
    }
}

fn new_body() -> NodeEdit {
    NodeEdit::new(None, Some("Apple".to_owned())).unwrap()
}

/// Everything a change could touch.
async fn stored(pool: &PgPool) -> (i32, String, bool, String, i64) {
    sqlx::query_as(
        "SELECT n.revision, n.body, n.deleted_at IS NOT NULL, c.content, \
         (SELECT count(*) FROM node_versions) FROM nodes n JOIN chunks c ON c.node_id = n.id",
    )
    .fetch_one(pool)
    .await
    .unwrap()
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn update_replaces_the_passage_and_keeps_the_old_version(pool: PgPool) {
    let node = save(&pool).await;
    let service = VersionService::new(pool.clone(), Arc::new(WordEmbedder));

    let updated = service
        .update(first_revision(&node), new_body(), || false)
        .await
        .unwrap();

    assert_eq!((updated.title.as_str(), updated.revision), ("Cake", 2));
    let apple = (2, "Apple".to_owned(), false, "Apple".to_owned(), 1);
    assert_eq!(stored(&pool).await, apple);
    assert_eq!(kept_bodies(&pool).await, ["Lemon"]);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn stale_revision_is_refused_and_changes_nothing(pool: PgPool) {
    let node = save(&pool).await;
    let before = stored(&pool).await;
    let service = VersionService::new(pool.clone(), Arc::new(WordEmbedder));
    let stale = Target {
        id: node.id,
        expected_revision: 2,
    };

    let result = service.update(stale, new_body(), || false).await;

    assert!(matches!(
        result,
        Err(Error::RevisionConflict { current: 1 })
    ));
    assert_eq!(stored(&pool).await, before);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn failed_embedding_saves_no_change(pool: PgPool) {
    let node = save(&pool).await;
    let before = stored(&pool).await;
    let service = VersionService::new(pool.clone(), Arc::new(FailingEmbedder));

    let result = service
        .update(first_revision(&node), new_body(), || false)
        .await;

    assert!(matches!(result, Err(Error::Embedding(_))));
    assert_eq!(stored(&pool).await, before);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn cancelled_changes_save_nothing(pool: PgPool) {
    let node = save(&pool).await;
    let before = stored(&pool).await;
    let service = VersionService::new(pool.clone(), Arc::new(WordEmbedder));

    let updated = service
        .update(first_revision(&node), new_body(), || true)
        .await;

    assert!(matches!(updated, Err(Error::Cancelled)));
    assert_eq!(stored(&pool).await, before);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn one_of_several_changes_from_the_same_revision_wins(pool: PgPool) {
    const CHANGES: usize = 4;
    let node = save(&pool).await;
    let embedder = Arc::new(BarrierEmbedder(Barrier::new(CHANGES)));
    let service = VersionService::new(pool.clone(), embedder);
    let target = first_revision(&node);

    let changes: Vec<_> = (0..CHANGES)
        .map(|_| {
            let service = service.clone();
            tokio::spawn(async move { service.update(target, new_body(), || false).await })
        })
        .collect();
    let mut saved = 0;
    let mut refused = 0;
    for change in changes {
        match change.await.unwrap() {
            Ok(_) => saved += 1,
            Err(Error::RevisionConflict { current: 2 }) => refused += 1,
            Err(_) => {}
        }
    }

    assert_eq!((saved, refused), (1, CHANGES - 1));
    let (revision, _, _, _, versions) = stored(&pool).await;
    assert_eq!((revision, versions), (2, 1));
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn change_that_lands_while_another_embeds_wins(pool: PgPool) {
    let node = save(&pool).await;
    let embedder = Arc::new(PausedEmbedder(Barrier::new(2)));
    let slow = VersionService::new(pool.clone(), embedder.clone());
    let quick = VersionService::new(pool.clone(), Arc::new(WordEmbedder));
    let target = first_revision(&node);
    let pending = tokio::spawn(async move { slow.update(target, new_body(), || false).await });
    meet(&embedder).await;

    let edit = NodeEdit::new(None, Some("Quick".to_owned())).unwrap();
    quick.update(target, edit, || false).await.unwrap();
    meet(&embedder).await;

    let result = pending.await.unwrap();
    assert!(matches!(
        result,
        Err(Error::RevisionConflict { current: 2 })
    ));
    let (revision, body, _, _, versions) = stored(&pool).await;
    assert_eq!((revision, body.as_str(), versions), (2, "Quick", 1));
}

#[sqlx::test(migrations = false)]
async fn notes_saved_before_the_upgrade_can_be_changed(pool: PgPool) {
    MIGRATOR.run_to(1, &pool).await.unwrap();
    let node = save(&pool).await;

    MIGRATOR.run(&pool).await.unwrap();

    let service = VersionService::new(pool.clone(), Arc::new(WordEmbedder));
    let updated = service
        .update(first_revision(&node), new_body(), || false)
        .await
        .unwrap();
    assert_eq!(updated.revision, 2);
    assert_eq!(kept_bodies(&pool).await, ["Lemon"]);
}
