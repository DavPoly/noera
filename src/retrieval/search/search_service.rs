//! Searching the knowledge graph.

use std::sync::Arc;

use pgvector::Vector;
use sqlx::PgPool;

use super::search_gateway;
use super::search_model::{SearchHit, SearchRequest};
use crate::common::errors::Error;
use crate::retrieval::embedding::embedder::{Embedder, run_blocking};

/// Search by meaning.
#[derive(Clone)]
pub struct SearchService {
    pool: PgPool,
    embedder: Arc<dyn Embedder>,
}

impl SearchService {
    /// Creates the service over a database and an embedding model.
    #[must_use]
    pub fn new(pool: PgPool, embedder: Arc<dyn Embedder>) -> Self {
        Self { pool, embedder }
    }

    /// Embeds the query and returns the closest passages, best first.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Embedding`] or [`Error::Database`].
    pub async fn search(&self, request: SearchRequest) -> Result<Vec<SearchHit>, Error> {
        let query = request.query().to_owned();
        let embedding =
            run_blocking(&self.embedder, move |model| model.embed_query(&query)).await?;
        let hits = search_gateway::nearest_passages(
            &self.pool,
            Vector::from(embedding),
            self.embedder.model_name(),
            request.limit(),
        )
        .await?;
        Ok(hits)
    }
}
