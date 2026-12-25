//! Search quality with the real model. Run with `cargo test -- --ignored`.

// A failed expectation is how a test fails.
#![allow(clippy::unwrap_used)]

use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::Arc;

use noera::common::config::Config;
use noera::common::errors::EmbeddingError;
use noera::graph::node_constants::{MAX_BODY_CHARS, MAX_TITLE_CHARS};
use noera::graph::node_model::NewNode;
use noera::graph::node_service::NodeService;
use noera::retrieval::embedding::embedder::Embedder;
use noera::retrieval::embedding::gemma_embedder::GemmaEmbedder;
use noera::retrieval::search::search_model::{SearchHit, SearchRequest};
use noera::retrieval::search::search_service::SearchService;
use sqlx::PgPool;

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
#[ignore = "downloads and runs the 1.5 GB model"]
async fn question_about_heating_finds_the_boiler_note(pool: PgPool) {
    Config::from_env().unwrap().enter_model_cache_dir().unwrap();
    let embedder: Arc<GemmaEmbedder> = Arc::new(GemmaEmbedder::default());
    let nodes: NodeService = NodeService::new(pool.clone(), embedder.clone());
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
        let node: NewNode =
            NewNode::new("note".to_owned(), title.to_owned(), body.to_owned()).unwrap();
        nodes.create(node, || -> bool { false }).await.unwrap();
    }
    let request: SearchRequest =
        SearchRequest::new("When was the heating last checked?".to_owned(), 5).unwrap();

    let hits: Vec<SearchHit> = SearchService::new(pool, embedder)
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
    let embedder: GemmaEmbedder = GemmaEmbedder::default();
    // Digits take a token each; unassigned characters take several.
    let title: String = "7".repeat(MAX_TITLE_CHARS);
    let digits: String = "7391804265".repeat(MAX_BODY_CHARS / 10);
    let rare: String = "\u{10FFFD}".repeat(MAX_BODY_CHARS);

    assert!(embedder.embed_document(&title, &digits).is_ok());
    for result in [
        embedder.embed_document("a", &rare),
        embedder.embed_query(&rare),
    ] {
        assert!(matches!(result, Err(EmbeddingError::TooLong { .. })));
    }
}

#[sqlx::test(migrator = "noera::common::database::MIGRATOR")]
#[ignore = "downloads and runs the 1.5 GB model"]
async fn setup_fails_when_the_model_cannot_embed_a_query(pool: PgPool) {
    let cache: PathBuf = copy_model_cache_without_prompts();
    let database: String = sqlx::query_scalar("SELECT current_database()")
        .fetch_one(&pool)
        .await
        .unwrap();
    let url: String = std::env::var("DATABASE_URL").unwrap();
    let (server, _): (&str, &str) = url.rsplit_once('/').unwrap();

    let output: Output = Command::new(env!("CARGO_BIN_EXE_noera"))
        .arg("setup")
        .env("DATABASE_URL", format!("{server}/{database}"))
        .env("HF_HOME", &cache)
        // Nothing answers here, so the missing file cannot be downloaded.
        .env("HF_ENDPOINT", "http://127.0.0.1:1")
        .output()
        .unwrap();

    std::fs::remove_dir_all(&cache).unwrap();
    let stderr: Cow<str> = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success(), "{stderr}");
    assert!(stderr.contains("SearchQuery"), "{stderr}");
}

/// A cache beside the real one with every model file but the one that defines the prompts.
fn copy_model_cache_without_prompts() -> PathBuf {
    Config::from_env().unwrap().enter_model_cache_dir().unwrap();
    let root: PathBuf = std::env::var_os("HF_HOME").map_or_else(
        || -> PathBuf { fastembed::get_cache_dir().into() },
        PathBuf::from,
    );
    let root: PathBuf = std::fs::canonicalize(root).unwrap();
    // Beside the real cache, so that the large files can be hard linked.
    let cache: PathBuf = root.join(format!("noera-no-prompts-{}", std::process::id()));
    let repository: &str = "models--google--embeddinggemma-2";
    let source: PathBuf = root.join(repository);
    let revision: String = std::fs::read_to_string(source.join("refs/main")).unwrap();
    let target: PathBuf = cache.join(repository);
    std::fs::create_dir_all(target.join("refs")).unwrap();
    std::fs::write(target.join("refs/main"), &revision).unwrap();
    let snapshot: PathBuf = Path::new("snapshots").join(revision.trim());
    std::fs::create_dir_all(target.join(&snapshot)).unwrap();
    for file in ["config.json", "tokenizer.json", "model.safetensors"] {
        let original: PathBuf = std::fs::canonicalize(source.join(&snapshot).join(file)).unwrap();
        std::fs::hard_link(original, target.join(&snapshot).join(file)).unwrap();
    }
    cache
}
