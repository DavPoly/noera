//! Connecting and disconnecting nodes, and walking their connections.

use sqlx::{PgPool, Postgres, Transaction};
use uuid::Uuid;

use super::edge_gateway;
use super::edge_model::{ConnectionKey, Neighbor, NeighborRequest, Neighborhood, Note};
use crate::common::errors::Error;
use crate::graph::node_gateway;
use crate::graph::node_model::Node;

/// Operations on connections.
///
/// Nothing is saved when a change fails, or when `is_cancelled` says after the writes
/// that the caller gave up.
#[derive(Clone)]
pub struct EdgeService {
    pool: PgPool,
}

impl EdgeService {
    /// Creates the service over a database.
    #[must_use]
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Connects two live nodes, adding the relation name on its first use, and returns
    /// the note the connection has.
    ///
    /// Without a note, a disconnected connection comes back with the note it had. With
    /// one, a new connection is saved and the old note stays in the history.
    ///
    /// # Errors
    ///
    /// Returns [`Error::MissingEnd`], [`Error::DeletedEnd`], [`Error::AlreadyConnected`],
    /// [`Error::Cancelled`] or [`Error::Database`].
    pub async fn connect(
        &self,
        key: ConnectionKey,
        note: Option<Note>,
        is_cancelled: impl Fn() -> bool + Send,
    ) -> Result<Option<String>, Error> {
        let mut transaction: Transaction<Postgres> = self.pool.begin().await?;
        let found: Vec<(Uuid, bool)> = edge_gateway::lock_ends(&mut transaction, &key).await?;
        check_ends(&key, &found)?;
        edge_gateway::insert_relation(&mut transaction, &key.relation).await?;
        if note.is_none()
            && let Some(revived) = edge_gateway::revive_edge(&mut transaction, &key).await?
        {
            finish(transaction, is_cancelled).await?;
            return Ok(revived.note);
        }
        if !edge_gateway::insert_edge(&mut transaction, &key, note.as_ref()).await? {
            return Err(Error::AlreadyConnected);
        }
        finish(transaction, is_cancelled).await?;
        Ok(note.map(|note: Note| -> String { note.as_str().to_owned() }))
    }

    /// Disconnects two nodes, deleted or not. The connection is kept, marked deleted.
    ///
    /// # Errors
    ///
    /// Returns [`Error::NotConnected`], [`Error::Cancelled`] or [`Error::Database`].
    pub async fn disconnect(
        &self,
        key: ConnectionKey,
        is_cancelled: impl Fn() -> bool + Send,
    ) -> Result<(), Error> {
        let mut transaction: Transaction<Postgres> = self.pool.begin().await?;
        // Without this, a concurrent `connect` could add a connection without the note
        // instead of reviving this one.
        edge_gateway::lock_ends(&mut transaction, &key).await?;
        if !edge_gateway::delete_edge(&mut transaction, &key).await? {
            return Err(Error::NotConnected);
        }
        finish(transaction, is_cancelled).await
    }

    /// The live nodes connected to a live node within the requested number of steps. A
    /// deleted node is neither returned nor walked through.
    ///
    /// # Errors
    ///
    /// Returns [`Error::NodeNotFound`], [`Error::NodeDeleted`] or [`Error::Database`].
    pub async fn neighbors(&self, request: NeighborRequest) -> Result<Neighborhood, Error> {
        let start: Node = node_gateway::find_node(&self.pool, request.start_id)
            .await?
            .ok_or(Error::NodeNotFound)?;
        if start.deleted_at.is_some() {
            return Err(Error::NodeDeleted);
        }
        let neighbors: Vec<Neighbor> = edge_gateway::find_neighbors(&self.pool, &request).await?;
        let total: i64 = neighbors
            .first()
            .map_or(0, |neighbor: &Neighbor| -> i64 { neighbor.total });
        Ok(Neighborhood { neighbors, total })
    }

    /// All relation names ever used, in alphabetical order.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Database`].
    pub async fn relations(&self) -> Result<Vec<String>, Error> {
        Ok(edge_gateway::list_relations(&self.pool).await?)
    }
}

/// Refuses a connection unless both ends were found and are not deleted.
fn check_ends(key: &ConnectionKey, found: &[(Uuid, bool)]) -> Result<(), Error> {
    for (end, id) in [("from", key.source_id), ("to", key.target_id)] {
        match found
            .iter()
            .find(|(node, _): &&(Uuid, bool)| -> bool { *node == id })
        {
            None => return Err(Error::MissingEnd { end }),
            Some((_, true)) => return Err(Error::DeletedEnd { end }),
            Some((_, false)) => {}
        }
    }
    Ok(())
}

/// Commits, unless the caller gave up: dropping the transaction rolls it back.
async fn finish(
    transaction: Transaction<'_, Postgres>,
    is_cancelled: impl Fn() -> bool + Send,
) -> Result<(), Error> {
    if is_cancelled() {
        return Err(Error::Cancelled);
    }
    Ok(transaction.commit().await?)
}
