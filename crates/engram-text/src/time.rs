//! Natural-language time-expression parsing (`parse_time_range`) and loose date parsing
//! (`parse_date_loose`).
//!
//! # How `parse_time_range` works
//!
//! Every *atom* rule (ISO dates, month names, "last week", "3 days ago", weekdays, seasons, …) is
//! run over the whole query; each match is resolved against `reference` into a concrete span.
//! Compound forms ("between X and Y", "from X to Y", "since X", "before X", "after X", "until X")
//! are built on top of atoms. Among all accepted candidates the leftmost wins, ties broken by the
//! longest match and then by rule priority (compounds first).
//!
//! ## Ambiguous atoms need temporal context
//!
//! Bare years ("2023"), bare month names ("March", "may") and bare seasons ("fall") are common
//! non-temporal words/numbers ("Rust 2024 edition", "she may come", "I had a fall"). They only
//! count when one of these holds:
//! * the previous word (skipping one "the") is a temporal preposition: in, during, throughout,
//!   since, before, after, until, till, from, of, around, circa, over, year, between;
//! * they are inside a compound (`since 2023`, `between March and May`);
//! * a bare year is possessive (`2023's`), a bare month has a part prefix (`early March`);
//! * the query is "mostly about time": every other word is filler (what, happened, events, …).
//!
//! A bare year is additionally rejected when followed by a unit noun (`in 2000 lines`), or by
//! `-MM` / `:` / `.digit` (part of a date, time or decimal).
//!
//! ## Conventions
//! * Weeks start on Monday. Day-granular spans are `[00:00:00.000, 23:59:59.999]` UTC.
//! * "last week/month/year" are calendar units; "the past week", "past year", "the last week" and
//!   "in the last N days" are rolling windows `[start of (today − N units), reference]`.
//! * Bare weekday / month / month-day → most recent occurrence not after `reference` (today counts);
//!   "last <weekday|month>" → strictly before today / the current month; "next <…>" → strictly after.
//! * "N units ago" → the calendar day/week/month/year containing `reference − N units`.
//! * Seasons are meteorological (northern hemisphere): spring = Mar–May, summer = Jun–Aug,
//!   fall/autumn = Sep–Nov, winter Y = Dec Y – Feb Y+1.
//! * "since X" → [X.start, reference]; "after X" → [X.end + 1ms, open]; "before X" → [open,
//!   X.start − 1ms]; "until X" → [open, X.end].
//! * "recently"/"lately" → last 30 days; "the other day" → the 7 days before today.

use std::collections::HashMap;
use std::sync::LazyLock;

use chrono::{
    DateTime, Datelike, Days, Months, NaiveDate, NaiveDateTime, NaiveTime, TimeDelta, TimeZone, Utc,
};
use engram_types::TimeRange;
use regex::{Captures, Regex};

type Dt = DateTime<Utc>;
type Span = (Dt, Dt);

const MONTH: &str = "january|february|march|april|may|june|july|august|september|october|november|december|sept|jan|feb|mar|apr|jun|jul|aug|sep|oct|nov|dec";
const NUM: &str = r"[0-9]{1,6}|one|two|three|four|five|six|seven|eight|nine|ten|eleven|twelve|fifteen|twenty|thirty|a\s+couple(?:\s+of)?|couple(?:\s+of)?|a\s+few|few|several";
const NUM_A: &str = r"[0-9]{1,6}|one|two|three|four|five|six|seven|eight|nine|ten|eleven|twelve|fifteen|twenty|thirty|a\s+couple(?:\s+of)?|couple(?:\s+of)?|a\s+few|few|several|an|a";

fn re(p: &str) -> Regex {
    let p = p
        .replace("%MONTH%", MONTH)
        .replace("%NUMA%", NUM_A)
        .replace("%NUM%", NUM)
        .replace(r"\b", r"(?-u:\b)");
    Regex::new(&format!("(?i){p}"))
        .unwrap_or_else(|e| panic!("built-in time pattern failed to compile: {e}"))
}

// ---------------------------------------------------------------------------
// Date helpers (all checked; never panic)
// ---------------------------------------------------------------------------

fn end_time() -> NaiveTime {
    NaiveTime::from_hms_milli_opt(23, 59, 59, 999).unwrap_or(NaiveTime::MIN)
}

fn sod(d: NaiveDate) -> Dt {
    Utc.from_utc_datetime(&d.and_time(NaiveTime::MIN))
}

fn eod(d: NaiveDate) -> Dt {
    Utc.from_utc_datetime(&d.and_time(end_time()))
}

fn days_span(a: NaiveDate, b: NaiveDate) -> Option<Span> {
    Some((sod(a), eod(b)))
}

fn day_span(d: NaiveDate) -> Option<Span> {
    days_span(d, d)
}

fn add_days(d: NaiveDate, n: i64) -> Option<NaiveDate> {
    if n >= 0 {
        d.checked_add_days(Days::new(n as u64))
    } else {
        d.checked_sub_days(Days::new(n.unsigned_abs()))
    }
}

fn add_months(d: NaiveDate, n: i64) -> Option<NaiveDate> {
    let m = u32::try_from(n.unsigned_abs()).ok()?;
    if n >= 0 { d.checked_add_months(Months::new(m)) } else { d.checked_sub_months(Months::new(m)) }
}

