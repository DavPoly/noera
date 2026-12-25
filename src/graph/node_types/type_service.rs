//! Defining and listing node types.

use sqlx::{PgPool, Postgres, Transaction};

use super::type_gateway;
use super::type_model::{NewNodeType, NodeType};
use crate::common::errors::Error;

/// Operations on node types.
#[derive(Clone)]
pub struct TypeService {
    pool: PgPool,
}

impl TypeService {
    /// Creates the service over a database.
    #[must_use]
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Saves a new type. An existing type is never overwritten.
    ///
    /// Nothing is saved when `is_cancelled` says after the insert that the caller gave up.
    ///
    /// # Errors
    ///
    /// Returns [`Error::NodeTypeExists`], [`Error::Cancelled`] or [`Error::Database`].
    pub async fn define(
        &self,
        new_type: NewNodeType,
        is_cancelled: impl Fn() -> bool + Send,
    ) -> Result<NodeType, Error> {
        let mut transaction: Transaction<Postgres> = self.pool.begin().await?;
        if !type_gateway::insert_type(&mut transaction, new_type.node_type()).await? {
            return Err(Error::NodeTypeExists);
        }
        if is_cancelled() {
            // Dropping the transaction rolls it back.
            return Err(Error::Cancelled);
        }
        transaction.commit().await?;
        Ok(new_type.into_node_type())
    }

    /// All types, in alphabetical order of their names.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Database`].
    pub async fn list(&self) -> Result<Vec<NodeType>, Error> {
        Ok(type_gateway::list_types(&self.pool).await?)
    }
}
