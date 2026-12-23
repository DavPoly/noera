//! Saving and reading nodes against a real Postgres.

// A failed expectation is how a test fails.
#![allow(clippy::unwrap_used)]

mod support;

use std::sync::Arc;

use noera::common::errors::{EmbeddingError, Error, describe_database_error};
use noera::graph::node_model::{NewNode, Node};
use noera::graph::node_service::NodeService;
use noera::retrieval::embedding::embedder::Embedder;
use sqlx::PgPool;
use support::WordEmbedder;
use uuid::Uuid;

/// Returns what it is given for every document.
struct FixedEmbedder(Result<Vec<f32>, &'static str>);

impl Embedder for FixedEmbedder {
    fn model_name(&self) -> &'static str {
        "fixed-test-model"
    }

    fn embed_document(&self, _title: &str, _body: &str) -> Result<Vec<f32>, EmbeddingError> {
        self.0
            .clone()
            .map_err(|reason| EmbeddingError::Model(reason.to_owned()))
    }

    fn embed_query(&self, _query: &str) -> Result<Vec<f32>, EmbeddingError> {
        self.embed_document("", "")
    }
}

async fn save(pool: &PgPool, title: &str, body: &str) -> Node {
    let node = NewNode::new("note".to_owned(), title.to_owned(), body.to_owned()).unwrap();
    NodeService::new(pool.clone(), Arc::new(WordEmbedder))
        .create(node, || false)
        .await
        .unwrap()
}

async fn row_count(pool: &PgPool) -> i64 {
    sqlx::query_scalar("SELECT (SELECT count(*) FROM nodes) + (SELECT count(*) FROM chunks)")
        .fetch_one(pool)
        .await
        .unwrap()
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn saved_node_is_read_back_whole(pool: PgPool) {
    let saved = save(&pool, "Boiler", "Serviced in March").await;

    let read = NodeService::new(pool, Arc::new(WordEmbedder))
        .get(saved.id)
        .await
        .unwrap();

    assert_eq!(
        (
            read.node_type.as_str(),
            read.title.as_str(),
            read.body.as_str(),
            read.revision
        ),
        ("note", "Boiler", "Serviced in March", 1)
    );
    assert_eq!(read.deleted_at, None);
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn unknown_id_is_not_found(pool: PgPool) {
    let result = NodeService::new(pool, Arc::new(WordEmbedder))
        .get(Uuid::nil())
        .await;

    assert!(matches!(result, Err(Error::NodeNotFound)));
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn unknown_type_saves_nothing(pool: PgPool) {
    let node = NewNode::new("recipe".to_owned(), "Cake".to_owned(), String::new()).unwrap();

    let result = NodeService::new(pool.clone(), Arc::new(WordEmbedder))
        .create(node, || false)
        .await;

    assert!(matches!(result, Err(Error::UnknownNodeType { known }) if known == "note"));
    assert_eq!(row_count(&pool).await, 0);
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn failed_embedding_saves_nothing(pool: PgPool) {
    let node = NewNode::new("note".to_owned(), "Cake".to_owned(), String::new()).unwrap();
    let service = NodeService::new(pool.clone(), Arc::new(FixedEmbedder(Err("no model"))));

    let result = service.create(node, || false).await;

    assert!(matches!(result, Err(Error::Embedding(_))));
    assert_eq!(row_count(&pool).await, 0);
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn failed_passage_insert_rolls_back_the_node(pool: PgPool) {
    let node = NewNode::new("note".to_owned(), "Cake".to_owned(), String::new()).unwrap();
    // The column only takes vectors of 768 numbers.
    let service = NodeService::new(pool.clone(), Arc::new(FixedEmbedder(Ok(vec![1.0]))));

    let result = service.create(node, || false).await;

    assert!(matches!(result, Err(Error::Database(_))));
    assert_eq!(row_count(&pool).await, 0);
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn database_error_description_leaves_out_stored_text(pool: PgPool) {
    // Postgres quotes the value it rejects in its message.
    let error = sqlx::query("SELECT CAST($1 AS uuid)")
        .bind("private-content")
        .execute(&pool)
        .await
        .unwrap_err();

    assert!(error.to_string().contains("private-content"));
    assert_eq!(describe_database_error(&error), "SQLSTATE 22P02");
}
