#![allow(clippy::unwrap_used)]

use super::*;
use chrono::{NaiveDate, TimeZone};
use engram_types::{Error, Role};

// ===========================================================================
// Redaction
// ===========================================================================

fn redactor(pii: bool) -> Redactor {
    Redactor::new(&RedactionConfig { mode: RedactionMode::Redact, pii, custom_patterns: vec![] }).unwrap()
}

fn kinds(r: &Redactor, text: &str) -> Vec<String> {
    r.scan(text).into_iter().map(|h| h.kind).collect()
}

fn x(n: usize) -> String {
    "x".repeat(n)
}

fn secret_positives() -> Vec<(&'static str, String)> {
    vec![
        ("aws_access_key", "my key is AKIAIOSFODNN7EXAMPLE ok".into()),
        ("aws_secret_key", "aws_secret_access_key = wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLEKEY".into()),
        ("aws_secret_key", "AWS_SECRET_KEY: \"wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLEKEY\"".into()),
        ("github_token", format!("token ghp_{} here", x(36))),
        ("github_token", format!("gho_{}", "0a".repeat(18))),
        ("github_token", format!("github_pat_{}_{}", "0".repeat(22), x(59))),
        ("gitlab_token", format!("glpat-{}", x(20))),
        ("openai_api_key", "OPENAI key sk-proj-a1b2c3d4e5f6g7h8i9j0k1l2m3n4".into()),
        ("openai_api_key", "sk-a1b2c3d4e5f6g7h8i9j0k1l2m3n4o5p6q7r8s9t0u1v2w3x4".into()),
        ("anthropic_api_key", "sk-ant-api03-a1b2c3d4e5f6g7h8i9j0k1l2m3n4o5p6-fakefake".into()),
        ("google_api_key", format!("AIza{}", x(35))),
        ("google_oauth_secret", format!("GOCSPX-{}", x(28))),
        ("slack_token", format!("xoxb-{}-{}-{}", "0".repeat(10), "0".repeat(10), "x".repeat(24))),
        ("slack_webhook", format!("https://hooks.slack.com/services/T{}/B{}/{}", "0".repeat(8), "0".repeat(8), "X".repeat(24))),
        ("discord_webhook", "https://discord.com/api/webhooks/000000000000000000/xxxxxxxxxxxxxxxx".into()),
        ("stripe_key", format!("sk_test_{}", "0x".repeat(12))),
        ("stripe_key", format!("rk_live_{}", "0".repeat(24))),
        ("twilio_api_key", format!("SK{}", "0".repeat(32))),
        ("sendgrid_api_key", format!("SG.{}.{}", x(22), x(43))),
        ("mailgun_api_key", format!("key-{}", "0".repeat(32))),
        ("npm_token", format!("npm_{}", x(36))),
        ("pypi_token", format!("pypi-AgEIcHlwaS5vcmc{}", x(50))),
        ("huggingface_token", format!("hf_{}", x(34))),
        ("telegram_bot_token", format!("123456789:AA{}", x(33))),
        ("discord_bot_token", format!("MTAx{}.Gabcde.{}", "0".repeat(20), x(27))),
        (
            "azure_connection_string",
            format!("DefaultEndpointsProtocol=https;AccountName=fakeacct;AccountKey={}==;EndpointSuffix=core.windows.net", x(86)),
        ),
        ("azure_storage_key", format!("AccountKey={}==", x(86))),
        ("digitalocean_token", format!("dop_v1_{}", "0".repeat(64))),
        ("shopify_token", format!("shpat_{}", "0".repeat(32))),
        ("square_token", format!("sq0atp-{}", x(22))),
        ("heroku_api_key", "HEROKU_API_KEY=01234567-89ab-cdef-0123-456789abcdef".into()),
        ("jwt", "eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0In0.fakesignature00".into()),
        ("private_key", "-----BEGIN RSA PRIVATE KEY-----\nMIIfakefakefake\n-----END RSA PRIVATE KEY-----".into()),
        ("private_key", "-----BEGIN OPENSSH PRIVATE KEY-----\nb3BlbnNzaC1rZXktdjEAAAAA\n-----END OPENSSH PRIVATE KEY-----".into()),
        ("private_key", "-----BEGIN PGP PRIVATE KEY BLOCK-----\nfake\n-----END PGP PRIVATE KEY BLOCK-----".into()),
        ("private_key", "-----BEGIN PRIVATE KEY-----\nMIIEvQIBADANfake (truncated".into()),
        ("password_in_url", "clone https://admin:hunter2pass@example.com/repo.git".into()),
        ("database_url", "DATABASE_URL=postgres://app:s3cretPass@db.internal:5432/app".into()),
        ("database_url", "mongodb+srv://user:pa55word@cluster0.example.net/db".into()),
        ("bearer_token", "Authorization: Bearer abc123def456ghi789".into()),
        ("bearer_token", "curl -H 'bearer 0123456789abcdefghijklmnop'".into()),
        ("generic_secret", "password=hunter2xyz".into()),
        ("generic_secret", "API_KEY: Abc123def456".into()),
        ("generic_secret", "DB_PASSWORD=\"x9!k2mqz\"".into()),
        ("generic_secret", "{\"client_secret\": \"q8w7e6r5t4y3\"}".into()),
        ("generic_secret", "x-api-key: 7f3a9c2e1b4d".into()),
    ]
}

