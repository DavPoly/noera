//! Updating, deleting, restoring and reverting nodes.

use std::sync::Arc;

use pgvector::Vector;
use sqlx::{PgConnection, PgPool, Postgres, Transaction};
use uuid::Uuid;

use super::version_constants::MAX_HISTORY_VERSIONS;
use super::version_gateway;
use super::version_model::{History, NodeEdit, Target, Version, VersionSummary};
use crate::common::errors::Error;
use crate::graph::node_gateway::{self, NewChunk};
use crate::graph::node_model::Node;
use crate::graph::node_service::embed_document;
use crate::retrieval::embedding::embedder::Embedder;

/// What one change does to a node.
enum Change {
    Rewrite {
        title: String,
        body: String,
        embedding: Vector,
    },
    Delete,
    Restore,
}

/// The state a node must be in for a change to apply to it.
#[derive(Clone, Copy)]
enum RequiredState {
    Live,
    Deleted,
}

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
    /// Returns [`Error::NodeNotFound`], [`Error::RevisionConflict`],
    /// [`Error::NodeDeleted`], [`Error::Embedding`], [`Error::Cancelled`] or
    /// [`Error::Database`].
    pub async fn update(
        &self,
        target: Target,
        edit: NodeEdit,
        is_cancelled: impl Fn() -> bool + Send,
    ) -> Result<Node, Error> {
        let current: Node = self.live_node(target).await?;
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
        self.live_node(target).await?;
        if revision >= target.expected_revision {
            return Err(Error::RevisionNotFound);
        }
        let earlier: Version = version_gateway::find_version(&self.pool, target.id, revision)
            .await?
            .ok_or(Error::RevisionNotFound)?;
        self.rewrite(target, (earlier.summary.title, earlier.body), is_cancelled)
            .await
    }

    /// Marks a node deleted. Its passages are kept, and search skips them.
    ///
    /// # Errors
    ///
    /// Returns [`Error::NodeNotFound`], [`Error::RevisionConflict`],
    /// [`Error::NodeAlreadyDeleted`], [`Error::Cancelled`] or [`Error::Database`].
    pub async fn delete(
        &self,
        target: Target,
        is_cancelled: impl Fn() -> bool + Send,
    ) -> Result<Node, Error> {
        self.commit(target, Change::Delete, is_cancelled).await
    }

    /// Brings a deleted node back.
    ///
    /// # Errors
    ///
    /// Returns [`Error::NodeNotFound`], [`Error::RevisionConflict`],
    /// [`Error::NodeNotDeleted`], [`Error::Cancelled`] or [`Error::Database`].
    pub async fn restore(
        &self,
        target: Target,
        is_cancelled: impl Fn() -> bool + Send,
    ) -> Result<Node, Error> {
        self.commit(target, Change::Restore, is_cancelled).await
    }

    /// The versions of a node, deleted or not, with the body of `revision` when named,
    /// both as of the same moment.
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
    async fn live_node(&self, target: Target) -> Result<Node, Error> {
        let node: Node = node_gateway::find_node(&self.pool, target.id)
            .await?
            .ok_or(Error::NodeNotFound)?;
        check_state(&node, target.expected_revision, RequiredState::Live)?;
        Ok(node)
    }

    async fn rewrite(
        &self,
        target: Target,
        (title, body): (String, String),
        is_cancelled: impl Fn() -> bool + Send,
    ) -> Result<Node, Error> {
        let embedding: Vector = embed_document(&self.embedder, title.clone(), body.clone()).await?;
        let change: Change = Change::Rewrite {
            title,
            body,
            embedding,
        };
        self.commit(target, change, is_cancelled).await
    }

    /// Applies a change in one transaction. The state is checked under a row lock, so a
    /// change that landed while this one was being prepared is seen.
    async fn commit(
        &self,
        target: Target,
        change: Change,
        is_cancelled: impl Fn() -> bool + Send,
    ) -> Result<Node, Error> {
        let mut transaction: Transaction<Postgres> = self.pool.begin().await?;
        let current: Node = version_gateway::lock_node(&mut transaction, target.id)
            .await?
            .ok_or(Error::NodeNotFound)?;
        let required: RequiredState = match change {
            Change::Restore => RequiredState::Deleted,
            Change::Rewrite { .. } | Change::Delete => RequiredState::Live,
        };
        check_state(&current, target.expected_revision, required).map_err(
            |error: Error| -> Error {
                match (error, &change) {
                    (Error::NodeDeleted, Change::Delete) => Error::NodeAlreadyDeleted,
                    (error, _) => error,
                }
            },
        )?;
        version_gateway::archive_node(&mut transaction, target.id).await?;
        let saved: Node = self.write(&mut transaction, target, change).await?;
        if is_cancelled() {
            // Dropping the transaction rolls it back.
            return Err(Error::Cancelled);
        }
        transaction.commit().await?;
        Ok(saved)
    }

    async fn write(
        &self,
        connection: &mut PgConnection,
        target: Target,
        change: Change,
    ) -> Result<Node, sqlx::Error> {
        let (title, body, embedding): (String, String, Vector) = match change {
            Change::Delete => {
                return version_gateway::set_deleted(connection, target.id, true).await;
            }
            Change::Restore => {
                return version_gateway::set_deleted(connection, target.id, false).await;
            }
            Change::Rewrite {
                title,
                body,
                embedding,
            } => (title, body, embedding),
        };
        let saved: Node =
            version_gateway::rewrite_node(connection, target.id, &title, &body).await?;
        node_gateway::delete_chunks(connection, target.id).await?;
        let chunk: NewChunk = NewChunk {
            node_id: target.id,
            ordinal: 0,
            content: &body,
            embedding,
            model: self.embedder.model_name(),
        };
        node_gateway::insert_chunk(connection, chunk).await?;
        Ok(saved)
    }
}

fn check_state(node: &Node, expected_revision: i32, required: RequiredState) -> Result<(), Error> {
    if node.revision != expected_revision {
        return Err(Error::RevisionConflict {
            current: node.revision,
        });
    }
    match (node.deleted_at.is_some(), required) {
        (true, RequiredState::Live) => Err(Error::NodeDeleted),
        (false, RequiredState::Deleted) => Err(Error::NodeNotDeleted),
        _ => Ok(()),
    }
}
