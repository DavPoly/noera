//! Updating nodes.

use std::sync::Arc;

use sqlx::PgPool;

use super::version_gateway;
use super::version_model::{NodeEdit, Target};
use crate::common::errors::Error;
use crate::graph::node_gateway::{self, NewChunk};
use crate::graph::node_model::Node;
use crate::graph::node_service::embed_document;
use crate::retrieval::embedding::embedder::Embedder;

/// Changes to existing nodes.
///
/// Every change names the revision it was made from and keeps the version it replaces.
/// Nothing is saved when it fails, or when `is_cancelled` says after the writes that the
/// caller gave up.
#[derive(Clone)]
pub struct VersionService {
    pool: PgPool,
    embedder: Arc<dyn Embedder>,
}

impl VersionService {
    /// Creates the service over a database and an embedding model.
    #[must_use]
    pub fn new(pool: PgPool, embedder: Arc<dyn Embedder>) -> Self {
        Self { pool, embedder }
    }

    /// Replaces the title, the body or both, and the passages with them.
    ///
    /// # Errors
    ///
    /// Returns [`Error::NodeNotFound`], [`Error::RevisionConflict`], [`Error::Embedding`],
    /// [`Error::Cancelled`] or [`Error::Database`].
    pub async fn update(
        &self,
        target: Target,
        edit: NodeEdit,
        is_cancelled: impl Fn() -> bool + Send,
    ) -> Result<Node, Error> {
        let current = self.current_node(target).await?;
        let (title, body) = edit.apply(current.title, current.body);
        self.rewrite(target, (title, body), is_cancelled).await
    }

    /// The node, provided it can be rewritten; refuses early, before any embedding.
    async fn current_node(&self, target: Target) -> Result<Node, Error> {
        let node = node_gateway::find_node(&self.pool, target.id)
            .await?
            .ok_or(Error::NodeNotFound)?;
        check_revision(&node, target.expected_revision)?;
        Ok(node)
    }

    /// Saves the new text in one transaction. The revision is checked again under a row
    /// lock, so a change that landed while this one was being embedded is seen.
    async fn rewrite(
        &self,
        target: Target,
        (title, body): (String, String),
        is_cancelled: impl Fn() -> bool + Send,
    ) -> Result<Node, Error> {
        let embedding = embed_document(&self.embedder, title.clone(), body.clone()).await?;

        let mut transaction = self.pool.begin().await?;
        let current = version_gateway::lock_node(&mut transaction, target.id)
            .await?
            .ok_or(Error::NodeNotFound)?;
        check_revision(&current, target.expected_revision)?;
        version_gateway::archive_node(&mut transaction, target.id).await?;
        let saved =
            version_gateway::rewrite_node(&mut transaction, target.id, &title, &body).await?;
        node_gateway::delete_chunks(&mut transaction, target.id).await?;
        let chunk = NewChunk {
            node_id: target.id,
            ordinal: 0,
            content: &body,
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
}

fn check_revision(node: &Node, expected_revision: i32) -> Result<(), Error> {
    if node.revision != expected_revision {
        return Err(Error::RevisionConflict {
            current: node.revision,
        });
    }
    Ok(())
}