#[test]
fn builtin_pattern_counts() {
    let (secrets, pii) = redact::builtin_count();
    assert!(secrets >= 30, "{secrets}");
    assert!(pii >= 6, "{pii}");
}

#[test]
fn secret_patterns_positive() {
    let r = redactor(false);
    for (kind, text) in secret_positives() {
        let k = kinds(&r, &text);
        assert_eq!(k, vec![kind.to_string()], "text: {text}");
        let (out, hits) = r.redact(&text);
        assert!(out.contains(&format!("[REDACTED:{kind}]")), "{out}");
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].count, 1);
    }
}

#[test]
fn secret_patterns_negative() {
    let r = redactor(false);
    let negatives = [
        "AKIA is the prefix of AWS keys",
        "AKIAIOSFODNN7EXAMPL",
        "aws secret key rotation policy is 90 days",
        "the ghp_ prefix marks GitHub tokens; ghp_short is not one",
        "glpat- prefix",
        "sk-learn-tutorial-for-beginners-2024",
        "risk-assessment-framework-for-the-team-2024",
        "AIza is google",
        "xoxo hugs and kisses",
        "sk_test_ is the stripe prefix",
        "key-value store",
        "hf_ prefixed names",
        "eyJ alone is not a jwt; a.b.c neither",
        "-----BEGIN PUBLIC KEY-----\nMIIBfake\n-----END PUBLIC KEY-----",
        "https://example.com:8080/path?q=1",
        "https://user@example.com/repo",
        "postgres://localhost:5432/app",
        "bearer tokens are used for auth",
        "Authorization: Bearer",
        "password: required",
        "The secret: always be kind",
        "password=${DB_PASSWORD}",
        "token=xxxxxxxx",
        "api_key=<your-api-key>",
        "password: ********",
        "Reset your password to something strong",
        "pwd: /home/user/project",
        "uuid 550e8400-e29b-41d4-a716-446655440000",
        "550e8400-e29b-41d4-a716-446655440000 heroku is unrelated", // uuid before 'heroku'
        "commit e83c5163316f89bfbde7d9ab23ca2e25604af290",
        "released version 1.2.3 on 2024-03-05",
        "see https://docs.rs/regex/latest/regex/?search=foo",
        "the tokenizer: bpe",
        "My SSH remote is git@github.com:org/repo.git",
    ];
    for n in negatives {
        assert!(r.scan(n).is_empty(), "false positive on {n:?}: {:?}", r.scan(n));
    }
}

#[test]
fn most_specific_pattern_wins() {
    let r = redactor(false);
    let t = "sk-ant-api03-a1b2c3d4e5f6g7h8i9j0k1l2m3n4o5p6";
    assert_eq!(kinds(&r, t), vec!["anthropic_api_key"]);
    let t = "api_key=AKIAIOSFODNN7EXAMPLE";
    assert_eq!(kinds(&r, t), vec!["aws_access_key"]);
    let t = "token=eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0In0.fakesignature00";
    assert_eq!(kinds(&r, t), vec!["jwt"]);
    let t = "Authorization: Bearer eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0In0.fakesignature00";
    assert_eq!(kinds(&r, t), vec!["jwt"]);
    let t = "OPENAI_API_KEY=sk-proj-a1b2c3d4e5f6g7h8i9j0k1l2m3n4";
    assert_eq!(kinds(&r, t), vec!["openai_api_key"]);
}

#[test]
fn redaction_output_shape() {
    let r = redactor(false);
    let (out, hits) = r.redact("clone https://admin:hunter2pass@example.com/x and AKIAIOSFODNN7EXAMPLE twice AKIAIOSFODNN7EXAMPLE");
    assert_eq!(
        out,
        "clone https://admin:[REDACTED:password_in_url]@example.com/x and [REDACTED:aws_access_key] twice [REDACTED:aws_access_key]"
    );
    assert_eq!(
        hits,
        vec![
            RedactionHit { kind: "aws_access_key".into(), count: 2 },
            RedactionHit { kind: "password_in_url".into(), count: 1 },
        ]
    );
    // scan agrees with redact and does not modify
    assert_eq!(r.scan("x AKIAIOSFODNN7EXAMPLE"), vec![RedactionHit { kind: "aws_access_key".into(), count: 1 }]);
    // generic secret only redacts the value
    assert_eq!(r.redact("password=hunter2xyz.").0, "password=[REDACTED:generic_secret].");
}

#[test]
fn redaction_is_idempotent() {
    let r = redactor(true);
    let mut text = String::new();
    for (_, t) in secret_positives() {
        text.push_str(&t);
        text.push('\n');
    }
    text.push_str("mail alice@example.com, call +1 415 555 0100, card 4111 1111 1111 1111\n");
    let (once, hits) = r.redact(&text);
    assert!(!hits.is_empty());
    let (twice, hits2) = r.redact(&once);
    assert_eq!(once, twice);
    assert!(hits2.is_empty(), "{hits2:?}");
}

