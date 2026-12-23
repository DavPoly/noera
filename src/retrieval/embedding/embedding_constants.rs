//! Settings of the embedding model.

/// Hugging Face repository of the model; also stored with every vector.
pub const MODEL_REPOSITORY: &str = "google/embeddinggemma-2";
/// Longest text in tokens that is embedded; longer text is rejected, never cut off.
/// It keeps one embedding under 2.5 GB of memory and about 10 seconds on 4 CPU cores,
/// and leaves room for a full title and body of digits or Chinese.
pub const MAX_INPUT_TOKENS: usize = 2400;
/// Room for the model's query prompt on top of [`MAX_INPUT_TOKENS`].
pub const PROMPT_RESERVE_TOKENS: usize = 64;
/// The model's "Document" prompt always says `title: none`, so it is spelled out here:
/// this comes before the title.
pub const DOCUMENT_TITLE_PREFIX: &str = "title: ";
/// Comes between the title and the body of a document.
pub const DOCUMENT_TEXT_SEPARATOR: &str = " | text: ";
/// File of the model repository that splits text into tokens.
pub const TOKENIZER_FILE: &str = "tokenizer.json";
/// Variable that moves the Hugging Face cache, as the model library reads it.
pub const HUGGING_FACE_HOME_VARIABLE: &str = "HF_HOME";
/// Name of the model's prompt for search queries.
pub const QUERY_PROMPT_NAME: &str = "SearchQuery";
/// Query embedded after loading, to check that the model can search.
pub const PROBE_QUERY: &str = "setup check";
