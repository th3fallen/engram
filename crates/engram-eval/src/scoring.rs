//! Answer generation (recall-llm mode) and LLM-as-judge scoring.

use chrono::{DateTime, Utc};
use engram_types::{Llm, LlmRequest, Memory};
use serde_json::{Value, json};

/// `[3] (world; happened 2026-02-07; told 2026-02-08) text`
pub fn memory_line(i: usize, m: &Memory) -> String {
    let mut meta = vec![m.kind.as_str().to_string()];
    match (m.occurred_start, m.occurred_end) {
        (Some(s), Some(e)) if s.date_naive() != e.date_naive() => {
            meta.push(format!("happened {} to {}", s.format("%Y-%m-%d"), e.format("%Y-%m-%d")))
        }
        (Some(s), _) => meta.push(format!("happened {}", s.format("%Y-%m-%d"))),
        _ => {}
    }
    meta.push(format!("recorded {}", m.mentioned_at.format("%Y-%m-%d")));
    format!("[{i}] ({}) {}", meta.join("; "), m.text.replace('\n', " "))
}

pub fn answer_request(question: &str, memories: &[Memory], now: DateTime<Utc>) -> LlmRequest {
    let system = format!(
        "You answer questions about a user from memories retrieved from a long-term memory system.\n\
         Today is {}.\n\
         Each memory shows its kind (world = fact about the user/world, experience = something the assistant itself did or said, \
         observation = consolidated summary), when it happened (if known) and when it was recorded.\n\
         Rules:\n\
         - Use only the memories. If they do not contain the answer, say you don't know because it was never mentioned. Do not guess.\n\
         - When memories conflict, the most recently recorded one reflects the current state; mention the change if relevant.\n\
         - Give absolute dates when asked about time.\n\
         - Answer in 1-3 sentences.",
        now.format("%Y-%m-%d (%A)")
    );
    let mut user = String::from("MEMORIES:\n");
    if memories.is_empty() {
        user.push_str("(none)\n");
    }
    for (i, m) in memories.iter().enumerate() {
        user.push_str(&memory_line(i + 1, m));
        user.push('\n');
    }
    user.push_str(&format!("\nQUESTION: {question}\nANSWER:"));
    LlmRequest::new(system, user).temperature(0.0)
}

const JUDGE_SYSTEM: &str = "You grade answers for a long-term-memory question-answering benchmark (LoCoMo / LongMemEval style). \
You compare a CANDIDATE answer with the GOLD answer to a question about a user's history.\n\
Mark the candidate CORRECT if it contains the key information the question asks for: the same entity, number, date, place or choice as the gold answer. \
Dates may be in any format (\"2026-05-17\" = \"May 17, 2026\"); a date range or month matches if it agrees at the precision the gold states. Numbers: if the gold gives an approximate value or says which answers are acceptable (e.g. \"about 10 weeks; anything from 9 to 11 weeks is fine\"), any candidate value inside that accepted range (endpoints included) or within normal rounding of the approximate value is CORRECT. \
Extra correct or harmless details are fine. Omitting background or context that the question did not ask for is fine.\n\
Mark it WRONG only if: the key information is missing; it contradicts the gold (e.g. a different value, or an outdated value presented as the current one when the gold gives the latest value); \
or it says it does not know / the information was not mentioned although the gold has an answer.\n\
If the gold says the information is not available / was never mentioned, the candidate is CORRECT only if it says it does not know or that this was not mentioned; any specific invented answer is WRONG.\n\
Fill the JSON fields in order: key_info = the key information the question asks for, according to the gold; has_key_info = the candidate states it; \
contradicts = the candidate states something incompatible with the gold; abstains = the candidate says it does not know or that it was not mentioned; correct = your verdict.\n\
Reply with only a JSON object: {\"key_info\": \"...\", \"has_key_info\": true|false, \"contradicts\": true|false, \"abstains\": true|false, \"correct\": true|false, \"reason\": \"one short sentence\"}.";

pub fn judge_request(category: &str, question: &str, gold: &str, candidate: &str) -> LlmRequest {
    let user = format!(
        "CATEGORY: {category}\nQUESTION: {question}\nGOLD ANSWER: {gold}\nCANDIDATE ANSWER: {candidate}\n\nGrade the candidate."
    );
    LlmRequest::new(JUDGE_SYSTEM, user).temperature(0.0).with_schema(json!({
        "type": "object",
        "properties": {
            "key_info": {"type": "string"},
            "has_key_info": {"type": "boolean"},
            "contradicts": {"type": "boolean"},
            "abstains": {"type": "boolean"},
            "correct": {"type": "boolean"},
            "reason": {"type": "string"}
        },
        "required": ["key_info", "has_key_info", "contradicts", "abstains", "correct", "reason"],
        "additionalProperties": false
    }))
}

/// Parsed verdict: (correct, reason). Only hard inconsistencies override the model's verdict:
/// an abstention question answered with something specific, or an answerable question where the
/// candidate abstains without giving the key information.
pub fn parse_judge(text: &str, category: &str) -> Option<(bool, String)> {
    let t = text.trim();
    let v: Value = serde_json::from_str(t).ok().or_else(|| {
        let s = t.find('{')?;
        let e = t.rfind('}')?;
        serde_json::from_str(&t[s..=e]).ok()
    })?;
    let b = |k: &str| match v.get(k) {
        Some(Value::Bool(b)) => Some(*b),
        Some(Value::String(s)) => Some(s.trim().eq_ignore_ascii_case("true")),
        _ => None,
    };
    let mut correct = b("correct")?;
    let abstains = b("abstains").unwrap_or(false);
    let has_key = b("has_key_info").unwrap_or(correct);
    let mut reason = v.get("reason").and_then(Value::as_str).unwrap_or("").to_string();
    if category == "abstention" {
        if correct && !abstains {
            correct = false;
            reason = format!("[override: answered an abstention question] {reason}");
        }
    } else if correct && abstains && !has_key {
        correct = false;
        reason = format!("[override: abstained on answerable question] {reason}");
    }
    Some((correct, reason))
}

pub async fn judge(llm: &dyn Llm, category: &str, question: &str, gold: &str, candidate: &str) -> (Option<bool>, String) {
    let req = judge_request(category, question, gold, candidate);
    for _ in 0..2 {
        match llm.complete(&req).await {
            Ok(r) => {
                if let Some((c, reason)) = parse_judge(&r.text, category) {
                    return (Some(c), reason);
                }
            }
            Err(e) => return (None, format!("judge error: {e}")),
        }
    }
    (None, "judge reply unparseable".into())
}