#[test]
fn pii_patterns() {
    let on = redactor(true);
    let off = redactor(false);
    let positives = [
        ("email", "write to alice.smith+tag@example.co.uk please"),
        ("phone", "call +1 415 555 0100"),
        ("phone", "call (415) 555-0123 tomorrow"),
        ("phone", "ring +44 20 7946 0958"),
        ("phone", "dial 415-555-0199"),
        ("credit_card", "card 4111 1111 1111 1111 exp 12/30"),
        ("credit_card", "card 5555-5555-5555-4444"),
        ("credit_card", "378282246310005"),
        ("us_ssn", "ssn 123-45-6789"),
        ("iban", "IBAN GB82 WEST 1234 5698 7654 32 THANKS"),
        ("iban", "DE89370400440532013000"),
        ("ipv4", "server at 192.168.1.10 is down"),
    ];
    for (kind, text) in positives {
        assert_eq!(kinds(&on, text), vec![kind.to_string()], "text: {text}");
        assert!(off.scan(text).is_empty(), "pii disabled should not match {text}");
    }
    let (out, _) = on.redact("IBAN GB82 WEST 1234 5698 7654 32 THANKS");
    assert_eq!(out, "IBAN [REDACTED:iban] THANKS");

    let negatives = [
        "icon@2x.png",
        "not an email: a@b",
        "on 2024-03-05 at 10:30",
        "version 1.2.3 and v1.2.3.4 and version 1.2.3.4",
        "1.2.3.4.5 is not an ip",
        "999.1.1.1",
        "card 4111-1111-1111-1112",
        "order 1234567890123456",
        "000-12-3456 and 666-12-3456 and 123-00-4567",
        "123-45-67890",
        "GB82 WEST 1234 5698 7654 33",
        "call me at 5",
        "I paid $1,234.56 for 3 items",
        "uuid 550e8400-e29b-41d4-a716-446655440000",
        "commit e83c5163316f89bfbde7d9ab23ca2e25604af290",
        "see https://example.com/docs?page=2",
        "0000 0000 0000 0000",
    ];
    for n in negatives {
        assert!(on.scan(n).is_empty(), "false positive on {n:?}: {:?}", on.scan(n));
    }
}

#[test]
fn custom_patterns_and_errors() {
    let cfg = RedactionConfig {
        mode: RedactionMode::Redact,
        pii: false,
        custom_patterns: vec![r"ACME-[0-9]{6}".into(), "q*".into()],
    };
    let r = Redactor::new(&cfg).unwrap();
    let (out, hits) = r.redact("ticket ACME-123456 and ACME-12");
    assert_eq!(out, "ticket [REDACTED:custom] and ACME-12");
    assert_eq!(hits, vec![RedactionHit { kind: "custom".into(), count: 1 }]);

    let bad = RedactionConfig { custom_patterns: vec!["(".into()], ..RedactionConfig::default() };
    assert!(matches!(Redactor::new(&bad), Err(Error::Config(_))));
}

#[test]
fn apply_modes() {
    let r = redactor(true);
    let text = "key AKIAIOSFODNN7EXAMPLE mail bob@example.com";
    let (out, hits) = r.apply(text, RedactionMode::Off).unwrap();
    assert_eq!(out, text);
    assert!(hits.is_empty());

    let (out, hits) = r.apply(text, RedactionMode::Redact).unwrap();
    assert_eq!(out, "key [REDACTED:aws_access_key] mail [REDACTED:email]");
    assert_eq!(hits.len(), 2);

    match r.apply(text, RedactionMode::Block) {
        Err(Error::Blocked(msg)) => {
            assert!(msg.contains("aws_access_key"), "{msg}");
            assert!(msg.contains("email"), "{msg}");
        }
        other => panic!("expected Blocked, got {other:?}"),
    }
    let clean = "nothing to see here";
    assert_eq!(r.apply(clean, RedactionMode::Block).unwrap(), (clean.to_string(), vec![]));
}

#[test]
fn redaction_prose_has_no_hits() {
    let r = redactor(true);
    let prose = "Alice met Bob on 2024-03-05 to discuss version 2.1.0 of the API. They agreed the \
                 secret to good design is simplicity, that passwords should be rotated, and that \
                 tokens expire after 3600 seconds. Commit 3f2a1bc fixed bug #1234. The meeting \
                 lasted from 10:30 to 11:45 and cost $1,250.00. See https://example.com/docs.";
    assert!(r.scan(prose).is_empty(), "{:?}", r.scan(prose));
}

#[test]
fn redaction_odd_inputs_do_not_panic() {
    let r = redactor(true);
    let odd = [
        String::new(),
        " ".into(),
        "🔑🔑🔑 password=🔑🔑🔑🔑🔑🔑".into(),
        "İstanbul ǅ ß ﬁ 𝔘𝔫𝔦𝔠𝔬𝔡𝔢 \u{200b}\u{feff} عربى 中文 password=密码密码密码1".into(),
        "-----BEGIN PRIVATE KEY-----".into(),
        "https://:@".into(),
        "+".repeat(1000),
        "1".repeat(5000),
        "a@".repeat(5000),
        format!("{}AKIAIOSFODNN7EXAMPLE", "é".repeat(100_000)),
        "sk-".repeat(10_000),
    ];
    for t in odd {
        let (out, _) = r.redact(&t);
        let _ = r.scan(&t);
        let _ = r.apply(&t, RedactionMode::Block);
        assert!(out.len() <= t.len() + 64 * (t.len() / 4 + 1));
    }
    let (out, hits) = r.redact(&format!("{}AKIAIOSFODNN7EXAMPLE", "é".repeat(1000)));
    assert!(out.ends_with("[REDACTED:aws_access_key]"));
    assert_eq!(hits.len(), 1);
}

// ===========================================================================
// Time
// ===========================================================================

/// Wednesday 2026-12-09T15:00:00Z
fn reference() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 12, 9, 15, 0, 0).unwrap()
}

