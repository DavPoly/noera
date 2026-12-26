//! Saving, reading and searching nodes against a real Postgres.

// A failed expectation is how a test fails.
#![allow(clippy::unwrap_used)]

mod support;

use std::sync::Arc;

use noera::common::errors::{EmbeddingError, Error, describe_database_error};
use noera::graph::node_model::{ListRequest, NewNode, Node, NodeList};
use noera::graph::node_service::NodeService;
use noera::graph::node_types::type_model::NewNodeType;
use noera::graph::node_types::type_service::TypeService;
use noera::retrieval::embedding::embedder::Embedder;
use noera::retrieval::search::search_model::{SearchHit, SearchRequest};
use noera::retrieval::search::search_service::SearchService;
use sqlx::pool::PoolConnectionMetadata;
use sqlx::postgres::PgPoolOptions;
use sqlx::{PgConnection, PgPool};
use std::future::Future;
use std::pin::Pin;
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
            .map_err(|reason: &str| -> EmbeddingError { EmbeddingError::Model(reason.to_owned()) })
    }

    fn embed_query(&self, _query: &str) -> Result<Vec<f32>, EmbeddingError> {
        self.embed_document("", "")
    }
}

async fn save(pool: &PgPool, title: &str, body: &str) -> Node {
    let node: NewNode = NewNode::new("note".to_owned(), title.to_owned(), body.to_owned()).unwrap();
    NodeService::new(pool.clone(), Arc::new(WordEmbedder))
        .create(node, || -> bool { false })
        .await
        .unwrap()
}

async fn search(pool: &PgPool, query: &str, limit: u32) -> Vec<SearchHit> {
    let request: SearchRequest = SearchRequest::new(query.to_owned(), limit).unwrap();
    SearchService::new(pool.clone(), Arc::new(WordEmbedder))
        .search(request)
        .await
        .unwrap()
}

async fn row_count(pool: &PgPool) -> i64 {
    sqlx::query_scalar("SELECT (SELECT count(*) FROM nodes) + (SELECT count(*) FROM chunks)")
        .fetch_one(pool)
        .await
        .unwrap()
}

