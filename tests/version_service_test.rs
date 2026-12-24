//! Failures of changes, and upgrading a database that already holds notes.

// A failed expectation is how a test fails.
#![allow(clippy::unwrap_used)]

mod support;

use std::sync::{Arc, Barrier};

use noera::common::database::MIGRATOR;
use noera::common::errors::{EmbeddingError, Error};
use noera::graph::node_model::{NewNode, Node};
use noera::graph::node_service::NodeService;
use noera::graph::versioning::version_gateway;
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
    let target = first_revision(&node);

    let updated = service.update(target, new_body(), || true).await;
    let deleted = service.delete(target, || true).await;

    assert!(matches!(updated, Err(Error::Cancelled)));
    assert!(matches!(deleted, Err(Error::Cancelled)));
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
async fn snapshot_does_not_see_a_later_change(pool: PgPool) {
    let node = save(&pool).await;
    let service = VersionService::new(pool.clone(), Arc::new(WordEmbedder));
    let mut snapshot = version_gateway::begin_snapshot(&pool).await.unwrap();
    let listed = version_gateway::list_versions(&mut snapshot, node.id, 2)
        .await
        .unwrap();

    service
        .update(first_revision(&node), new_body(), || false)
        .await
        .unwrap();

    let later = version_gateway::find_version(&mut *snapshot, node.id, 2)
        .await
        .unwrap();
    assert_eq!(listed.len(), 1);
    assert!(later.is_none());
}

#[sqlx::test(migrations = false)]
async fn notes_saved_before_the_upgrade_can_be_changed(pool: PgPool) {
    MIGRATOR.run_to(1, &pool).await.unwrap();
    let node = save(&pool).await;

    MIGRATOR.run(&pool).await.unwrap();

    let service = VersionService::new(pool, Arc::new(WordEmbedder));
    service
        .update(first_revision(&node), new_body(), || false)
        .await
        .unwrap();
    let history = service.history(node.id, Some(1)).await.unwrap();
    assert_eq!(history.current_revision, 2);
    assert_eq!(history.version.unwrap().body, "Lemon");
}