fn sod(s: &str) -> DateTime<Utc> {
    let d = NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap();
    Utc.from_utc_datetime(&d.and_hms_opt(0, 0, 0).unwrap())
}

fn eod(s: &str) -> DateTime<Utc> {
    let d = NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap();
    Utc.from_utc_datetime(&d.and_hms_milli_opt(23, 59, 59, 999).unwrap())
}

/// "REF" means the reference instant; "" means open.
fn bound_start(s: &str) -> Option<DateTime<Utc>> {
    match s {
        "" => None,
        "REF" => Some(reference()),
        s => Some(sod(s)),
    }
}

fn bound_end(s: &str) -> Option<DateTime<Utc>> {
    match s {
        "" => None,
        "REF" => Some(reference()),
        s => Some(eod(s)),
    }
}

#[test]
fn time_ranges_table() {
    let cases: &[(&str, &str, &str, &str)] = &[
        // (query, start, end, expression)
        ("what did I do today", "2026-12-09", "2026-12-09", "today"),
        ("Yesterday's meeting notes", "2026-12-08", "2026-12-08", "Yesterday"),
        ("plans for tomorrow?", "2026-12-10", "2026-12-10", "tomorrow"),
        ("what's for dinner tonight", "2026-12-09", "2026-12-09", "tonight"),
        ("what did I eat this morning", "2026-12-09", "2026-12-09", "this morning"),
        ("where was I last night", "2026-12-08", "2026-12-08", "last night"),
        ("the day before yesterday", "2026-12-07", "2026-12-07", "the day before yesterday"),
        ("the day after tomorrow", "2026-12-11", "2026-12-11", "the day after tomorrow"),
        ("meetings this week", "2026-12-07", "2026-12-13", "this week"),
        ("what happened LAST WEEK", "2026-11-30", "2026-12-06", "LAST WEEK"),
        ("next week's schedule", "2026-12-14", "2026-12-20", "next week"),
        ("this month", "2026-12-01", "2026-12-31", "this month"),
        ("last month", "2026-11-01", "2026-11-30", "last month"),
        ("next month", "2027-01-01", "2027-01-31", "next month"),
        ("goals this year", "2026-01-01", "2026-12-31", "this year"),
        ("what did I do last year", "2025-01-01", "2025-12-31", "last year"),
        ("next year", "2027-01-01", "2027-12-31", "next year"),
        ("this weekend", "2026-12-12", "2026-12-13", "this weekend"),
        ("what did we do last weekend", "2026-12-05", "2026-12-06", "last weekend"),
        ("this past weekend", "2026-12-05", "2026-12-06", "this past weekend"),
        ("next weekend", "2026-12-19", "2026-12-20", "next weekend"),
        ("this decade", "2020-01-01", "2029-12-31", "this decade"),
        ("3 days ago", "2026-12-06", "2026-12-06", "3 days ago"),
        ("three days ago", "2026-12-06", "2026-12-06", "three days ago"),
        ("a couple of days ago", "2026-12-07", "2026-12-07", "a couple of days ago"),
        ("about a week ago", "2026-11-30", "2026-12-06", "a week ago"),
        ("2 weeks ago", "2026-11-23", "2026-11-29", "2 weeks ago"),
        ("a few months ago", "2026-09-01", "2026-09-30", "a few months ago"),
        ("twelve months ago", "2025-12-01", "2025-12-31", "twelve months ago"),
        ("a year ago", "2025-01-01", "2025-12-31", "a year ago"),
        ("in the last 3 days", "2026-12-06", "REF", "in the last 3 days"),
        ("in the past two weeks", "2026-11-25", "REF", "in the past two weeks"),
        ("over the last 6 months", "2026-06-09", "REF", "over the last 6 months"),
        ("last 10 days", "2026-11-29", "REF", "last 10 days"),
        ("the past few years", "2023-12-09", "REF", "the past few years"),
        ("in the past week", "2026-12-02", "REF", "in the past week"),
        ("past year", "2025-12-09", "REF", "past year"),
        ("what have I been reading recently", "2026-11-09", "REF", "recently"),
        ("lately", "2026-11-09", "REF", "lately"),
        ("what did I do on Monday", "2026-12-07", "2026-12-07", "Monday"),
        ("on Wednesday", "2026-12-09", "2026-12-09", "Wednesday"),
        ("last Friday", "2026-12-04", "2026-12-04", "last Friday"),
        ("last Wednesday", "2026-12-02", "2026-12-02", "last Wednesday"),
        ("this Friday", "2026-12-11", "2026-12-11", "this Friday"),
        ("next Friday", "2026-12-11", "2026-12-11", "next Friday"),
        ("next Wednesday", "2026-12-16", "2026-12-16", "next Wednesday"),
        ("Sunday", "2026-12-06", "2026-12-06", "Sunday"),
        ("what did we do in March", "2026-03-01", "2026-03-31", "March"),
        ("in December", "2026-12-01", "2026-12-31", "December"),
        ("during jan", "2026-01-01", "2026-01-31", "jan"),
        ("March 2024", "2024-03-01", "2024-03-31", "March 2024"),
        ("in sept. 2021", "2021-09-01", "2021-09-30", "sept. 2021"),
        ("March 5th", "2026-03-05", "2026-03-05", "March 5th"),
        ("on December 25", "2025-12-25", "2025-12-25", "December 25"),
        ("5 March 2024", "2024-03-05", "2024-03-05", "5 March 2024"),
        ("March 5, 2024", "2024-03-05", "2024-03-05", "March 5, 2024"),
        ("on the 5th of March", "2026-03-05", "2026-03-05", "the 5th of March"),
        ("feb 29", "2024-02-29", "2024-02-29", "feb 29"),
        ("last December", "2025-12-01", "2025-12-31", "last December"),
        ("this past March", "2026-03-01", "2026-03-31", "this past March"),
        ("next March", "2027-03-01", "2027-03-31", "next March"),
        ("early March", "2026-03-01", "2026-03-10", "early March"),
        ("in mid-June", "2026-06-11", "2026-06-20", "mid-June"),
        ("late February 2024", "2024-02-21", "2024-02-29", "late February 2024"),
        ("what happened in 2023", "2023-01-01", "2023-12-31", "2023"),
        ("during 2019 we moved", "2019-01-01", "2019-12-31", "2019"),
        ("2023's biggest moments", "2023-01-01", "2023-12-31", "2023's"),
        ("2023", "2023-01-01", "2023-12-31", "2023"),
        ("the year 2001", "2001-01-01", "2001-12-31", "2001"),
        ("2024-03-05", "2024-03-05", "2024-03-05", "2024-03-05"),
        ("logs from 2024-03-05T10:00:00Z", "2024-03-05", "2024-03-05", "2024-03-05T10:00:00Z"),
        ("invoices 2024-03", "2024-03-01", "2024-03-31", "2024-03"),
        ("12/25/2024", "2024-12-25", "2024-12-25", "12/25/2024"),
        ("25/12/2024", "2024-12-25", "2024-12-25", "25/12/2024"),
        ("since 2023", "2023-01-01", "REF", "since 2023"),
        ("since last week", "2026-11-30", "REF", "since last week"),
        ("what changed since March", "2026-03-01", "REF", "since March"),
        ("since yesterday", "2026-12-08", "REF", "since yesterday"),
        ("after 2020", "", "", "after 2020"), // start checked separately
        ("until yesterday", "", "2026-12-08", "until yesterday"),
        ("between March and May", "2026-03-01", "2026-05-31", "between March and May"),
        ("between 2020 and 2022", "2020-01-01", "2022-12-31", "between 2020 and 2022"),
        ("from 2020-2022", "2020-01-01", "2022-12-31", "from 2020-2022"),
        ("from Monday to Wednesday", "2026-12-07", "2026-12-09", "from Monday to Wednesday"),
        ("between March and May 2024", "2024-03-01", "2024-05-31", "between March and May 2024"),
        ("between November and February", "2025-11-01", "2026-02-28", "between November and February"),
        ("between March 3 and March 10, 2023", "2023-03-03", "2023-03-10", "between March 3 and March 10, 2023"),
        ("last summer", "2026-06-01", "2026-08-31", "last summer"),
        ("this summer", "2026-06-01", "2026-08-31", "this summer"),
        ("next summer", "2027-06-01", "2027-08-31", "next summer"),
        ("in the summer of 2023", "2023-06-01", "2023-08-31", "summer of 2023"),
        ("fall 2022", "2022-09-01", "2022-11-30", "fall 2022"),
        ("in the spring", "2026-03-01", "2026-05-31", "spring"),
        ("last winter", "2025-12-01", "2026-02-28", "last winter"),
        ("this winter", "2026-12-01", "2027-02-28", "this winter"),
        ("in the autumn", "2026-09-01", "2026-11-30", "autumn"),
        ("earlier this year", "2026-01-01", "REF", "earlier this year"),
        ("earlier this month", "2026-12-01", "REF", "earlier this month"),
        ("earlier today", "2026-12-09", "REF", "earlier today"),
        ("later this week", "REF", "2026-12-13", "later this week"),
        ("Q1 2024", "2024-01-01", "2024-03-31", "Q1 2024"),
        ("q4", "2026-10-01", "2026-12-31", "q4"),
        ("the second quarter of 2025", "2025-04-01", "2025-06-30", "second quarter of 2025"),
        ("last quarter", "2026-07-01", "2026-09-30", "last quarter"),
        ("this quarter", "2026-10-01", "2026-12-31", "this quarter"),
        ("music from the 90s", "1990-01-01", "1999-12-31", "the 90s"),
        ("the 1980s", "1980-01-01", "1989-12-31", "the 1980s"),
        ("in the '20s", "2020-01-01", "2029-12-31", "the '20s"),
        ("in 3 days", "2026-12-12", "2026-12-12", "in 3 days"),
        ("2 weeks from now", "2026-12-21", "2026-12-27", "2 weeks from now"),
        ("the other day", "2026-12-02", "2026-12-08", "the other day"),
    ];
    for (q, s, e, expr) in cases {
        let got = parse_time_range(q, reference()).unwrap_or_else(|| panic!("no range for {q:?}"));
        assert_eq!(got.expression.as_deref(), Some(*expr), "expression for {q:?}");
        if *q == "after 2020" {
            assert_eq!(got.start, Some(sod("2021-01-01")));
            assert_eq!(got.end, None);
            continue;
        }
        assert_eq!(got.start, bound_start(s), "start for {q:?}: {got:?}");
        assert_eq!(got.end, bound_end(e), "end for {q:?}: {got:?}");
    }
}

