//! Inline resolution of relative day expressions for the fact-extraction prompt.
//!
//! Small models are unreliable at weekday arithmetic even with a lookup table ("We opened on
//! Saturday", said on a Tuesday, became the Monday). Writing the resolved date right next to the
//! phrase — `on Saturday [= 2026-10-03 if past, 2026-10-10 if upcoming]` — turns the task into
//! copying. Only the text sent to the LLM is annotated; stored documents keep the original.

use std::sync::LazyLock;

use chrono::{DateTime, Datelike, Duration, NaiveDate, Utc, Weekday};
use regex::{Captures, Regex};

const WEEKDAYS: &str = "monday|tuesday|wednesday|thursday|friday|saturday|sunday";

static PATTERN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(
        r"(?ix)\b(?:
            (?P<simple>yesterday|today|tonight|tomorrow|the\s+day\s+before\s+yesterday|the\s+day\s+after\s+tomorrow)
          | (?P<dir>last|next|this\s+past|this\s+coming|this)\s+(?P<dirday>{WEEKDAYS})
          | (?P<dirweek>last|next|this)\s+(?P<unit>week(?:end)?)
          | (?P<n>\d+|a|an|one|two|three|four|five|six|seven|eight|nine|ten)\s+(?P<nunit>days?|weeks?)\s+(?P<agodir>ago|from\s+now)
          | in\s+(?P<inn>\d+|a|an|one|two|three|four|five|six|seven|eight|nine|ten)\s+(?P<inunit>days?|weeks?)
          | (?P<prep>on|since|by|until|till)\s+(?P<bareday>{WEEKDAYS})
        )\b"
    ))
    .expect("valid regex")
});

fn weekday(s: &str) -> Option<Weekday> {
    s.to_ascii_lowercase().parse::<Weekday>().ok()
}

fn number(s: &str) -> Option<i64> {
    Some(match s.to_ascii_lowercase().as_str() {
        "a" | "an" | "one" => 1,
        "two" => 2,
        "three" => 3,
        "four" => 4,
        "five" => 5,
        "six" => 6,
        "seven" => 7,
        "eight" => 8,
        "nine" => 9,
        "ten" => 10,
        n => n.parse().ok().filter(|n| (0..=366).contains(n))?,
    })
}

/// Most recent `wd` strictly before `today`.
fn prev(today: NaiveDate, wd: Weekday) -> NaiveDate {
    let back = (today.weekday().num_days_from_monday() as i64 - wd.num_days_from_monday() as i64).rem_euclid(7);
    today - Duration::days(if back == 0 { 7 } else { back })
}

/// Next `wd` strictly after `today`.
fn next(today: NaiveDate, wd: Weekday) -> NaiveDate {
    let fwd = (wd.num_days_from_monday() as i64 - today.weekday().num_days_from_monday() as i64).rem_euclid(7);
    today + Duration::days(if fwd == 0 { 7 } else { fwd })
}

fn monday(d: NaiveDate) -> NaiveDate {
    d - Duration::days(d.weekday().num_days_from_monday() as i64)
}