fn shift_month(y: i32, m: u32, delta: i64) -> Option<(i32, u32)> {
    let idx = (y as i64).checked_mul(12)?.checked_add(m as i64 - 1)?.checked_add(delta)?;
    let ny = i32::try_from(idx.div_euclid(12)).ok()?;
    let nm = (idx.rem_euclid(12) + 1) as u32;
    Some((ny, nm))
}

fn last_day(y: i32, m: u32) -> Option<NaiveDate> {
    let (ny, nm) = shift_month(y, m, 1)?;
    NaiveDate::from_ymd_opt(ny, nm, 1)?.pred_opt()
}

fn month_span(y: i32, m: u32) -> Option<Span> {
    days_span(NaiveDate::from_ymd_opt(y, m, 1)?, last_day(y, m)?)
}

fn year_span(y: i32) -> Option<Span> {
    days_span(NaiveDate::from_ymd_opt(y, 1, 1)?, NaiveDate::from_ymd_opt(y, 12, 31)?)
}

fn years_span(a: i32, b: i32) -> Option<Span> {
    days_span(NaiveDate::from_ymd_opt(a, 1, 1)?, NaiveDate::from_ymd_opt(b, 12, 31)?)
}

fn monday_of(d: NaiveDate) -> Option<NaiveDate> {
    add_days(d, -(d.weekday().num_days_from_monday() as i64))
}

fn week_span(d: NaiveDate) -> Option<Span> {
    let mon = monday_of(d)?;
    days_span(mon, add_days(mon, 6)?)
}

fn ms(n: i64) -> Option<TimeDelta> {
    TimeDelta::try_milliseconds(n)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    Early,
    Mid,
    Late,
}

fn parse_part(s: Option<&str>) -> Option<Part> {
    match s?.to_ascii_lowercase().as_str() {
        "early" => Some(Part::Early),
        "mid" => Some(Part::Mid),
        "late" => Some(Part::Late),
        _ => None,
    }
}

fn month_part_span(y: i32, m: u32, part: Option<Part>) -> Option<Span> {
    let first = NaiveDate::from_ymd_opt(y, m, 1)?;
    let last = last_day(y, m)?;
    match part {
        None => days_span(first, last),
        Some(Part::Early) => days_span(first, NaiveDate::from_ymd_opt(y, m, 10)?),
        Some(Part::Mid) => days_span(NaiveDate::from_ymd_opt(y, m, 11)?, NaiveDate::from_ymd_opt(y, m, 20)?),
        Some(Part::Late) => days_span(NaiveDate::from_ymd_opt(y, m, 21)?, last),
    }
}

pub(crate) fn month_num(s: &str) -> Option<u32> {
    let l = s.to_ascii_lowercase();
    let p = l.get(..3)?;
    Some(match p {
        "jan" => 1,
        "feb" => 2,
        "mar" => 3,
        "apr" => 4,
        "may" => 5,
        "jun" => 6,
        "jul" => 7,
        "aug" => 8,
        "sep" => 9,
        "oct" => 10,
        "nov" => 11,
        "dec" => 12,
        _ => return None,
    })
}

fn parse_num(s: &str) -> Option<i64> {
    let l = s.to_ascii_lowercase();
    let l = l.split_whitespace().collect::<Vec<_>>().join(" ");
    if l.bytes().all(|b| b.is_ascii_digit()) {
        let n: i64 = l.parse().ok()?;
        return (n <= 100_000).then_some(n);
    }
    Some(match l.as_str() {
        "a" | "an" | "one" => 1,
        "two" | "a couple" | "a couple of" | "couple" | "couple of" => 2,
        "three" | "a few" | "few" | "several" => 3,
        "four" => 4,
        "five" => 5,
        "six" => 6,
        "seven" => 7,
        "eight" => 8,
        "nine" => 9,
        "ten" => 10,
        "eleven" => 11,
        "twelve" => 12,
        "fifteen" => 15,
        "twenty" => 20,
        "thirty" => 30,
        _ => return None,
    })
}

fn parse_i32(c: &Captures<'_>, name: &str) -> Option<i32> {
    c.name(name)?.as_str().parse().ok()
}

fn parse_u32(c: &Captures<'_>, name: &str) -> Option<u32> {
    c.name(name)?.as_str().parse().ok()
}

fn norm_ws(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ").to_ascii_lowercase()
}

/// Direction of a "last/this/next" style modifier.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Dir {
    Prev,
    This,
    Next,
    Rolling,
}

fn parse_dir(m: Option<&str>) -> Option<Dir> {
    let m = norm_ws(m?);
    Some(match m.as_str() {
        "this" | "current" => Dir::This,
        "last" | "previous" | "prior" | "this past" | "the previous" => Dir::Prev,
        "next" | "coming" | "the coming" | "the next" => Dir::Next,
        "past" | "the past" | "the last" => Dir::Rolling,
        _ => return None,
    })
}

// ---------------------------------------------------------------------------
// Atoms
// ---------------------------------------------------------------------------

/// A yearless month or month/day that can be re-anchored to another year ("between March and May
/// 2024").
#[derive(Clone, Copy, Debug)]
enum Reanchor {
    Month(u32, Option<Part>),
    MonthDay(u32, u32),
}

impl Reanchor {
    fn in_year(self, y: i32) -> Option<Span> {
        match self {
            Reanchor::Month(m, p) => month_part_span(y, m, p),
            Reanchor::MonthDay(m, d) => day_span(NaiveDate::from_ymd_opt(y, m, d)?),
        }
    }
}

