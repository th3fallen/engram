//! `MemoryFilter` → SQL translation (reference semantics: `MemoryFilter::matches`).

use engram_types::{MemoryFilter, Metadata, Result};
use rusqlite::Connection;
use rusqlite::functions::FunctionFlags;
use rusqlite::types::Value;

use crate::codec::{DbResult, to_json, ts};

/// Name of the SQL function implementing exact metadata equality.
pub const META_FN: &str = "engram_meta_match";

/// Registers `engram_meta_match(metadata_json, filter_json)`: true when every `(k, v)` of the
/// filter object equals `metadata[k]` (serde_json `Value` equality, exactly as `MemoryFilter`).
pub fn register_functions(conn: &Connection) -> Result<()> {
    conn.create_scalar_function(
        META_FN,
        2,
        FunctionFlags::SQLITE_UTF8 | FunctionFlags::SQLITE_DETERMINISTIC,
        |ctx| {
            let filter = ctx.get_or_create_aux(
                1,
                |v| -> std::result::Result<Metadata, Box<dyn std::error::Error + Send + Sync>> {
                    let s = v.as_str()?;
                    Ok(serde_json::from_str::<Metadata>(s)?)
                },
            )?;
            let raw = ctx.get_raw(0);
            let text = match raw.as_str_or_null()? {
                Some(t) => t,
                None => return Ok(filter.is_empty()),
            };
            let md: Metadata = match serde_json::from_str(text) {
                Ok(m) => m,
                Err(_) => return Ok(filter.is_empty()),
            };
            Ok(filter.iter().all(|(k, v)| md.get(k) == Some(v)))
        },
    )
    .db()
}

/// Appends a SQL boolean expression for `f` (columns of memories table aliased as `a`) and
/// pushes its positional (`?`) parameters onto `params`. Returns `"1"` for an empty filter.
pub fn filter_sql(f: &MemoryFilter, a: &str, params: &mut Vec<Value>) -> Result<String> {
    let mut c: Vec<String> = Vec::new();
    if let Some(kinds) = &f.kinds {
        let ks: Vec<&str> = kinds.iter().map(|k| k.as_str()).collect();
        c.push(format!("{a}.kind IN (SELECT value FROM json_each(?))"));
        params.push(Value::Text(to_json(&ks)?));
    }
    for (col, v) in [
        ("user_id", &f.user_id),
        ("agent_id", &f.agent_id),
        ("run_id", &f.run_id),
        ("document_id", &f.document_id),
    ] {
        if let Some(v) = v {
            c.push(format!("{a}.{col} = ?"));
            params.push(Value::Text(v.clone()));
        }
    }
    if let Some(tags) = &f.tags
        && !tags.is_empty()
    {
        c.push(format!(
                "EXISTS (SELECT 1 FROM json_each({a}.tags) t WHERE t.type = 'text' AND t.value IN (SELECT value FROM json_each(?)))"
            ));
        params.push(Value::Text(to_json(tags)?));
    }
    if let Some(md) = &f.metadata
        && !md.is_empty()
    {
        c.push(format!("{META_FN}({a}.metadata, ?)"));
        params.push(Value::Text(to_json(md)?));
    }
    if let Some(t) = &f.time_start {
        // memory end >= time_start
        c.push(format!(
            "COALESCE({a}.occurred_end, {a}.occurred_start, {a}.mentioned_at) >= ?"
        ));
        params.push(Value::Text(ts(t)));
    }
    if let Some(t) = &f.time_end {
        // memory start <= time_end
        c.push(format!(
            "COALESCE({a}.occurred_start, {a}.mentioned_at) <= ?"
        ));
        params.push(Value::Text(ts(t)));
    }
    if let Some(b) = f.consolidated {
        c.push(format!("{a}.consolidated = ?"));
        params.push(Value::Integer(b as i64));
    }
    if let Some(ids) = &f.ids {
        let s: Vec<String> = ids.iter().map(|i| i.to_string()).collect();
        c.push(format!("{a}.id IN (SELECT value FROM json_each(?))"));
        params.push(Value::Text(to_json(&s)?));
    }
    if c.is_empty() {
        Ok("1".into())
    } else {
        Ok(c.join(" AND "))
    }
}
