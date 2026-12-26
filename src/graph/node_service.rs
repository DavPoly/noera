//! Saving and reading nodes.

use std::sync::Arc;

use pgvector::Vector;
use sqlx::{PgPool, Postgres, Transaction};
use uuid::Uuid;

use super::node_gateway::{self, NewChunk};
use super::node_model::{ListRequest, NewNode, Node, NodeList, NodeSummary};
use super::node_types::type_gateway;
use super::node_types::type_model::NodeType;
use crate::common::errors::{EmbeddingError, Error};
use crate::retrieval::embedding::embedder::{Embedder, run_blocking};

/// Vector of a whole node, which is its one passage.
pub(super) async fn embed_document(
    embedder: &Arc<dyn Embedder>,
    title: String,
    body: String,
) -> Result<Vector, Error> {
    let embedding: Vec<f32> = run_blocking(
        embedder,
        move |model: &dyn Embedder| -> Result<Vec<f32>, EmbeddingError> {
            model.embed_document(&title, &body)
        },
    )
    .await?;
    Ok(Vector::from(embedding))
}

/// Operations on nodes.
#[derive(Clone)]
pub struct NodeService {
    pool: PgPool,
    embedder: Arc<dyn Embedder>,
}

impl NodeService {
    /// Creates the service over a database and an embedding model.
    #[must_use]
    pub fn new(pool: PgPool, embedder: Arc<dyn Embedder>) -> Self {
        Self { pool, embedder }
    }

    /// Embeds a node, then saves the node and its passage in one transaction.
    ///
    /// Nothing is saved when the embedding fails, or when `is_cancelled` says after the
    /// writes that the caller gave up. The whole body is one passage.
    ///
    /// # Errors
    ///
    /// Returns [`Error::UnknownNodeType`], [`Error::Embedding`], [`Error::Cancelled`] or
    /// [`Error::Database`].
    pub async fn create(
        &self,
        node: NewNode,
        is_cancelled: impl Fn() -> bool + Send,
    ) -> Result<Node, Error> {
        self.check_type(node.node_type()).await?;
        let (title, body): (String, String) = (node.title().to_owned(), node.body().to_owned());
        let embedding: Vector = embed_document(&self.embedder, title, body).await?;

        let mut transaction: Transaction<Postgres> = self.pool.begin().await?;
        let saved: Node = node_gateway::insert_node(&mut transaction, &node).await?;
        let chunk: NewChunk = NewChunk {
            node_id: saved.id,
            ordinal: 0,
            content: node.body(),
            embedding,
            model: self.embedder.model_name(),
        };
        node_gateway::insert_chunk(&mut transaction, chunk).await?;
        if is_cancelled() {
            // Dropping the transaction rolls it back.
            return Err(Error::Cancelled);
        }
        transaction.commit().await?;
        Ok(saved)
    }

    /// Reads a whole node. A deleted node is returned with `deleted_at` set.
    ///
    /// # Errors
    ///
    /// Returns [`Error::NodeNotFound`] or [`Error::Database`].
    pub async fn get(&self, id: Uuid) -> Result<Node, Error> {
        node_gateway::find_node(&self.pool, id)
            .await?
            .ok_or(Error::NodeNotFound)
    }

    /// The newest live or deleted nodes up to the cap, latest change first, and the count
    /// of all that match, both as of the same moment.
    ///
    /// # Errors
    ///
    /// Returns [`Error::UnknownNodeType`] or [`Error::Database`].
    pub async fn list(&self, request: ListRequest) -> Result<NodeList, Error> {
        if let Some(node_type) = request.node_type() {
            self.check_type(node_type).await?;
        }
        let mut snapshot: Transaction<'static, Postgres> =
            node_gateway::begin_snapshot(&self.pool).await?;
        let nodes: Vec<NodeSummary> = node_gateway::list_nodes(&mut snapshot, &request).await?;
        let total: i64 = node_gateway::count_nodes(&mut snapshot, &request).await?;
        snapshot.commit().await?;
        Ok(NodeList { nodes, total })
    }

    async fn check_type(&self, node_type: &str) -> Result<(), Error> {
        let known: Vec<NodeType> = type_gateway::list_types(&self.pool).await?;
        if known
            .iter()
            .any(|known_type: &NodeType| -> bool { known_type.name == node_type })
        {
            return Ok(());
        }
        let names: Vec<String> = known
            .into_iter()
            .map(|known_type: NodeType| -> String { known_type.name })
            .collect();
        Err(Error::UnknownNodeType {
            known: names.join(", "),
        })
    }
}
