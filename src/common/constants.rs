//! Constants for configuration and the database connection.

use std::time::Duration;

/// Environment variable holding the Postgres connection URL.
pub const DATABASE_URL_VARIABLE: &str = "DATABASE_URL";
/// Variables that the model library itself reads to locate its cache.
pub const MODEL_CACHE_VARIABLES: [&str; 2] = ["HF_HOME", "FASTEMBED_CACHE_DIR"];
/// Base directory for per-user caches.
pub const XDG_CACHE_VARIABLE: &str = "XDG_CACHE_HOME";
/// The user's home directory.
pub const HOME_VARIABLES: [&str; 2] = ["HOME", "USERPROFILE"];
/// Per-user cache directory below the home directory.
pub const HOME_CACHE_DIR: &str = ".cache";
/// Directory of this application inside the per-user cache directory.
pub const APPLICATION_CACHE_DIR: &str = "noera";

/// Largest number of pooled database connections.
pub const MAX_DATABASE_CONNECTIONS: u32 = 5;
/// How long to wait for a database connection.
pub const DATABASE_ACQUIRE_TIMEOUT: Duration = Duration::from_secs(10);