fn resolve(c: &Captures<'_>, today: NaiveDate) -> Option<String> {
    let d = |x: NaiveDate| x.format("%Y-%m-%d").to_string();
    if let Some(m) = c.name("simple") {
        let s = m.as_str().to_ascii_lowercase();
        let off = if s.contains("before") {
            -2
        } else if s.contains("after") {
            2
        } else {
            match s.as_str() {
                "yesterday" => -1,
                "tomorrow" => 1,
                _ => 0,
            }
        };
        return Some(d(today + Duration::days(off)));
    }
    if let (Some(dir), Some(day)) = (c.name("dir"), c.name("dirday")) {
        let wd = weekday(day.as_str())?;
        let dir = dir.as_str().to_ascii_lowercase();
        return Some(match dir.split_whitespace().collect::<Vec<_>>().as_slice() {
            ["last"] | ["this", "past"] => d(prev(today, wd)),
            ["next"] | ["this", "coming"] => d(next(today, wd)),
            // "this Friday": the one in the current week, whichever side of today it falls on.
            _ => {
                let x = monday(today) + Duration::days(wd.num_days_from_monday() as i64);
                if x == today { d(x) } else { format!("{} ({})", d(x), if x < today { "earlier this week" } else { "later this week" }) }
            }
        });
    }
    if let (Some(dir), Some(unit)) = (c.name("dirweek"), c.name("unit")) {
        let shift = match dir.as_str().to_ascii_lowercase().as_str() {
            "last" => -7,
            "next" => 7,
            _ => 0,
        };
        let mon = monday(today) + Duration::days(shift);
        return Some(if unit.as_str().eq_ignore_ascii_case("weekend") {
            format!("{} to {}", d(mon + Duration::days(5)), d(mon + Duration::days(6)))
        } else {
            format!("{} to {}", d(mon), d(mon + Duration::days(6)))
        });
    }
    let span = |n: &str, unit: &str, sign: i64| -> Option<String> {
        let n = number(n)?;
        let days = if unit.to_ascii_lowercase().starts_with("week") { n * 7 } else { n };
        Some(d(today + Duration::days(sign * days)))
    };
    if let (Some(n), Some(unit), Some(dir)) = (c.name("n"), c.name("nunit"), c.name("agodir")) {
        let sign = if dir.as_str().eq_ignore_ascii_case("ago") { -1 } else { 1 };
        return span(n.as_str(), unit.as_str(), sign);
    }
    if let (Some(n), Some(unit)) = (c.name("inn"), c.name("inunit")) {
        return span(n.as_str(), unit.as_str(), 1);
    }
    if let Some(day) = c.name("bareday") {
        let wd = weekday(day.as_str())?;
        if today.weekday() == wd {
            return Some(format!("{} if today, {} if past, {} if upcoming", d(today), d(prev(today, wd)), d(next(today, wd))));
        }
        return Some(format!("{} if past, {} if upcoming", d(prev(today, wd)), d(next(today, wd))));
    }
    None
}

/// Append `[= YYYY-MM-DD]` after relative day expressions ("yesterday", "last Monday", "on
/// Saturday", "3 days ago", "next week", …), resolved against `reference`.
pub fn annotate_relative_dates(text: &str, reference: DateTime<Utc>) -> String {
    let today = reference.date_naive();
    PATTERN
        .replace_all(text, |c: &Captures<'_>| {
            let m = c.get(0).map_or("", |m| m.as_str());
            match resolve(c, today) {
                Some(r) => format!("{m} [= {r}]"),
                None => m.to_string(),
            }
        })
        .into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(s: &str) -> DateTime<Utc> {
        s.parse().unwrap()
    }

    #[test]
    fn annotates_relative_days() {
        let tue = at("2026-10-06T21:20:00Z");
        let a = |s: &str| annotate_relative_dates(s, tue);
        assert_eq!(a("We opened Round Rock on Saturday!!"), "We opened Round Rock on Saturday [= 2026-10-03 if past, 2026-10-10 if upcoming]!!");
        assert_eq!(a("yesterday and tomorrow"), "yesterday [= 2026-10-05] and tomorrow [= 2026-10-07]");
        assert_eq!(a("last Monday"), "last Monday [= 2026-10-05]");
        assert_eq!(a("last Tuesday"), "last Tuesday [= 2026-09-29]");
        assert_eq!(a("next Tuesday"), "next Tuesday [= 2026-10-13]");
        assert_eq!(a("this Friday"), "this Friday [= 2026-10-09 (later this week)]");
        assert_eq!(a("last week"), "last week [= 2026-09-28 to 2026-10-04]");
        assert_eq!(a("last weekend"), "last weekend [= 2026-10-03 to 2026-10-04]");
        assert_eq!(a("3 days ago"), "3 days ago [= 2026-10-03]");
        assert_eq!(a("two weeks from now"), "two weeks from now [= 2026-10-20]");
        assert_eq!(a("in a week"), "in a week [= 2026-10-13]");
        assert_eq!(a("on Tuesday"), "on Tuesday [= 2026-10-06 if today, 2026-09-29 if past, 2026-10-13 if upcoming]");
        // Untouched: no relative expression, and words merely containing one.
        assert_eq!(a("Saturdays are busy; todays_special"), "Saturdays are busy; todays_special");
        assert_eq!(a("Ship by 2026-10-03."), "Ship by 2026-10-03.");
    }
}
