//! Shared domain types, request/response shapes, configuration and the
//! storage / model-provider traits that every other engram crate builds on.
//!
//! JSON shapes produced by `serde` here ARE the wire format of the REST API
//! (see `docs/API.md`). Keep them stable.

pub mod api;
pub mod config;
pub mod error;
pub mod model;
pub mod testing;
pub mod traits;

pub use api::*;
pub use config::*;
pub use error::{Error, Result};
pub use model::*;
pub use traits::*;

pub use chrono::{DateTime, Utc};
pub use uuid::Uuid;

/// Rough token estimate used for budgeting (≈ 4 chars per token, never 0 for non-empty text).
pub fn estimate_tokens(text: &str) -> usize {
    if text.is_empty() {
        0
    } else {
        text.chars().count().div_ceil(4).max(1)
    }
}

/// New time-ordered id.
pub fn new_id() -> Uuid {
    Uuid::now_v7()
}
