//! Encoding helpers: timestamps, JSON columns, embedding blobs, error mapping.

use chrono::{DateTime, Utc};
use engram_types::{Error, Result};
use serde::Serialize;
use serde::de::DeserializeOwned;

/// Timestamps are stored as fixed-width (23 digit) decimal strings of
/// `nanoseconds since the Unix epoch + BIAS`. This is exact for every value chrono can represent
/// (no precision loss, no 1677..2262 limit), and lexicographic order == chronological order, so
/// SQL comparisons / `COALESCE` / `MIN` / `MAX` / `ORDER BY` work on the raw column.
const BIAS: i128 = 10_000_000_000_000_000_000_000; // 1e22 > |chrono range in ns| (~8.3e21)

pub fn ts(t: &DateTime<Utc>) -> String {
    let nanos = t.timestamp() as i128 * 1_000_000_000 + t.timestamp_subsec_nanos() as i128;
    format!("{:023}", nanos + BIAS)
}

pub fn ts_opt(t: &Option<DateTime<Utc>>) -> Option<String> {
    t.as_ref().map(ts)
}

pub fn parse_ts(s: &str) -> Result<DateTime<Utc>> {
    let v: i128 = s
        .parse()
        .map_err(|_| Error::Storage(format!("corrupt timestamp {s:?}")))?;
    let n = v - BIAS;
    let secs = n.div_euclid(1_000_000_000) as i64;
    let sub = n.rem_euclid(1_000_000_000) as u32;
    DateTime::from_timestamp(secs, sub)
        .ok_or_else(|| Error::Storage(format!("timestamp out of range {s:?}")))
}

pub fn parse_ts_opt(s: Option<String>) -> Result<Option<DateTime<Utc>>> {
    s.as_deref().map(parse_ts).transpose()
}

pub fn to_json<T: Serialize + ?Sized>(v: &T) -> Result<String> {
    serde_json::to_string(v).map_err(|e| Error::Storage(format!("json encode: {e}")))
}

pub fn from_json<T: DeserializeOwned>(s: &str) -> Result<T> {
    serde_json::from_str(s).map_err(|e| Error::Storage(format!("json decode: {e}")))
}

pub fn vec_to_blob(v: &[f32]) -> Vec<u8> {
    let mut out = Vec::with_capacity(v.len() * 4);
    for x in v {
        out.extend_from_slice(&x.to_le_bytes());
    }
    out
}

pub fn blob_to_vec(b: &[u8]) -> Vec<f32> {
    b.as_chunks::<4>()
        .0
        .iter()
        .map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]]))
        .collect()
}

pub fn parse_uuid(s: &str) -> Result<uuid::Uuid> {
    uuid::Uuid::parse_str(s).map_err(|_| Error::Storage(format!("corrupt uuid {s:?}")))
}

/// Saturating conversion for LIMIT / OFFSET (handles `Page::all()` and `usize::MAX`).
pub fn lim(n: usize) -> i64 {
    i64::try_from(n).unwrap_or(i64::MAX)
}

pub fn db_err(e: rusqlite::Error) -> Error {
    if let rusqlite::Error::SqliteFailure(f, msg) = &e
        && f.code == rusqlite::ErrorCode::ConstraintViolation
    {
        return Error::Conflict(msg.clone().unwrap_or_else(|| e.to_string()));
    }
    Error::Storage(e.to_string())
}

/// `?`-friendly conversion of rusqlite results.
pub trait DbResult<T> {
    fn db(self) -> Result<T>;
}

impl<T> DbResult<T> for std::result::Result<T, rusqlite::Error> {
    fn db(self) -> Result<T> {
        self.map_err(db_err)
    }
}

/// Lower-cased, trimmed key used for case-insensitive entity lookup (Unicode aware).
pub fn name_key(s: &str) -> String {
    s.trim().to_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    #[test]
    fn ts_roundtrip_and_order() {
        let times = [
            Utc.with_ymd_and_hms(1066, 10, 14, 9, 0, 0).unwrap(),
            Utc.with_ymd_and_hms(1969, 12, 31, 23, 59, 59).unwrap()
                + chrono::Duration::nanoseconds(999_999_999),
            Utc.with_ymd_and_hms(1970, 1, 1, 0, 0, 0).unwrap(),
            Utc::now(),
            Utc.with_ymd_and_hms(9999, 1, 1, 0, 0, 0).unwrap(),
            DateTime::<Utc>::MIN_UTC,
            DateTime::<Utc>::MAX_UTC,
        ];
        for t in &times {
            let s = ts(t);
            assert_eq!(s.len(), 23, "{s}");
            assert_eq!(parse_ts(&s).unwrap(), *t);
        }
        let mut sorted = times.to_vec();
        sorted.sort();
        let mut enc: Vec<String> = times.iter().map(ts).collect();
        enc.sort();
        let dec: Vec<_> = enc.iter().map(|s| parse_ts(s).unwrap()).collect();
        assert_eq!(dec, sorted);
    }

    #[test]
    fn blob_roundtrip() {
        let v = vec![1.0f32, -0.5, 3.25e-7, f32::MAX];
        assert_eq!(blob_to_vec(&vec_to_blob(&v)), v);
    }
}
