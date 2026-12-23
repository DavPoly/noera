//! Search quality with the real model. Run with `cargo test -- --ignored`.

// A failed expectation is how a test fails.
#![allow(clippy::unwrap_used)]

use std::sync::Arc;

use noera::common::config::Config;
use noera::common::errors::EmbeddingError;
use noera::graph::node_constants::{MAX_BODY_CHARS, MAX_TITLE_CHARS};
use noera::graph::node_model::NewNode;
use noera::graph::node_service::NodeService;
use noera::retrieval::embedding::embedder::Embedder;
use noera::retrieval::embedding::gemma_embedder::GemmaEmbedder;
use noera::retrieval::search::search_model::SearchRequest;
use noera::retrieval::search::search_service::SearchService;
use sqlx::PgPool;

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
#[ignore = "downloads and runs the 1.5 GB model"]
async fn question_about_heating_finds_the_boiler_note(pool: PgPool) {
    Config::from_env().unwrap().enter_model_cache_dir().unwrap();
    let embedder = Arc::new(GemmaEmbedder::default());
    let nodes = NodeService::new(pool.clone(), embedder.clone());
    for (title, body) in [
        ("Groceries", "Buy oat milk, coffee beans and a new sponge"),
        ("Home", "The boiler was serviced in March"),
        (
            "Bike",
            "The bike needs a new rear brake pad before the trip",
        ),
        ("Baking", "Grandma's lemon cake uses three eggs"),
        ("Health", "Book the dentist for a cleaning next month"),
    ] {
        let node = NewNode::new("note".to_owned(), title.to_owned(), body.to_owned()).unwrap();
        nodes.create(node, || false).await.unwrap();
    }
    let request = SearchRequest::new("When was the heating last checked?".to_owned(), 5).unwrap();

    let hits = SearchService::new(pool, embedder)
        .search(request)
        .await
        .unwrap();

    for hit in &hits {
        eprintln!("{:.4} {}", hit.score, hit.title);
    }
    assert_eq!(hits[0].title, "Home");
}

#[test]
#[ignore = "downloads and runs the 1.5 GB model"]
fn longest_note_is_embedded_and_text_over_the_token_limit_is_rejected() {
    Config::from_env().unwrap().enter_model_cache_dir().unwrap();
    let embedder = GemmaEmbedder::default();
    // Digits take a token each; unassigned characters take several.
    let title = "7".repeat(MAX_TITLE_CHARS);
    let digits = "7391804265".repeat(MAX_BODY_CHARS / 10);
    let rare = "\u{10FFFD}".repeat(MAX_BODY_CHARS);

    assert!(embedder.embed_document(&title, &digits).is_ok());
    for result in [
        embedder.embed_document("a", &rare),
        embedder.embed_query(&rare),
    ] {
        assert!(matches!(result, Err(EmbeddingError::TooLong { .. })));
    }
}