#[test]
fn time_before() {
    let got = parse_time_range("anything before March 2024?", reference()).unwrap();
    assert_eq!(got.start, None);
    assert_eq!(got.end, Some(eod("2024-02-29")));
    assert_eq!(got.expression.as_deref(), Some("before March 2024"));

    let got = parse_time_range("notes prior to 2020", reference()).unwrap();
    assert_eq!(got.end, Some(eod("2019-12-31")));
}

#[test]
fn time_rolling_hours() {
    let got = parse_time_range("in the last 24 hours", reference()).unwrap();
    assert_eq!(got.start, Some(reference() - chrono::TimeDelta::hours(24)));
    assert_eq!(got.end, Some(reference()));
    let got = parse_time_range("2 hours ago", reference()).unwrap();
    assert_eq!(got.start, Some(reference() - chrono::TimeDelta::hours(3)));
    assert_eq!(got.end, Some(reference() - chrono::TimeDelta::hours(1)));
}

#[test]
fn time_none_cases() {
    let none = [
        "",
        "   ",
        "what is Alice's favorite color",
        "I work 5 days a week",
        "Rust 2024 edition",
        "she may come later",
        "the march of progress",
        "who is April?",
        "tell June about the plan",
        "did we talk about Jan",
        "I had a fall",
        "spring cleaning tips",
        "I have 2000 lines of code",
        "we wrote it in 2000 lines",
        "since I like pizza",
        "before the meeting",
        "what happened on the weekend",
        "version 1.2.3",
        "uuid 550e8400-e29b-41d4-a716-446655440000",
        "commit e83c5163316f89bfbde7d9ab23ca2e25604af290",
        "a few things to remember",
        "what do I do on Mondays",
        "my favorite season",
        "in my 30s",
        "2024-02-30",
        "the past is the past",
        "sk-proj-a1b2c3d4e5f6g7h8i9j0k1l2m3n4",
        "price is 2023.50",
        "port 2020:8080",
    ];
    for q in none {
        assert_eq!(parse_time_range(q, reference()), None, "expected None for {q:?}");
    }
}

