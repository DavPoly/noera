//! Error types and their safe descriptions.

use std::path::PathBuf;

/// Invalid or incomplete settings.
#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    /// `DATABASE_URL` is unset, empty or not text.
    #[error("DATABASE_URL is not set; set it to postgres://user:password@127.0.0.1:5432/noera")]
    MissingDatabaseUrl,
    /// No home directory to place the model cache in.
    #[error("no home directory found; set FASTEMBED_CACHE_DIR to a directory for the model")]
    NoCacheDirectory,
    /// The model cache directory is unusable.
    #[error("cannot use model cache directory {path}: {source}")]
    CacheDirectory {
        /// The directory that could not be used.
        path: PathBuf,
        /// The underlying failure.
        source: std::io::Error,
    },
}

/// The embedding model could not produce a vector.
#[derive(Debug, thiserror::Error)]
pub enum EmbeddingError {
    /// The model cannot be loaded or run.
    #[error("embedding failed: {0}; run `noera setup` to check the model")]
    Model(String),
    /// The text is longer than the model is given; nothing is cut off.
    #[error(
        "the text is too long for the embedding model ({tokens} tokens, at most {max}); \
         shorten it"
    )]
    TooLong {
        /// Tokens in the text.
        tokens: usize,
        /// Largest allowed number of tokens.
        max: usize,
    },
}

/// Input that breaks a documented limit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum ValidationError {
    /// A required text is empty or only white space.
    #[error("{field} must not be blank")]
    Blank {
        /// Name of the input.
        field: &'static str,
    },
    /// A text is longer than allowed.
    #[error("{field} must be at most {max} characters")]
    TooLong {
        /// Name of the input.
        field: &'static str,
        /// Largest allowed number of characters.
        max: usize,
    },
    /// A text holds a NUL character, which Postgres cannot store.
    #[error("{field} must not contain the NUL character")]
    NulCharacter {
        /// Name of the input.
        field: &'static str,
    },
    /// A type or relation name that is not short lowercase snake case.
    #[error(
        "{field} must be 1 to {max} characters of a-z, 0-9 and underscore, starting with a \
         letter"
    )]
    InvalidName {
        /// Name of the input.
        field: &'static str,
        /// Largest allowed number of characters.
        max: usize,
    },
    /// A connection whose two ends are one node.
    #[error("a node cannot be connected to itself; give two different nodes")]
    SelfConnection,
    /// A change that names no new value.
    #[error("nothing to change; give `title`, `body` or both")]
    NothingToChange,
    /// A number is outside its range.
    #[error("{field} must be between {min} and {max}")]
    OutOfRange {
        /// Name of the input.
        field: &'static str,
        /// Smallest allowed value.
        min: u32,
        /// Largest allowed value.
        max: u32,
    },
}

/// Why an operation on the knowledge graph failed.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// The input breaks a documented limit.
    #[error(transparent)]
    Validation(#[from] ValidationError),
    /// The node type does not exist.
    #[error(
        "unknown node type; use one of: {known}; `list_types_and_relations` describes them \
         and `define_type` adds one"
    )]
    UnknownNodeType {
        /// Comma-separated list of the types that exist.
        known: String,
    },
    /// A type with this name is already defined.
    #[error(
        "a type with this name already exists; nothing was changed; see \
         `list_types_and_relations`"
    )]
    NodeTypeExists,
    /// The client gave up on the request before anything was saved.
    #[error("the request was cancelled; nothing was saved")]
    Cancelled,
    /// No node has the given id.
    #[error("no node has this id; use `search` or `list_nodes` to find the right one")]
    NodeNotFound,
    /// No node has the id given for one end of a connection.
    #[error("no node has the `{end}` id; use `search` or `list_nodes` to find the right one")]
    MissingEnd {
        /// Name of the input.
        end: &'static str,
    },
    /// One end of a connection is deleted.
    #[error("the `{end}` node is deleted; call `restore_node` first")]
    DeletedEnd {
        /// Name of the input.
        end: &'static str,
    },
    /// The node changed since the caller read it.
    #[error(
        "the node is at revision {current}, not the expected one; nothing was saved; read it \
         with `get_node`, then try again with that revision"
    )]
    RevisionConflict {
        /// Revision the node is at now.
        current: i32,
    },
    /// The change is not possible while the node is deleted.
    #[error("the node is deleted; call `restore_node` before changing it")]
    NodeDeleted,
    /// A deleted node cannot be deleted again.
    #[error("the node is already deleted; nothing to do")]
    NodeAlreadyDeleted,
    /// Only a deleted node can be restored.
    #[error("the node is not deleted, so there is nothing to restore")]
    NodeNotDeleted,
    /// The node never had the requested revision, or it is not an earlier one.
    #[error("the node has no such revision (reverting needs an earlier one); use `get_history`")]
    RevisionNotFound,
    /// The two nodes are already connected by this relation, in this direction.
    #[error(
        "the nodes are already connected this way; nothing was changed; to change the note, \
         `disconnect` them first"
    )]
    AlreadyConnected,
    /// There is no such connection to disconnect.
    #[error(
        "the nodes are not connected this way; check the direction and the relation name; \
         `list_types_and_relations` lists the names"
    )]
    NotConnected,
    /// The database rejected a request or could not be reached.
    #[error(
        "database error ({}); check that Postgres is running and `noera setup` has been run",
        describe_database_error(.0)
    )]
    Database(#[from] sqlx::Error),
    /// The embedding model failed.
    #[error(transparent)]
    Embedding(#[from] EmbeddingError),
}

/// Describes a database failure without any query text, stored content or URL.
#[must_use]
pub fn describe_database_error(error: &sqlx::Error) -> String {
    match error {
        sqlx::Error::Database(database) => {
            format!("SQLSTATE {}", database.code().unwrap_or("unknown".into()))
        }
        sqlx::Error::Io(source) => format!("connection failed: {}", source.kind()),
        sqlx::Error::PoolTimedOut => "timed out waiting for a connection".to_owned(),
        sqlx::Error::Configuration(_) => "DATABASE_URL is not a valid Postgres URL".to_owned(),
        _ => "unexpected database failure".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn database_descriptions_leave_out_the_url_and_the_source_text() {
        let secret: &str = "postgres://noera:hunter2@localhost/private-content";

        for error in [
            sqlx::Error::Configuration(secret.into()),
            sqlx::Error::Protocol(secret.to_owned()),
            sqlx::Error::Io(std::io::Error::other(secret)),
            sqlx::Error::ColumnNotFound(secret.to_owned()),
        ] {
            let description: String = describe_database_error(&error);

            assert!(!description.contains("hunter2"), "{description}");
            assert!(!description.contains("private"), "{description}");
        }
    }
}