#[derive(Clone, Debug)]
struct Atom {
    span: Span,
    reanchor: Option<Reanchor>,
    explicit_year: Option<i32>,
    /// Ambiguous bare word/number; only valid with temporal context (see module docs).
    needs_ctx: bool,
}

impl Atom {
    fn new(span: Span) -> Self {
        Atom { span, reanchor: None, explicit_year: None, needs_ctx: false }
    }
    fn year(mut self, y: i32) -> Self {
        self.explicit_year = Some(y);
        self
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ak {
    IsoDate,
    IsoMonth,
    UsDate,
    MonthDay,
    DayMonth,
    MonthYear,
    ModMonth,
    BareMonth,
    BareYear,
    Decade,
    Quarter,
    ModQuarter,
    RelDay,
    ModUnit,
    Rolling,
    Ago,
    FromNow,
    Recent,
    Weekday,
    Season,
    EarlierLater,
    OtherDay,
}

static RULES: LazyLock<Vec<(Ak, Regex)>> = LazyLock::new(|| {
    vec![
        (
            Ak::IsoDate,
            re(r"\b(?P<y>[0-9]{4})[-/.](?P<mo>[0-9]{1,2})[-/.](?P<d>[0-9]{1,2})(?:[t ][0-9]{1,2}:[0-9]{2}(?::[0-9]{2}(?:\.[0-9]+)?)?(?:z|[+-][0-9]{2}:?[0-9]{2})?)?\b"),
        ),
        (Ak::IsoMonth, re(r"\b(?P<y>[0-9]{4})-(?P<mo>[0-9]{2})\b")),
        (Ak::UsDate, re(r"\b(?P<a>[0-9]{1,2})/(?P<b>[0-9]{1,2})/(?P<y>[0-9]{4})\b")),
        (
            Ak::MonthDay,
            re(r"\b(?P<m>%MONTH%)\b\.?\s+(?:the\s+)?(?P<d>[0-9]{1,2})(?:st|nd|rd|th)?\b(?:,?\s+(?P<y>[0-9]{4})\b)?"),
        ),
        (
            Ak::DayMonth,
            re(r"\b(?:the\s+)?(?P<d>[0-9]{1,2})(?:st|nd|rd|th)?\s+(?:of\s+)?(?P<m>%MONTH%)\b\.?(?:,?\s+(?P<y>[0-9]{4})\b)?"),
        ),
        (
            Ak::MonthYear,
            re(r"\b(?:(?P<part>early|mid|late)(?:\s+|-))?(?P<m>%MONTH%)\b\.?,?\s+(?:of\s+)?(?P<y>[0-9]{4})\b"),
        ),
        (Ak::ModMonth, re(r"\b(?P<mod>this\s+past|last|this|next|past|coming)\s+(?P<m>%MONTH%)\b")),
        (Ak::BareMonth, re(r"\b(?:(?P<part>early|mid|late)(?:\s+|-))?(?P<m>%MONTH%)\b")),
        (Ak::BareYear, re(r"\b(?P<y>1[89][0-9]{2}|20[0-9]{2}|2100)\b(?P<poss>['’]s\b)?")),
        (
            Ak::Decade,
            re(r"\b(?:(?P<the>the)\s+)?(?:(?P<full>(?:1[89]|20)[0-9]0)|['’]?(?P<short>[0-9]0))['’]?s\b"),
        ),
        (
            Ak::Quarter,
            re(r"\b(?:q(?P<q>[1-4])|(?P<qw>first|second|third|fourth|1st|2nd|3rd|4th)\s+quarter)\b(?:\s+(?:of\s+)?(?P<y>[0-9]{4})\b)?"),
        ),
        (Ak::ModQuarter, re(r"\b(?P<mod>this|last|next|previous|current|past|coming)\s+quarter\b")),
        (
            Ak::RelDay,
            re(r"\b(?P<w>the\s+day\s+before\s+yesterday|the\s+day\s+after\s+tomorrow|today|tonight|yesterday|tomorrow|last\s+night|this\s+(?:morning|afternoon|evening))\b"),
        ),
        (
            Ak::ModUnit,
            re(r"\b(?:(?:in|over|during|within|for|throughout)\s+)?(?P<mod>the\s+past|the\s+last|the\s+previous|the\s+coming|the\s+next|this\s+past|this|last|next|past|previous|prior|coming|current)\s+(?P<u>weekend|week|month|year|decade)\b"),
        ),
        (
            Ak::Rolling,
            re(r"\b(?:(?:in|over|during|within|for|throughout)\s+)?(?:the\s+)?(?:last|past|previous|prior)\s+(?P<n>%NUM%)\s+(?P<u>minute|hour|day|week|month|year)s?\b"),
        ),
        (Ak::Ago, re(r"\b(?P<n>%NUMA%)\s+(?P<u>minute|hour|day|week|month|year|decade)s?\s+ago\b")),
        (
            Ak::FromNow,
            re(r"\b(?:in\s+(?P<n1>%NUMA%)\s+(?P<u1>day|week|month|year)s?|(?P<n2>%NUMA%)\s+(?P<u2>day|week|month|year)s?\s+from\s+now)\b"),
        ),
        (
            Ak::Recent,
            re(r"\b(?P<r>recently|lately|nowadays|these\s+days|of\s+late|in\s+recent\s+(?:days|weeks|times|months))\b"),
        ),
        (
            Ak::Weekday,
            re(r"\b(?:(?P<mod>this\s+past|last|this|next|past|previous|coming)\s+)?(?P<wd>monday|tuesday|wednesday|thursday|friday|saturday|sunday)\b"),
        ),
        (
            Ak::Season,
            re(r"\b(?:(?P<mod>this\s+past|last|this|next|past|previous|coming)\s+)?(?P<s>spring|summer|autumn|fall|winter)\b(?:\s+(?:of\s+)?(?P<y>[0-9]{4})\b)?"),
        ),
        (
            Ak::EarlierLater,
            re(r"\b(?P<el>earlier|later)\s+(?:(?:this|in\s+the)\s+(?P<u>week|month|year)|(?P<today>today))\b"),
        ),
        (Ak::OtherDay, re(r"\bthe\s+other\s+day\b")),
    ]
});

static RANGE_RE: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:between|from)\s+"));
static CONNECT_RE: LazyLock<Regex> =
    LazyLock::new(|| re(r"^(?:\s+(?:and|to|until|till|through|thru)\s+|\s*[-–—]\s*)"));
static BOUND_RE: LazyLock<Regex> =
    LazyLock::new(|| re(r"\b(?P<kw>since|after|before|until|till|up\s+until|prior\s+to)\s+"));

/// Most recent `(y, m, d)` not after `today`, trying earlier years (Feb 29 needs a leap year).
fn most_recent_day(m: u32, d: u32, today: NaiveDate) -> Option<NaiveDate> {
    (0..9).find_map(|back| {
        let date = NaiveDate::from_ymd_opt(today.year().checked_sub(back)?, m, d)?;
        (date <= today).then_some(date)
    })
}

fn season_start_month(s: &str) -> Option<u32> {
    Some(match s.to_ascii_lowercase().as_str() {
        "spring" => 3,
        "summer" => 6,
        "fall" | "autumn" => 9,
        "winter" => 12,
        _ => return None,
    })
}

fn season_span(start_month: u32, y: i32) -> Option<Span> {
    let first = NaiveDate::from_ymd_opt(y, start_month, 1)?;
    let (ey, em) = shift_month(y, start_month, 2)?;
    days_span(first, last_day(ey, em)?)
}

fn unit_rolling_start(today: NaiveDate, unit: &str, n: i64) -> Option<NaiveDate> {
    match unit {
        "day" => add_days(today, -n),
        "week" => add_days(today, -n.checked_mul(7)?),
        "month" => add_months(today, -n),
        "year" => add_months(today, -n.checked_mul(12)?),
        "decade" => add_months(today, -n.checked_mul(120)?),
        _ => None,
    }
}

/// The calendar unit containing `today + offset units`.
fn unit_at(today: NaiveDate, unit: &str, offset: i64) -> Option<Span> {
    match unit {
        "day" => day_span(add_days(today, offset)?),
        "week" => week_span(add_days(today, offset.checked_mul(7)?)?),
        "weekend" => {
            let sat = add_days(monday_of(today)?, 5i64.checked_add(offset.checked_mul(7)?)?)?;
            days_span(sat, add_days(sat, 1)?)
        }
        "month" => {
            let (y, m) = shift_month(today.year(), today.month(), offset)?;
            month_span(y, m)
        }
        "year" => year_span(today.year().checked_add(i32::try_from(offset).ok()?)?),
        "decade" => {
            let d0 = today.year() - today.year().rem_euclid(10);
            let d0 = d0.checked_add(i32::try_from(offset.checked_mul(10)?).ok()?)?;
            years_span(d0, d0.checked_add(9)?)
        }
        _ => None,
    }
}

fn resolve(kind: Ak, c: &Captures<'_>, hay: &str, r: Dt) -> Option<Atom> {
    let today = r.date_naive();
    let whole = c.get(0)?;
    match kind {
        Ak::IsoDate => {
            let y = parse_i32(c, "y")?;
            let d = NaiveDate::from_ymd_opt(y, parse_u32(c, "mo")?, parse_u32(c, "d")?)?;
            Some(Atom::new(day_span(d)?).year(y))
        }
        Ak::IsoMonth => {
            let after = &hay[whole.end()..];
            if after.starts_with('-') && after[1..].starts_with(|ch: char| ch.is_ascii_digit()) {
                return None; // invalid full date like 2024-02-30
            }
            let y = parse_i32(c, "y")?;
            Some(Atom::new(month_span(y, parse_u32(c, "mo")?)?).year(y))
        }
        Ak::UsDate => {
            let (a, b, y) = (parse_u32(c, "a")?, parse_u32(c, "b")?, parse_i32(c, "y")?);
            let d = NaiveDate::from_ymd_opt(y, a, b).or_else(|| NaiveDate::from_ymd_opt(y, b, a))?;
            Some(Atom::new(day_span(d)?).year(y))
        }
        Ak::MonthDay | Ak::DayMonth => {
            let m = month_num(c.name("m")?.as_str())?;
            let d = parse_u32(c, "d")?;
            if let Some(y) = parse_i32(c, "y") {
                return Some(Atom::new(day_span(NaiveDate::from_ymd_opt(y, m, d)?)?).year(y));
            }
            NaiveDate::from_ymd_opt(2000, m, d)?; // valid day-of-month in some year
            let date = most_recent_day(m, d, today)?;
            let mut a = Atom::new(day_span(date)?);
            a.reanchor = Some(Reanchor::MonthDay(m, d));
            Some(a)
        }
        Ak::MonthYear => {
            let m = month_num(c.name("m")?.as_str())?;
            let y = parse_i32(c, "y")?;
            let part = parse_part(c.name("part").map(|x| x.as_str()));
            Some(Atom::new(month_part_span(y, m, part)?).year(y))
        }
        Ak::ModMonth => {
            let m = month_num(c.name("m")?.as_str())?;
            let cur = today.month();
            let y = today.year();
            let year = match parse_dir(c.name("mod").map(|x| x.as_str()))? {
                Dir::Prev | Dir::Rolling => if m < cur { y } else { y - 1 },
                Dir::This => y,
                Dir::Next => if m > cur { y } else { y + 1 },
            };
            Some(Atom::new(month_span(year, m)?).year(year))
        }
        Ak::BareMonth => {
            let m = month_num(c.name("m")?.as_str())?;
            let part = parse_part(c.name("part").map(|x| x.as_str()));
            let y = if m <= today.month() { today.year() } else { today.year() - 1 };
            let mut a = Atom::new(month_part_span(y, m, part)?);
            a.reanchor = Some(Reanchor::Month(m, part));
            a.needs_ctx = part.is_none();
            Some(a)
        }
        Ak::BareYear => {
            let y = parse_i32(c, "y")?;
            let after = &hay[whole.end()..];
            if bare_year_blocked(after) {
                return None;
            }
            let mut a = Atom::new(year_span(y)?).year(y);
            a.needs_ctx = c.name("poss").is_none();
            Some(a)
        }
        Ak::Decade => {
            let start = if let Some(f) = c.name("full") {
                f.as_str().parse::<i32>().ok()?
            } else {
                c.name("the")?; // "the 90s" — a bare "90s" is too ambiguous (ages, speeds)
                let short: i32 = c.name("short")?.as_str().parse().ok()?;
                if 2000 + short <= today.year() { 2000 + short } else { 1900 + short }
            };
            Some(Atom::new(years_span(start, start + 9)?))
        }
        Ak::Quarter => {
            let q: u32 = if let Some(q) = c.name("q") {
                q.as_str().parse().ok()?
            } else {
                match c.name("qw")?.as_str().to_ascii_lowercase().as_str() {
                    "first" | "1st" => 1,
                    "second" | "2nd" => 2,
                    "third" | "3rd" => 3,
                    _ => 4,
                }
            };
            let first_month = 3 * (q - 1) + 1;
            let y = match parse_i32(c, "y") {
                Some(y) => y,
                None => {
                    if NaiveDate::from_ymd_opt(today.year(), first_month, 1)? <= today {
                        today.year()
                    } else {
                        today.year() - 1
                    }
                }
            };
            let (ey, em) = shift_month(y, first_month, 2)?;
            Some(Atom::new(days_span(NaiveDate::from_ymd_opt(y, first_month, 1)?, last_day(ey, em)?)?))
        }
        Ak::ModQuarter => {
            let offset = match parse_dir(c.name("mod").map(|x| x.as_str()))? {
                Dir::Prev | Dir::Rolling => -1,
                Dir::This => 0,
                Dir::Next => 1,
            };
            let q_first = 3 * ((today.month() - 1) / 3) + 1;
            let (y, m) = shift_month(today.year(), q_first, offset * 3)?;
            let (ey, em) = shift_month(y, m, 2)?;
            Some(Atom::new(days_span(NaiveDate::from_ymd_opt(y, m, 1)?, last_day(ey, em)?)?))
        }
        Ak::RelDay => {
            let w = norm_ws(c.name("w")?.as_str());
            let off = match w.as_str() {
                "the day before yesterday" => -2,
                "yesterday" | "last night" => -1,
                "tomorrow" => 1,
                "the day after tomorrow" => 2,
                _ => 0, // today, tonight, this morning/afternoon/evening
            };
            Some(Atom::new(day_span(add_days(today, off)?)?))
        }
        Ak::ModUnit => {
            let unit = c.name("u")?.as_str().to_ascii_lowercase();
            let dir = parse_dir(c.name("mod").map(|x| x.as_str()))?;
            let span = match dir {
                Dir::Rolling if unit != "weekend" => (sod(unit_rolling_start(today, &unit, 1)?), r),
                Dir::Rolling | Dir::Prev => unit_at(today, &unit, -1)?,
                Dir::This => unit_at(today, &unit, 0)?,
                Dir::Next => unit_at(today, &unit, 1)?,
            };
            Some(Atom::new(span))
        }
        Ak::Rolling => {
            let n = parse_num(c.name("n")?.as_str())?;
            let unit = c.name("u")?.as_str().to_ascii_lowercase();
            let start = match unit.as_str() {
                "minute" => r.checked_sub_signed(TimeDelta::try_minutes(n)?)?,
                "hour" => r.checked_sub_signed(TimeDelta::try_hours(n)?)?,
                u => sod(unit_rolling_start(today, u, n)?),
            };
            Some(Atom::new((start, r)))
        }
        Ak::Ago => {
            let n = parse_num(c.name("n")?.as_str())?;
            let unit = c.name("u")?.as_str().to_ascii_lowercase();
            let span = match unit.as_str() {
                "minute" | "hour" => {
                    let step =
                        if unit == "minute" { TimeDelta::try_minutes(1)? } else { TimeDelta::try_hours(1)? };
                    let t = r.checked_sub_signed(step.checked_mul(i32::try_from(n).ok()?)?)?;
                    (t.checked_sub_signed(step)?, t.checked_add_signed(step)?.min(r))
                }
                "day" => day_span(add_days(today, -n)?)?,
                "week" => week_span(add_days(today, -n.checked_mul(7)?)?)?,
                "month" => {
                    let (y, m) = shift_month(today.year(), today.month(), -n)?;
                    month_span(y, m)?
                }
                "year" => year_span(today.year().checked_sub(i32::try_from(n).ok()?)?)?,
                "decade" => unit_at(today, "decade", -n)?,
                _ => return None,
            };
            Some(Atom::new(span))
        }
        Ak::FromNow => {
            let n = parse_num(c.name("n1").or_else(|| c.name("n2"))?.as_str())?;
            let unit = c.name("u1").or_else(|| c.name("u2"))?.as_str().to_ascii_lowercase();
            Some(Atom::new(unit_at(today, &unit, n)?))
        }
        Ak::Recent => {
            let w = norm_ws(c.name("r")?.as_str());
            let days = if w.ends_with("months") { 90 } else { 30 };
            Some(Atom::new((sod(add_days(today, -days)?), r)))
        }
        Ak::Weekday => {
            let wd = match c.name("wd")?.as_str().to_ascii_lowercase().as_str() {
                "monday" => 0,
                "tuesday" => 1,
                "wednesday" => 2,
                "thursday" => 3,
                "friday" => 4,
                "saturday" => 5,
                _ => 6,
            };
            let cur = today.weekday().num_days_from_monday() as i64;
            let date = match c.name("mod").map(|m| parse_dir(Some(m.as_str()))) {
                None => add_days(today, -(cur - wd).rem_euclid(7))?,
                Some(None) => return None,
                Some(Some(Dir::Prev | Dir::Rolling)) => {
                    let back = (cur - wd).rem_euclid(7);
                    add_days(today, -(if back == 0 { 7 } else { back }))?
                }
                Some(Some(Dir::This)) => add_days(monday_of(today)?, wd)?,
                Some(Some(Dir::Next)) => {
                    let fwd = (wd - cur).rem_euclid(7);
                    add_days(today, if fwd == 0 { 7 } else { fwd })?
                }
            };
            Some(Atom::new(day_span(date)?))
        }
        Ak::Season => {
            let sm = season_start_month(c.name("s")?.as_str())?;
            if let Some(y) = parse_i32(c, "y") {
                return Some(Atom::new(season_span(sm, y)?).year(y));
            }
            let y = today.year();
            let cands: Vec<(i32, Span)> =
                (y - 2..=y + 1).filter_map(|yy| Some((yy, season_span(sm, yy)?))).collect();
            let dir = match c.name("mod") {
                None => None,
                Some(m) => Some(parse_dir(Some(m.as_str()))?),
            };
            let span = match dir {
                None => cands.iter().rev().find(|(_, s)| s.0 <= r)?.1,
                Some(Dir::Prev | Dir::Rolling) => cands.iter().rev().find(|(_, s)| s.1 < r)?.1,
                Some(Dir::This) => cands
                    .iter()
                    .find(|(_, s)| s.0 <= r && r <= s.1)
                    .or_else(|| cands.iter().find(|(yy, _)| *yy == y))?
                    .1,
                Some(Dir::Next) => cands.iter().find(|(_, s)| s.0 > r)?.1,
            };
            let mut a = Atom::new(span);
            a.needs_ctx = dir.is_none();
            Some(a)
        }
        Ak::EarlierLater => {
            let earlier = c.name("el")?.as_str().eq_ignore_ascii_case("earlier");
            let unit = match c.name("u") {
                Some(u) => unit_at(today, &u.as_str().to_ascii_lowercase(), 0)?,
                None => day_span(today)?,
            };
            Some(Atom::new(if earlier { (unit.0, r) } else { (r, unit.1) }))
        }
        Ak::OtherDay => Some(Atom::new(days_span(add_days(today, -7)?, add_days(today, -1)?)?)),
    }
}

const YEAR_UNIT_WORDS: &[&str] = &[
    "lines", "line", "words", "items", "people", "persons", "users", "ms", "milliseconds", "seconds",
    "minutes", "hours", "days", "weeks", "months", "years", "times", "steps", "rows", "tokens", "bytes",
    "kb", "mb", "gb", "dollars", "euros", "usd", "eur", "units", "calories", "kcal", "pages", "miles",
    "km", "meters", "metres", "feet", "points", "files", "records", "characters", "chars", "employees",
    "copies", "votes", "cars", "rpm", "lbs", "kg", "pounds", "ft",
];

/// True if what follows a 4-digit number shows it is not a year.
fn bare_year_blocked(after: &str) -> bool {
    let b = after.as_bytes();
    let digit = |i: usize| b.get(i).is_some_and(|c| c.is_ascii_digit());
    match b.first() {
        // "-MM" / "/MM": part of a date (but "2020-2022" is a year range).
        Some(b'-' | b'/') if digit(1) && !(digit(2) && digit(3)) => return true,
        // time, decimal, thousands separator
        Some(b':' | b'.' | b',') if digit(1) => return true,
        _ => {}
    }
    let rest = after.trim_start();
    if rest.starts_with('%') {
        return true;
    }
    let next_word: String =
        rest.chars().take_while(|ch| ch.is_alphanumeric()).take(20).collect::<String>().to_lowercase();
    YEAR_UNIT_WORDS.contains(&next_word.as_str())
}

const CTX_WORDS: &[&str] = &[
    "in", "during", "throughout", "since", "before", "after", "until", "till", "from", "of", "around",
    "circa", "over", "year", "between",
];

const FILLER_WORDS: &[&str] = &[
    "what", "whats", "happened", "happen", "events", "event", "memories", "memory", "show", "me", "list",
    "all", "everything", "things", "stuff", "in", "during", "the", "year", "did", "i", "we", "you", "do",
    "of", "from", "for", "about", "tell", "anything", "any", "my", "our", "s",
];

fn prev_word_is_ctx(hay: &str, start: usize) -> bool {
    let mut words = hay[..start].split(|ch: char| !ch.is_alphanumeric()).filter(|w| !w.is_empty()).rev();
    let mut w = words.next();
    if w.is_some_and(|w| w.eq_ignore_ascii_case("the")) {
        w = words.next();
    }
    w.is_some_and(|w| CTX_WORDS.iter().any(|c| w.eq_ignore_ascii_case(c)))
}

fn mostly_time(hay: &str, start: usize, end: usize) -> bool {
    if hay.len() > 200 {
        return false;
    }
    let outside = format!("{} {}", &hay[..start], &hay[end..]);
    outside
        .split(|ch: char| !ch.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .all(|w| FILLER_WORDS.iter().any(|f| w.eq_ignore_ascii_case(f)))
}

struct Cand {
    start: usize,
    end: usize,
    prio: usize,
    atom: Atom,
}

fn collect_atoms(q: &str, r: Dt) -> Vec<Cand> {
    let mut out = Vec::new();
    for (prio, (kind, rx)) in RULES.iter().enumerate() {
        for caps in rx.captures_iter(q) {
            let Some(m) = caps.get(0) else { continue };
            if let Some(atom) = resolve(*kind, &caps, q, r) {
                out.push(Cand { start: m.start(), end: m.end(), prio, atom });
            }
        }
    }
    out
}

fn longest_at<'a>(cands: &'a [Cand], idx: &HashMap<usize, Vec<usize>>, pos: usize) -> Option<&'a Cand> {
    idx.get(&pos)?
        .iter()
        .map(|&i| &cands[i])
        .max_by(|a, b| a.end.cmp(&b.end).then(b.prio.cmp(&a.prio)))
}

