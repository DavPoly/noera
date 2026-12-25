//! Updating and reverting nodes, and reading their history.

use std::sync::Arc;

use pgvector::Vector;
use sqlx::{PgPool, Postgres, Transaction};
use uuid::Uuid;

use super::version_constants::MAX_HISTORY_VERSIONS;
use super::version_gateway;
use super::version_model::{History, NodeEdit, Target, Version, VersionSummary};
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
        let current: Node = self.current_node(target).await?;
        let (title, body): (String, String) = edit.apply(current.title, current.body);
        self.rewrite(target, (title, body), is_cancelled).await
    }

    /// Saves the title and body of an earlier revision as a new one.
    ///
    /// # Errors
    ///
    /// Returns [`Error::RevisionNotFound`] when the node had no such earlier revision,
    /// and otherwise what [`Self::update`] returns.
    pub async fn revert(
        &self,
        target: Target,
        revision: i32,
        is_cancelled: impl Fn() -> bool + Send,
    ) -> Result<Node, Error> {
        self.current_node(target).await?;
        if revision >= target.expected_revision {
            return Err(Error::RevisionNotFound);
        }
        let earlier: Version = version_gateway::find_version(&self.pool, target.id, revision)
            .await?
            .ok_or(Error::RevisionNotFound)?;
        self.rewrite(target, (earlier.summary.title, earlier.body), is_cancelled)
            .await
    }

    /// The versions of a node, with the body of `revision` when named, both as of the
    /// same moment.
    ///
    /// # Errors
    ///
    /// Returns [`Error::NodeNotFound`], [`Error::RevisionNotFound`] or
    /// [`Error::Database`].
    pub async fn history(&self, id: Uuid, revision: Option<i32>) -> Result<History, Error> {
        let mut snapshot: Transaction<'static, Postgres> =
            version_gateway::begin_snapshot(&self.pool).await?;
        let versions: Vec<VersionSummary> =
            version_gateway::list_versions(&mut snapshot, id, MAX_HISTORY_VERSIONS).await?;
        let current_revision: i32 = versions.first().ok_or(Error::NodeNotFound)?.revision;
        let version: Option<Version> = match revision {
            Some(revision) => Some(
                version_gateway::find_version(&mut *snapshot, id, revision)
                    .await?
                    .ok_or(Error::RevisionNotFound)?,
            ),
            None => None,
        };
        snapshot.commit().await?;
        Ok(History {
            current_revision,
            versions,
            version,
        })
    }

    /// The node, provided it can be rewritten; refuses early, before any embedding.
    async fn current_node(&self, target: Target) -> Result<Node, Error> {
        let node: Node = node_gateway::find_node(&self.pool, target.id)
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
        let embedding: Vector = embed_document(&self.embedder, title.clone(), body.clone()).await?;

        let mut transaction: Transaction<Postgres> = self.pool.begin().await?;
        let current: Node = version_gateway::lock_node(&mut transaction, target.id)
            .await?
            .ok_or(Error::NodeNotFound)?;
        check_revision(&current, target.expected_revision)?;
        version_gateway::archive_node(&mut transaction, target.id).await?;
        let saved: Node =
            version_gateway::rewrite_node(&mut transaction, target.id, &title, &body).await?;
        node_gateway::delete_chunks(&mut transaction, target.id).await?;
        let chunk: NewChunk = NewChunk {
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
