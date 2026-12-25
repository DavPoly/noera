//! Interface of an embedding model.

use std::sync::Arc;

use tokio::task::JoinError;

use crate::common::errors::EmbeddingError;

/// Turns text into unit-length vectors of 768 numbers.
///
/// The calls are CPU-bound and block; use [`run_blocking`] from async code.
pub trait Embedder: Send + Sync {
    /// Identifier stored with each vector, so vectors of different models never mix.
    fn model_name(&self) -> &str;

    /// Vector of a document to be found later.
    ///
    /// # Errors
    ///
    /// Returns [`EmbeddingError`] when the text is too long or the model cannot be loaded
    /// or run.
    fn embed_document(&self, title: &str, body: &str) -> Result<Vec<f32>, EmbeddingError>;

    /// Vector of a search query.
    ///
    /// # Errors
    ///
    /// Returns [`EmbeddingError`] when the query is too long or the model cannot be loaded
    /// or run.
    fn embed_query(&self, query: &str) -> Result<Vec<f32>, EmbeddingError>;
}

/// Runs one embedding call on a thread meant for blocking work.
///
/// # Errors
///
/// Returns [`EmbeddingError`] when the call fails, the thread panics or the runtime
/// cancels it.
pub async fn run_blocking<F>(
    embedder: &Arc<dyn Embedder>,
    call: F,
) -> Result<Vec<f32>, EmbeddingError>
where
    F: FnOnce(&dyn Embedder) -> Result<Vec<f32>, EmbeddingError> + Send + 'static,
{
    let embedder: Arc<dyn Embedder> = Arc::clone(embedder);
    tokio::task::spawn_blocking(move || -> Result<Vec<f32>, EmbeddingError> {
        call(embedder.as_ref())
    })
    .await
    .map_err(|error: JoinError| -> EmbeddingError {
        // The panic message is left out, as it could quote the text.
        let reason: &str = if error.is_panic() {
            "the model crashed"
        } else {
            "the embedding task was cancelled"
        };
        EmbeddingError::Model(reason.to_owned())
    })?
}

#[cfg(test)]
mod tests {
    use super::*;

    struct UnusedEmbedder;

    impl Embedder for UnusedEmbedder {
        fn model_name(&self) -> &'static str {
            "unused"
        }

        fn embed_document(&self, _title: &str, _body: &str) -> Result<Vec<f32>, EmbeddingError> {
            Ok(Vec::new())
        }

        fn embed_query(&self, _query: &str) -> Result<Vec<f32>, EmbeddingError> {
            Ok(Vec::new())
        }
    }

    #[tokio::test]
    async fn panic_in_the_model_is_reported_as_a_crash() {
        let embedder: Arc<dyn Embedder> = Arc::new(UnusedEmbedder);

        // Unwinds like a panic, without printing a message.
        let result: Result<Vec<f32>, EmbeddingError> = run_blocking(
            &embedder,
            |_: &dyn Embedder| -> Result<Vec<f32>, EmbeddingError> {
                std::panic::resume_unwind(Box::new(()))
            },
        )
        .await;

        assert!(matches!(result, Err(EmbeddingError::Model(reason)) if reason.contains("crash")));
    }
}
