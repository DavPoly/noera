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
