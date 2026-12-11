//! Structured LLM calls with one repair retry.

use engram_types::*;
use serde_json::Value;

pub(crate) const RETRY_MESSAGE: &str = "Your previous reply was not valid JSON. Reply with only the JSON object.";

/// Outcome of a structured call: parsed JSON, or the last raw reply when nothing parsed.
pub(crate) enum JsonReply {
    Json(Value),
    Unparsed(String),
}

/// Call the LLM expecting a JSON object. On a parse failure, retries once with the previous
/// reply and a correction message appended. Transport errors are returned as `Err`.
pub(crate) async fn call_json(llm: &dyn Llm, req: LlmRequest) -> Result<JsonReply> {
    let first = llm.complete(&req).await?;
    if let Some(v) = parse_object(&first.text) {
        return Ok(JsonReply::Json(v));
    }
    tracing::debug!(reply = %engram_types_preview(&first.text), "LLM reply was not valid JSON; retrying once");
    let mut retry = req.clone();
    retry.messages.push(ChatMessage::assistant(first.text.clone()));
    retry.messages.push(ChatMessage::user(RETRY_MESSAGE));
    let second = llm.complete(&retry).await?;
    if let Some(v) = parse_object(&second.text) {
        return Ok(JsonReply::Json(v));
    }
    let raw = engram_text::strip_reasoning(&second.text);
    let raw = if raw.trim().is_empty() { engram_text::strip_reasoning(&first.text) } else { raw };
    Ok(JsonReply::Unparsed(raw))
}

/// Like [`call_json`] but a reply that never parses becomes `Error::Llm`.
pub(crate) async fn call_json_strict(llm: &dyn Llm, req: LlmRequest) -> Result<Value> {
    match call_json(llm, req).await? {
        JsonReply::Json(v) => Ok(v),
        JsonReply::Unparsed(raw) => {
            Err(Error::Llm(format!("LLM did not return valid JSON: {}", engram_types_preview(&raw))))
        }
    }
}

/// Parse an LLM reply into a JSON object (a bare array is wrapped as `{"items": [...]}`).
fn parse_object(text: &str) -> Option<Value> {
    if text.trim().is_empty() {
        return None;
    }
    match engram_text::extract_json(text) {
        Ok(Value::Object(o)) => Some(Value::Object(o)),
        Ok(Value::Array(a)) => Some(serde_json::json!({ "items": a })),
        _ => None,
    }
}

fn engram_types_preview(s: &str) -> String {
    crate::util::truncate_chars(s, 200)
}