fn year_of(d: Dt) -> i32 {
    d.year()
}

/// Resolve "between X and Y", re-anchoring yearless sides to the other side's explicit year.
fn combine_between(x: &Atom, y: &Atom) -> Option<Span> {
    let mut xs = x.span;
    let mut ys = y.span;
    if x.explicit_year.is_none()
        && let (Some(ra), Some(yr)) = (x.reanchor, y.explicit_year)
    {
        xs = ra.in_year(yr)?;
    }
    if y.explicit_year.is_none()
        && let (Some(ra), Some(yr)) = (y.reanchor, x.explicit_year)
    {
        ys = ra.in_year(yr)?;
    }
    if xs.0 > ys.0 {
        if x.explicit_year.is_none()
            && let Some(ra) = x.reanchor
            && let Some(s) = ra.in_year(year_of(xs.0) - 1)
            && s.0 <= ys.0
        {
            xs = s;
        } else if y.explicit_year.is_none()
            && let Some(ra) = y.reanchor
            && let Some(s) = ra.in_year(year_of(ys.0) + 1)
            && s.0 >= xs.0
        {
            ys = s;
        }
    }
    Some((xs.0.min(ys.0), xs.1.max(ys.1)))
}

pub(crate) fn parse_time_range(query: &str, reference: Dt) -> Option<TimeRange> {
    if query.trim().is_empty() {
        return None;
    }
    let cands = collect_atoms(query, reference);
    let mut idx: HashMap<usize, Vec<usize>> = HashMap::new();
    for (i, c) in cands.iter().enumerate() {
        idx.entry(c.start).or_default().push(i);
    }

    // (start, end, prio, range start, range end)
    type Best = (usize, usize, usize, Option<Dt>, Option<Dt>);
    let mut best: Option<Best> = None;
    let mut consider = |cand: Best| {
        let better = match &best {
            None => true,
            Some(b) => (cand.0, std::cmp::Reverse(cand.1), cand.2) < (b.0, std::cmp::Reverse(b.1), b.2),
        };
        if better {
            best = Some(cand);
        }
    };

    for m in RANGE_RE.find_iter(query) {
        let Some(x) = longest_at(&cands, &idx, m.end()) else { continue };
        let Some(conn) = CONNECT_RE.find(&query[x.end..]) else { continue };
        let Some(y) = longest_at(&cands, &idx, x.end + conn.end()) else { continue };
        if let Some((s, e)) = combine_between(&x.atom, &y.atom) {
            consider((m.start(), y.end, 0, Some(s), Some(e)));
        }
    }

    for caps in BOUND_RE.captures_iter(query) {
        let (Some(m), Some(kw)) = (caps.get(0), caps.name("kw")) else { continue };
        let Some(x) = longest_at(&cands, &idx, m.end()) else { continue };
        let (xs, xe) = x.atom.span;
        let (s, e) = match norm_ws(kw.as_str()).as_str() {
            "since" => (Some(xs), Some(if reference >= xs { reference } else { xe })),
            "after" => (xe.checked_add_signed(ms(1)?), None),
            "before" | "prior to" => (None, xs.checked_sub_signed(ms(1)?)),
            _ => (None, Some(xe)), // until, till, up until
        };
        if s.is_none() && e.is_none() {
            continue;
        }
        consider((m.start(), x.end, 1, s, e));
    }

    for c in &cands {
        if c.atom.needs_ctx && !prev_word_is_ctx(query, c.start) && !mostly_time(query, c.start, c.end) {
            continue;
        }
        consider((c.start, c.end, 2 + c.prio, Some(c.atom.span.0), Some(c.atom.span.1)));
    }

    let (s, e, _, start, end) = best?;
    Some(TimeRange { start, end, expression: Some(query[s..e].to_string()) })
}

