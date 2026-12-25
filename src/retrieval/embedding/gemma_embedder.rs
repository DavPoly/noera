//! `EmbeddingGemma` 2, run on the CPU through `fastembed`.

use std::sync::{Mutex, MutexGuard, PoisonError};

use candle_core::{DType, Device};
use fastembed::EmbeddingGemma2TextEmbedding;

use super::embedder::Embedder;
use super::embedding_constants::{
    DOCUMENT_TEXT_SEPARATOR, DOCUMENT_TITLE_PREFIX, MAX_INPUT_TOKENS, MODEL_REPOSITORY,
    PROBE_QUERY, PROMPT_RESERVE_TOKENS, QUERY_PROMPT_NAME,
};
use super::token_counter::TokenCounter;
use crate::common::errors::EmbeddingError;

struct LoadedModel {
    model: EmbeddingGemma2TextEmbedding,
    counter: TokenCounter,
}

impl LoadedModel {
    fn from_hub() -> Result<Self, EmbeddingError> {
        // F32 rather than BF16: most desktop CPUs emulate BF16, which is slower.
        let model: EmbeddingGemma2TextEmbedding = EmbeddingGemma2TextEmbedding::from_hf(
            MODEL_REPOSITORY,
            &Device::Cpu,
            DType::F32,
            MAX_INPUT_TOKENS + PROMPT_RESERVE_TOKENS,
        )
        .map_err(|error: candle_core::Error| -> EmbeddingError {
            EmbeddingError::Model(format!("cannot load the model: {error}"))
        })?;
        // The library only warns when the file that defines the prompts is missing.
        single_vector(model.embed_with_prompt(&[PROBE_QUERY], Some(QUERY_PROMPT_NAME)))?;
        Ok(Self {
            model,
            counter: TokenCounter::from_cache()?,
        })
    }
}

/// The real embedding model. It is loaded on first use and then kept in memory.
///
/// Calls run one at a time, so that concurrent requests do not add up their memory.
#[derive(Default)]
pub struct GemmaEmbedder {
    model: Mutex<Option<LoadedModel>>,
}

impl GemmaEmbedder {
    /// Loads the model now, downloading it first when it is not cached yet.
    ///
    /// # Errors
    ///
    /// Returns [`EmbeddingError`] when the download or the load fails, or the model cannot
    /// embed a query. A later call tries again.
    pub fn load(&self) -> Result<(), EmbeddingError> {
        self.with_model(|_: &LoadedModel| -> Result<(), EmbeddingError> { Ok(()) })
    }

    fn with_model<T>(
        &self,
        call: impl FnOnce(&LoadedModel) -> Result<T, EmbeddingError>,
    ) -> Result<T, EmbeddingError> {
        let mut slot: MutexGuard<Option<LoadedModel>> =
            self.model.lock().unwrap_or_else(PoisonError::into_inner);
        let loaded: LoadedModel = match slot.take() {
            Some(loaded) => loaded,
            None => LoadedModel::from_hub()?,
        };
        call(slot.insert(loaded))
    }
}

impl Embedder for GemmaEmbedder {
    fn model_name(&self) -> &str {
        MODEL_REPOSITORY
    }

    fn embed_document(&self, title: &str, body: &str) -> Result<Vec<f32>, EmbeddingError> {
        let prefix: String = format!("{DOCUMENT_TITLE_PREFIX}{title}{DOCUMENT_TEXT_SEPARATOR}");
        self.with_model(|loaded: &LoadedModel| -> Result<Vec<f32>, EmbeddingError> {
            let text: String = format!("{prefix}{body}");
            loaded.counter.ensure_fits(&text, MAX_INPUT_TOKENS)?;
            single_vector(loaded.model.embed_with_prompt_text(&[body], &prefix))
        })
    }

    fn embed_query(&self, query: &str) -> Result<Vec<f32>, EmbeddingError> {
        self.with_model(|loaded: &LoadedModel| -> Result<Vec<f32>, EmbeddingError> {
            // The model adds its query prompt, for which room is reserved.
            loaded.counter.ensure_fits(query, MAX_INPUT_TOKENS)?;
            single_vector(
                loaded
                    .model
                    .embed_with_prompt(&[query], Some(QUERY_PROMPT_NAME)),
            )
        })
    }
}

fn single_vector(
    result: Result<Vec<Vec<f32>>, candle_core::Error>,
) -> Result<Vec<f32>, EmbeddingError> {
    // The library's message can quote tensor shapes and prompt names, never the text.
    result
        .map_err(|error: candle_core::Error| -> EmbeddingError {
            EmbeddingError::Model(format!("cannot run the model: {error}"))
        })?
        .pop()
        .ok_or_else(|| -> EmbeddingError {
            EmbeddingError::Model("the model returned no vector".to_owned())
        })
}
