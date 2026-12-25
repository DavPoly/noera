//! Counting the tokens of a text, so that nothing is silently cut off.

use std::env;
use std::path::PathBuf;

use tokenizers::{EncodeOptions, Encoding, Override, Tokenizer};

use super::embedding_constants::{HUGGING_FACE_HOME_VARIABLE, MODEL_REPOSITORY, TOKENIZER_FILE};
use crate::common::errors::EmbeddingError;

/// The tokenizer of the model, without truncation.
pub struct TokenCounter(Tokenizer);

impl TokenCounter {
    /// Reads the tokenizer from the model cache, which loading the model has filled.
    ///
    /// # Errors
    ///
    /// Returns [`EmbeddingError::Model`] when the file is missing or unreadable.
    pub fn from_cache() -> Result<Self, EmbeddingError> {
        let directory: PathBuf = env::var_os(HUGGING_FACE_HOME_VARIABLE).map_or_else(
            || -> PathBuf { PathBuf::from(fastembed::get_cache_dir()) },
            PathBuf::from,
        );
        let path: PathBuf = hf_hub::Cache::new(directory)
            .model(MODEL_REPOSITORY.to_owned())
            .get(TOKENIZER_FILE)
            .ok_or_else(|| -> EmbeddingError {
                EmbeddingError::Model("the tokenizer is not cached".to_owned())
            })?;
        tokenizers::from_file(path).map(Self).map_err(
            |error: tokenizers::Error| -> EmbeddingError {
                EmbeddingError::Model(format!("cannot read the tokenizer: {error}"))
            },
        )
    }

    /// Checks that a text has at most `max` tokens.
    ///
    /// # Errors
    ///
    /// Returns [`EmbeddingError::TooLong`] when it has more, and
    /// [`EmbeddingError::Model`] when the text cannot be split.
    pub fn ensure_fits(&self, text: &str, max: usize) -> Result<(), EmbeddingError> {
        let mut options: EncodeOptions = EncodeOptions::default();
        options.truncation = Override::Off;
        options.padding = Override::Off;
        let tokens: usize = self
            .0
            .encode(vec![text], &options)
            .wait()
            // The library's message could quote the text, so it is left out.
            .map_err(|_: tokenizers::Error| -> EmbeddingError {
                EmbeddingError::Model("cannot split the text into tokens".to_owned())
            })?
            .first()
            .map_or(0, |encoding: &Encoding| -> usize { encoding.ids().len() });
        within_limit(tokens, max)
    }
}

fn within_limit(tokens: usize, max: usize) -> Result<(), EmbeddingError> {
    if tokens > max {
        return Err(EmbeddingError::TooLong { tokens, max });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn token_count_at_the_limit_is_accepted_and_one_more_is_rejected() {
        assert!(within_limit(10, 10).is_ok());
        assert!(matches!(
            within_limit(11, 10),
            Err(EmbeddingError::TooLong {
                tokens: 11,
                max: 10
            })
        ));
    }
}