// ---------------------------------------------------------------------------
// parse_date_loose
// ---------------------------------------------------------------------------

static LOOSE_MDY: LazyLock<Regex> = LazyLock::new(|| {
    re(r"^(?P<m>%MONTH%)\.?\s+(?P<d>[0-9]{1,2})(?:st|nd|rd|th)?,?\s+(?P<y>[0-9]{1,4})$")
});
static LOOSE_DMY: LazyLock<Regex> = LazyLock::new(|| {
    re(r"^(?P<d>[0-9]{1,2})(?:st|nd|rd|th)?\s+(?:of\s+)?(?P<m>%MONTH%)\.?,?\s+(?P<y>[0-9]{1,4})$")
});
static LOOSE_MY: LazyLock<Regex> =
    LazyLock::new(|| re(r"^(?P<m>%MONTH%)\.?,?\s+(?:of\s+)?(?P<y>[0-9]{1,4})$"));
static LOOSE_YM: LazyLock<Regex> = LazyLock::new(|| re(r"^(?P<y>[0-9]{4})[-/](?P<m>[0-9]{1,2})$"));
static LOOSE_Y: LazyLock<Regex> = LazyLock::new(|| re(r"^(?P<y>[0-9]{4})$"));
static LEADING_WEEKDAY: LazyLock<Regex> = LazyLock::new(|| {
    re(r"^(?:mon|tue|tues|wed|thu|thur|thurs|fri|sat|sun)(?:day|nesday|sday|urday)?\.?,?\s+")
});