#[test]
fn time_leftmost_wins_and_case_insensitive() {
    let got = parse_time_range("YESTERDAY and also last week", reference()).unwrap();
    assert_eq!(got.expression.as_deref(), Some("YESTERDAY"));
    let got = parse_time_range("What Happened In The Last 3 Days?", reference()).unwrap();
    assert_eq!(got.start, Some(sod("2026-12-06")));
}

#[test]
fn time_odd_inputs_do_not_panic() {
    let big = "lorem ipsum ".repeat(20_000);
    let odd = [
        "今日は何をしましたか",
        "🙂🙂 yesterday 🙂",
        "İ̇ yesterday",
        "\u{0}\u{1}\u{2} last week",
        "999999 days ago",
        "100001 days ago",
        "in 999999 years",
        "between 9999 and 1000",
        "since since since",
        "between and",
        "from to",
        "٣ days ago",
        big.as_str(),
    ];
    for q in odd {
        let _ = parse_time_range(q, reference());
    }
    assert_eq!(
        parse_time_range("🙂🙂 yesterday 🙂", reference()).unwrap().expression.as_deref(),
        Some("yesterday")
    );
    // extreme references
    for r in [DateTime::<Utc>::MIN_UTC, DateTime::<Utc>::MAX_UTC] {
        for q in ["tomorrow", "next year", "last week", "since 2023", "in 3 days", "summer", "the 90s", "q1"] {
            let _ = parse_time_range(q, r);
        }
    }
    let with_time = format!("{big} yesterday");
    assert!(parse_time_range(&with_time, reference()).is_some());
}

// ===========================================================================
// parse_date_loose
// ===========================================================================

#[test]
fn parse_date_loose_table() {
    let instant = Utc.with_ymd_and_hms(2024, 3, 5, 14, 30, 0).unwrap();
    for s in [
        "2024-03-05T14:30:00Z",
        "2024-03-05T15:30:00+01:00",
        "2024-03-05T14:30:00",
        "2024-03-05T14:30",
        "2024-03-05 14:30:00",
        "2024-03-05T14:30Z",
        " \"2024-03-05T14:30:00Z\" ",
        "Tue, 5 Mar 2024 14:30:00 +0000",
    ] {
        assert_eq!(parse_date_loose(s), Some((instant, instant)), "{s}");
    }
    let day = (sod("2024-03-05"), eod("2024-03-05"));
    for s in ["2024-03-05", "2024/03/05", "March 5, 2024", "March 5th 2024", "5 March 2024", "5th of March, 2024", "Mar. 5, 2024", "Tuesday, March 5, 2024"] {
        assert_eq!(parse_date_loose(s), Some(day), "{s}");
    }
    let month = (sod("2024-03-01"), eod("2024-03-31"));
    for s in ["2024-03", "March 2024", "march of 2024", "Mar 2024"] {
        assert_eq!(parse_date_loose(s), Some(month), "{s}");
    }
    assert_eq!(parse_date_loose("2024"), Some((sod("2024-01-01"), eod("2024-12-31"))));
    assert_eq!(parse_date_loose("2024-02"), Some((sod("2024-02-01"), eod("2024-02-29"))));
    for s in ["", "null", "NULL", "unknown", "None", "n/a", "tomorrow-ish", "2024-13-01", "2024-02-30", "March 32, 2024", "🙂", "12345678901234567890", "x".repeat(10_000).as_str()] {
        assert_eq!(parse_date_loose(s), None, "{s:?}");
    }
}