/// A pool to the same database whose queries use an index whenever one fits.
async fn prefer_index_scans(pool: &PgPool) -> PgPool {
    PgPoolOptions::new()
        .after_connect(
            |connection: &mut PgConnection,
             _: PoolConnectionMetadata|
             -> Pin<Box<dyn Future<Output = Result<(), sqlx::Error>> + Send + '_>> {
                Box::pin(async move {
                    sqlx::raw_sql("SET enable_seqscan = off; SET enable_sort = off")
                        .execute(connection)
                        .await?;
                    Ok(())
                })
            },
        )
        .connect_with(pool.connect_options().as_ref().clone())
        .await
        .unwrap()
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn saved_node_is_read_back_whole(pool: PgPool) {
    let saved: Node = save(&pool, "Boiler", "Serviced in March").await;

    let read: Node = NodeService::new(pool, Arc::new(WordEmbedder))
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
    let result: Result<Node, Error> = NodeService::new(pool, Arc::new(WordEmbedder))
        .get(Uuid::nil())
        .await;

    assert!(matches!(result, Err(Error::NodeNotFound)));
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn node_is_saved_and_listed_under_a_defined_type(pool: PgPool) {
    let recipe: NewNodeType = NewNodeType::new("recipe", "Dishes").unwrap();
    TypeService::new(pool.clone())
        .define(recipe, || -> bool { false })
        .await
        .unwrap();
    let nodes: NodeService = NodeService::new(pool, Arc::new(WordEmbedder));
    let cake: NewNode =
        NewNode::new("recipe".to_owned(), "Cake".to_owned(), "Lemon".to_owned()).unwrap();

    let saved: Node = nodes.create(cake, || -> bool { false }).await.unwrap();
    let request: ListRequest = ListRequest::new(Some("recipe".to_owned()), false).unwrap();
    let listed: NodeList = nodes.list(request).await.unwrap();

    assert_eq!(listed.total, 1);
    assert_eq!(listed.nodes[0].id, saved.id);
    assert_eq!(listed.nodes[0].node_type, "recipe");
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn unknown_type_saves_nothing(pool: PgPool) {
    let node: NewNode =
        NewNode::new("recipe".to_owned(), "Cake".to_owned(), String::new()).unwrap();

    let result: Result<Node, Error> = NodeService::new(pool.clone(), Arc::new(WordEmbedder))
        .create(node, || -> bool { false })
        .await;

    assert!(matches!(result, Err(Error::UnknownNodeType { known }) if known == "note"));
    assert_eq!(row_count(&pool).await, 0);
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn failed_embedding_saves_nothing(pool: PgPool) {
    let node: NewNode = NewNode::new("note".to_owned(), "Cake".to_owned(), String::new()).unwrap();
    let service: NodeService =
        NodeService::new(pool.clone(), Arc::new(FixedEmbedder(Err("no model"))));

    let result: Result<Node, Error> = service.create(node, || -> bool { false }).await;

    assert!(matches!(result, Err(Error::Embedding(_))));
    assert_eq!(row_count(&pool).await, 0);
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn failed_passage_insert_rolls_back_the_node(pool: PgPool) {
    let node: NewNode = NewNode::new("note".to_owned(), "Cake".to_owned(), String::new()).unwrap();
    // The column only takes vectors of 768 numbers.
    let service: NodeService =
        NodeService::new(pool.clone(), Arc::new(FixedEmbedder(Ok(vec![1.0]))));

    let result: Result<Node, Error> = service.create(node, || -> bool { false }).await;

    assert!(matches!(result, Err(Error::Database(_))));
    assert_eq!(row_count(&pool).await, 0);
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn search_ranks_the_closest_passage_first_up_to_the_limit(pool: PgPool) {
    save(&pool, "Cake", "Lemon cake needs three eggs").await;
    let boiler: Node = save(&pool, "Boiler", "The boiler was serviced").await;
    save(&pool, "Bike", "New brake pad before the trip").await;

    let hits: Vec<SearchHit> = search(&pool, "boiler serviced", 2).await;

    assert_eq!(hits.len(), 2);
    assert_eq!(
        (hits[0].node_id, hits[0].passage.as_str()),
        (boiler.id, boiler.body.as_str())
    );
    assert!(hits[0].score > hits[1].score);
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn search_of_an_empty_graph_finds_nothing(pool: PgPool) {
    assert!(search(&pool, "anything", 5).await.is_empty());
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn search_skips_deleted_nodes(pool: PgPool) {
    let saved: Node = save(&pool, "Boiler", "Serviced").await;
    sqlx::query("UPDATE nodes SET deleted_at = now() WHERE id = $1")
        .bind(saved.id)
        .execute(&pool)
        .await
        .unwrap();

    assert!(search(&pool, "boiler", 5).await.is_empty());
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn search_skips_vectors_of_another_model(pool: PgPool) {
    save(&pool, "Boiler", "Serviced").await;
    sqlx::query("UPDATE chunks SET model = 'older-model'")
        .execute(&pool)
        .await
        .unwrap();

    assert!(search(&pool, "boiler", 5).await.is_empty());
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn search_finds_a_live_node_behind_many_closer_filtered_ones(pool: PgPool) {
    // More filtered rows than an approximate index returns candidates.
    const FILTERED: usize = 300;
    for number in 0..FILTERED {
        // Distinct vectors, as an index merges equal ones.
        save(&pool, "Boiler", &format!("boiler boiler number{number}")).await;
    }
    sqlx::query("UPDATE nodes SET deleted_at = now()")
        .execute(&pool)
        .await
        .unwrap();
    let live: Node = save(&pool, "Cake", "Lemon cake needs eggs, unlike a boiler").await;
    // A table this small is otherwise scanned whole, which would hide an index.
    let index_first: PgPool = prefer_index_scans(&pool).await;

    let hits: Vec<SearchHit> = search(&index_first, "boiler", 5).await;

    assert_eq!(
        hits.iter()
            .map(|hit: &SearchHit| -> Uuid { hit.node_id })
            .collect::<Vec<Uuid>>(),
        [live.id]
    );
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
async fn database_error_description_leaves_out_stored_text(pool: PgPool) {
    // Postgres quotes the value it rejects in its message.
    let error: sqlx::Error = sqlx::query("SELECT CAST($1 AS uuid)")
        .bind("private-content")
        .execute(&pool)
        .await
        .unwrap_err();

    assert!(error.to_string().contains("private-content"));
    assert_eq!(describe_database_error(&error), "SQLSTATE 22P02");
}
