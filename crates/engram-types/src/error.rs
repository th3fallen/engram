use thiserror::Error;

#[derive(Debug, Error)]
pub enum Error {
    #[error("not found: {0}")]
    NotFound(String),
    #[error("invalid request: {0}")]
    Invalid(String),
    #[error("conflict: {0}")]
    Conflict(String),
    /// Memory defense refused to store content (secrets / PII in `block` mode).
    #[error("blocked by memory defense: {0}")]
    Blocked(String),
    #[error("llm error: {0}")]
    Llm(String),
    #[error("embedding error: {0}")]
    Embedding(String),
    #[error("rerank error: {0}")]
    Rerank(String),
    #[error("storage error: {0}")]
    Storage(String),
    #[error("config error: {0}")]
    Config(String),
    #[error("unauthorized")]
    Unauthorized,
    #[error("{0}")]
    Other(String),
}

impl Error {
    /// Stable machine-readable code used in REST error bodies.
    pub fn code(&self) -> &'static str {
        match self {
            Error::NotFound(_) => "not_found",
            Error::Invalid(_) => "invalid_request",
            Error::Conflict(_) => "conflict",
            Error::Blocked(_) => "blocked",
            Error::Llm(_) => "llm_error",
            Error::Embedding(_) => "embedding_error",
            Error::Rerank(_) => "rerank_error",
            Error::Storage(_) => "storage_error",
            Error::Config(_) => "config_error",
            Error::Unauthorized => "unauthorized",
            Error::Other(_) => "internal_error",
        }
    }

    /// HTTP status that best matches this error.
    pub fn http_status(&self) -> u16 {
        match self {
            Error::NotFound(_) => 404,
            Error::Invalid(_) => 400,
            Error::Conflict(_) => 409,
            Error::Blocked(_) => 422,
            Error::Unauthorized => 401,
            Error::Llm(_) | Error::Embedding(_) | Error::Rerank(_) => 502,
            _ => 500,
        }
    }
}

impl From<serde_json::Error> for Error {
    fn from(e: serde_json::Error) -> Self {
        Error::Invalid(format!("json: {e}"))
    }
}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Error::Other(format!("io: {e}"))
    }
}

pub type Result<T, E = Error> = std::result::Result<T, E>;