// ===========================================================================
// strip_reasoning / extract_json
// ===========================================================================

#[test]
fn strip_reasoning_cases() {
    let cases = [
        ("<think>hmm</think>answer", "answer"),
        ("  <THINK>\nlong\nthought\n</THINK>\n\n  {\"a\":1}  ", "{\"a\":1}"),
        ("<thinking>a</thinking> b <think>c</think> d", "b  d"),
        ("reasoning without opener</think>final", "final"),
        ("<think>never finished...", ""),
        ("plain text", "plain text"),
        ("", ""),
        ("<think></think>", ""),
    ];
    for (input, want) in cases {
        assert_eq!(strip_reasoning(input), want, "{input:?}");
    }
}

#[test]
fn extract_json_cases() {
    use serde_json::json;
    let cases: Vec<(&str, serde_json::Value)> = vec![
        (r#"{"a": 1}"#, json!({"a": 1})),
        ("  [1, 2, 3]  ", json!([1, 2, 3])),
        ("```json\n{\"facts\": [\"x\"]}\n```", json!({"facts": ["x"]})),
        ("```\n[{\"a\":1}]\n```", json!([{"a": 1}])),
        ("Here you go:\n```JSON\n{\"a\": 2}\n```\nHope that helps!", json!({"a": 2})),
        ("Sure! The result is {\"a\": 3} as requested.", json!({"a": 3})),
        ("<think>maybe {\"wrong\": true}</think>{\"right\": true}", json!({"right": true})),
        (r#"prefix {"s": "brace } inside { string", "n": {"m": [1, {"k": "]"}]}} suffix"#, json!({"s": "brace } inside { string", "n": {"m": [1, {"k": "]"}]}})),
        (r#"{"q": "she said \"hi\" {not json}"}"#, json!({"q": "she said \"hi\" {not json}"})),
        ("{\"a\": [1, 2, 3,], \"b\": {\"c\": 1,},}", json!({"a": [1, 2, 3], "b": {"c": 1}})),
        ("{\"a\": 1} {\"b\": 2}", json!({"a": 1})),
        ("first [1,2] then {\"x\":1}", json!([1, 2])),
        ("note [see below] then {\"x\": 1}", json!({"x": 1})),
        ("{\"ok\": True, \"v\": None, \"s\": \"True\"}", json!({"ok": true, "v": null, "s": "True"})),
        ("```json\n{\"unterminated\": \"fence\"}", json!({"unterminated": "fence"})),
        ("```python\nx = [1, 2]\n```\n```json\n{\"y\": 1}\n```", json!({"y": 1})),
        ("{\"emoji\": \"🙂\", \"cjk\": \"中文\"}", json!({"emoji": "🙂", "cjk": "中文"})),
        ("42", json!(42)),
        ("reasoning</think>\n{\"after\": 1}", json!({"after": 1})),
        ("{\"a\": {\"b\": {\"c\": [[[]]]}}}", json!({"a": {"b": {"c": [[[]]]}}})),
    ];
    for (input, want) in cases {
        let got = extract_json(input).unwrap_or_else(|e| panic!("{input:?}: {e}"));
        assert_eq!(got, want, "{input:?}");
    }
}

#[test]
fn extract_json_failures() {
    for input in ["", "no json here", "{broken: ", "[1, 2", "<think>{\"a\":1}", "}{][", "{'single': 'quotes'}"] {
        match extract_json(input) {
            Err(Error::Llm(_)) => {}
            other => panic!("expected Llm error for {input:?}, got {other:?}"),
        }
    }
    // pathological inputs terminate quickly
    let _ = extract_json(&"{".repeat(200_000));
    let _ = extract_json(&"[\"".repeat(50_000));
    let _ = extract_json(&format!("{}{{\"a\":1}}", "x".repeat(200_000)));
    assert_eq!(extract_json(&format!("{}{{\"a\":1}}", "x ".repeat(100_000))).unwrap(), serde_json::json!({"a": 1}));
}

// ===========================================================================
// chunk_text / format_transcript
// ===========================================================================

#[test]
fn chunk_text_basics() {
    assert!(chunk_text("", 10).is_empty());
    assert!(chunk_text("   \n\n  ", 10).is_empty());
    assert_eq!(chunk_text("short text", 10), vec!["short text"]);
    assert_eq!(chunk_text("  keeps as-is  ", 100), vec!["  keeps as-is  "]);
}

#[test]
fn chunk_text_prefers_paragraphs_then_sentences() {
    let p1 = "First paragraph sentence one. Sentence two here.";
    let p2 = "Second paragraph is here. It also has two sentences.";
    let text = format!("{p1}\n\n{p2}");
    let chunks = chunk_text(&text, engram_types::estimate_tokens(p2) + 1);
    assert_eq!(chunks, vec![p1.to_string(), p2.to_string()]);

    // A paragraph too big for the budget splits at sentence boundaries.
    let para = "Alpha beta gamma delta. Epsilon zeta eta theta. Iota kappa lambda mu.";
    let chunks = chunk_text(para, 7);
    assert_eq!(chunks, vec!["Alpha beta gamma delta.", "Epsilon zeta eta theta.", "Iota kappa lambda mu."]);
}

#[test]
fn chunk_text_respects_budget_and_words() {
    let words: Vec<String> = (0..2000).map(|i| format!("word{i}")).collect();
    let text = words.join(" ");
    for max in [1usize, 2, 5, 16, 64, 300] {
        let chunks = chunk_text(&text, max);
        assert!(!chunks.is_empty());
        for c in &chunks {
            assert!(engram_types::estimate_tokens(c) <= max.max(1) || !c.contains(' '), "max {max}: {c:?}");
        }
        // No word is split when every word fits.
        if max >= 3 {
            let rejoined: Vec<&str> = chunks.iter().flat_map(|c| c.split_whitespace()).collect();
            assert_eq!(rejoined, words.iter().map(String::as_str).collect::<Vec<_>>());
        }
    }
    // A single giant word is hard-split.
    let giant = "x".repeat(1000);
    let chunks = chunk_text(&giant, 10);
    assert!(chunks.iter().all(|c| c.chars().count() <= 40));
    assert_eq!(chunks.concat(), giant);
    // max_tokens == 0 behaves like 1 and never loops forever
    assert!(!chunk_text("hello world", 0).is_empty());
}

#[test]
fn chunk_text_unicode_and_huge() {
    let text = "日本語のテキストです。とても長い文章になります。".repeat(500);
    let chunks = chunk_text(&text, 50);
    assert!(chunks.len() > 1);
    assert!(chunks.iter().all(|c| engram_types::estimate_tokens(c) <= 50));
    let emoji = "🙂".repeat(10_000);
    let chunks = chunk_text(&emoji, 100);
    assert_eq!(chunks.concat(), emoji);
    let big = "Sentence number one is here. ".repeat(40_000);
    let chunks = chunk_text(&big, 512);
    assert!(chunks.iter().all(|c| engram_types::estimate_tokens(c) <= 512));
}

#[test]
fn format_transcript_lines() {
    let ts = Utc.with_ymd_and_hms(2026, 12, 9, 15, 0, 0).unwrap();
    let msgs = vec![
        ChatMessage { role: Role::User, content: "Hi, I'm Alice.".into(), name: Some("Alice".into()), timestamp: Some(ts) },
        ChatMessage::assistant("Hello Alice!\nHow can I help?"),
        ChatMessage::system("be nice"),
        ChatMessage { role: Role::Tool, content: "result".into(), name: Some("  ".into()), timestamp: None },
    ];
    let out = format_transcript(&msgs);
    assert_eq!(
        out,
        "[2026-12-09T15:00:00Z] Alice: Hi, I'm Alice.\nassistant: Hello Alice! How can I help?\nsystem: be nice\ntool: result"
    );
    assert_eq!(out.lines().count(), msgs.len());
    assert_eq!(format_transcript(&[]), "");
}

// ===========================================================================
// Names
// ===========================================================================

#[test]
fn normalize_name_table() {
    let cases = [
        ("Alice", "alice"),
        ("  Alice   Smith  ", "alice smith"),
        ("The Beatles", "beatles"),
        ("the", "the"),
        ("\"Bob\"", "bob"),
        ("“Bob”.", "bob"),
        ("'Acme Corp.'", "acme corp"),
        ("(Alice)", "alice"),
        ("Foo (Bar)", "foo (bar)"),
        ("C++", "c++"),
        ("C#", "c#"),
        ("AT&T", "at&t"),
        ("東京", "東京"),
        ("「東京」", "東京"),
        ("Москва", "москва"),
        ("ÉLODIE", "élodie"),
        ("", ""),
        ("...", ""),
        ("The   New York   Times", "new york times"),
    ];
    for (input, want) in cases {
        assert_eq!(normalize_name(input), want, "{input:?}");
    }
}

#[test]
fn name_similarity_table() {
    assert_eq!(name_similarity("Alice", "alice"), 1.0);
    assert_eq!(name_similarity("The Beatles", "beatles"), 1.0);
    assert_eq!(name_similarity("", ""), 0.0);
    assert_eq!(name_similarity("Alice", ""), 0.0);
    let jw = name_similarity("MARTHA", "MARHTA");
    assert!((jw - 0.961).abs() < 0.01, "{jw}");
    let jw = name_similarity("DIXON", "DICKSONX");
    assert!((jw - 0.813).abs() < 0.01, "{jw}");
    assert!(name_similarity("Jonathan", "Jonathon") > 0.9);
    assert!(name_similarity("Alice", "Bob") < 0.5);
    assert!(name_similarity("東京都", "東京") > 0.8);
    let big = "a".repeat(100_000);
    let s = name_similarity(&big, &big[1..]);
    assert!((0.0..=1.0).contains(&s));
    for (a, b) in [("a", "b"), ("ab", "ba"), ("🙂", "🙃"), ("x", "xxxxxxxxxxxx")] {
        let s = name_similarity(a, b);
        assert!((0.0..=1.0).contains(&s), "{a} {b} {s}");
        assert_eq!(s, name_similarity(b, a));
    }
}

#[test]
fn salvages_complete_items_from_truncated_array() {
    let t = "{\"facts\": [{\"text\": \"a [x] {y}\"}, {\"text\": \"b\", \"causes\": [0]},\n  {\"text\": \"runaway runaway";
    let items = crate::salvage_json_array_items(t);
    assert_eq!(items.len(), 2);
    assert_eq!(items[1]["text"], "b");
    assert!(crate::salvage_json_array_items("{\"facts\": [{\"text\": \"cut").is_empty());
    assert!(crate::salvage_json_array_items("no json here").is_empty());
}