pub(crate) fn parse_date_loose(s: &str) -> Option<Span> {
    let t = s.trim().trim_matches(|ch: char| ch == '"' || ch == '\'' || ch == '`').trim();
    if t.is_empty() || t.len() > 100 {
        return None;
    }
    let lower = t.to_ascii_lowercase();
    if matches!(lower.as_str(), "null" | "unknown" | "none" | "n/a" | "na" | "nil" | "undefined" | "-") {
        return None;
    }
    if let Ok(dt) = DateTime::parse_from_rfc3339(t) {
        let u = dt.with_timezone(&Utc);
        return Some((u, u));
    }
    if let Ok(dt) = DateTime::parse_from_rfc2822(t) {
        let u = dt.with_timezone(&Utc);
        return Some((u, u));
    }
    for fmt in ["%Y-%m-%dT%H:%M:%S%.f%:z", "%Y-%m-%dT%H:%M%:z", "%Y-%m-%d %H:%M:%S%.f%:z", "%Y-%m-%d %H:%M%:z"] {
        if let Ok(dt) = DateTime::parse_from_str(t, fmt) {
            let u = dt.with_timezone(&Utc);
            return Some((u, u));
        }
    }
    let naive = t.strip_suffix(['Z', 'z']).unwrap_or(t);
    let naive = naive.strip_suffix(" UTC").or_else(|| naive.strip_suffix(" utc")).unwrap_or(naive);
    for fmt in ["%Y-%m-%dT%H:%M:%S%.f", "%Y-%m-%dT%H:%M", "%Y-%m-%d %H:%M:%S%.f", "%Y-%m-%d %H:%M"] {
        if let Ok(ndt) = NaiveDateTime::parse_from_str(naive, fmt) {
            let u = Utc.from_utc_datetime(&ndt);
            return Some((u, u));
        }
    }
    for fmt in ["%Y-%m-%d", "%Y/%m/%d"] {
        if let Ok(d) = NaiveDate::parse_from_str(t, fmt) {
            return day_span(d);
        }
    }
    if let Some(c) = LOOSE_YM.captures(t) {
        return month_span(parse_i32(&c, "y")?, parse_u32(&c, "m")?);
    }
    if let Some(c) = LOOSE_Y.captures(t) {
        return year_span(parse_i32(&c, "y")?);
    }
    let t = LEADING_WEEKDAY.find(t).map(|m| &t[m.end()..]).unwrap_or(t);
    if let Some(c) = LOOSE_MDY.captures(t).or_else(|| LOOSE_DMY.captures(t)) {
        let m = month_num(c.name("m")?.as_str())?;
        return day_span(NaiveDate::from_ymd_opt(parse_i32(&c, "y")?, m, parse_u32(&c, "d")?)?);
    }
    if let Some(c) = LOOSE_MY.captures(t) {
        let m = month_num(c.name("m")?.as_str())?;
        return month_span(parse_i32(&c, "y")?, m);
    }
    None
}
