//! End-to-end tests of the `engram` binary in local (embedded) and remote (`--url`) mode, using
//! the mock LLM, hash embedder and no reranker.

use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};
use std::time::{Duration, Instant};

use assert_cmd::Command;
use assert_cmd::cargo::cargo_bin_cmd;
use predicates::prelude::*;
use serde_json::Value;
use tempfile::TempDir;

const ENV_VARS: &[&str] = &[
    "ENGRAM_URL",
    "ENGRAM_API_KEY",
    "ENGRAM_CONFIG",
    "ENGRAM_DATA_DIR",
    "ENGRAM_LLM_PROVIDER",
    "ENGRAM_LLM_MODEL",
    "ENGRAM_LLM_API_KEY",
    "ENGRAM_EMBEDDING_PROVIDER",
    "ENGRAM_RERANKER_PROVIDER",
    "ENGRAM_PORT",
    "ENGRAM_HOST",
    "RUST_LOG",
];

struct Env {
    dir: TempDir,
    config: PathBuf,
}

fn fwd(p: &Path) -> String {
    p.display().to_string().replace('\\', "/")
}

fn setup_with(extra: &str) -> Env {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("data");
    let config = dir.path().join("test.toml");
    let text = format!(
        "data_dir = \"{}\"\n\
         [server]\nworker_interval_secs = 0\nui = false\n\
         [llm]\nprovider = \"mock\"\n{extra}\n\
         [embedding]\nprovider = \"hash\"\n\
         [reranker]\nprovider = \"none\"\n\
         [consolidation]\nenabled = false\n",
        fwd(&data)
    );
    std::fs::write(&config, text).unwrap();
    Env { dir, config }
}

fn setup() -> Env {
    setup_with("")
}

fn bare(dir: &Path) -> Command {
    let mut c = cargo_bin_cmd!("engram");
    c.current_dir(dir).env("NO_COLOR", "1").timeout(Duration::from_secs(120));
    for v in ENV_VARS {
        c.env_remove(v);
    }
    c
}

impl Env {
    fn cmd(&self) -> Command {
        let mut c = bare(self.dir.path());
        c.arg("--config").arg(&self.config);
        c
    }

    fn run_ok(&self, args: &[&str]) -> String {
        let out = self.cmd().args(args).assert().success().get_output().stdout.clone();
        String::from_utf8(out).unwrap()
    }

    fn json(&self, args: &[&str]) -> Value {
        let mut a = vec!["--json"];
        a.extend_from_slice(args);
        serde_json::from_str(&self.run_ok(&a)).expect("valid JSON on stdout")
    }
}

#[test]
fn banks_lifecycle() {
    let env = setup();
    let out = env.run_ok(&["banks", "create", "proj", "--name", "Project X", "--background", "A test bank", "--skepticism", "5"]);
    assert!(out.contains("proj"), "{out}");

    let list = env.json(&["banks", "list"]);
    assert!(list["banks"].as_array().unwrap().iter().any(|b| b["id"] == "proj"));
    let human = env.run_ok(&["banks", "list"]);
    assert!(human.contains("Project X"), "{human}");

    let show = env.json(&["banks", "show", "proj"]);
    assert_eq!(show["bank"]["disposition"]["skepticism"], 5);
    assert_eq!(show["bank"]["background"], "A test bank");
    assert_eq!(show["stats"]["total_memories"], 0);

    let upd = env.json(&["banks", "update", "proj", "--empathy", "1"]);
    assert_eq!(upd["disposition"]["empathy"], 1);
    assert_eq!(upd["disposition"]["skepticism"], 5, "unspecified traits keep their values");

    env.cmd().args(["banks", "update", "missing", "--name", "x"]).assert().failure();
    env.cmd().args(["banks", "create", "bad id!"]).assert().failure().stderr(predicate::str::contains("invalid bank id"));

    // Non-TTY stdin without --yes: refuse.
    env.cmd()
        .args(["banks", "delete", "proj"])
        .assert()
        .failure()
        .stderr(predicate::str::starts_with("error:").and(predicate::str::contains("--yes")));
    env.json(&["banks", "show", "proj"]);

    env.run_ok(&["banks", "delete", "proj", "--yes"]);
    env.cmd()
        .args(["banks", "show", "proj"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("not found"));
    env.cmd().args(["banks", "delete", "proj", "--yes"]).assert().failure();
}

#[test]
fn retain_recall_and_memory_crud() {
    let env = setup();
    let r = env.json(&[
        "retain",
        "demo",
        "Alice prefers Rust over Go for systems programming.",
        "--no-infer",
        "--tag",
        "lang",
        "--user-id",
        "u1",
        "--timestamp",
        "2026-12-01",
        "--context",
        "test",
    ]);
    let mems = r["memories"].as_array().unwrap();
    assert_eq!(mems.len(), 1);
    assert_eq!(mems[0]["event"], "ADD");
    let id = mems[0]["id"].as_str().unwrap().to_string();

    // stdin input with `-`
    let out = env
        .cmd()
        .args(["retain", "demo", "-", "--no-infer", "--kind", "experience"])
        .write_stdin("I helped Bob set up his Kubernetes cluster.")
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();
    let out = String::from_utf8(out).unwrap();
    assert!(out.contains("ADD") && out.contains("[experience]"), "{out}");

    // recall finds it (JSON + human)
    let rec = env.json(&["recall", "demo", "Which language does Alice prefer?"]);
    let texts: Vec<&str> = rec["results"].as_array().unwrap().iter().map(|h| h["memory"]["text"].as_str().unwrap()).collect();
    assert!(texts.iter().any(|t| t.contains("Alice prefers Rust")), "{texts:?}");
    let human = env.run_ok(&["recall", "demo", "Rust", "--strategy", "keyword", "--top-k", "3"]);
    assert!(human.contains("Alice prefers Rust") && human.contains("[world]"), "{human}");

    // list with filters
    let list = env.json(&["memories", "list", "demo"]);
    assert_eq!(list["total"], 2);
    let list = env.json(&["memories", "list", "demo", "--kind", "world", "--user-id", "u1", "--tag", "lang"]);
    assert_eq!(list["total"], 1);
    assert_eq!(list["memories"][0]["id"], id.as_str());
    let human = env.run_ok(&["memories", "list", "demo"]);
    assert!(human.contains(&id), "{human}");

    // get / update / history
    let m = env.json(&["memories", "get", "demo", &id]);
    assert_eq!(m["context"], "test");
    assert_eq!(m["user_id"], "u1");
    let m = env.json(&["memories", "update", "demo", &id, "--text", "Alice prefers Zig nowadays."]);
    assert_eq!(m["text"], "Alice prefers Zig nowadays.");
    let h = env.json(&["memories", "history", "demo", &id]);
    let actions: Vec<&str> = h["history"].as_array().unwrap().iter().map(|e| e["action"].as_str().unwrap()).collect();
    assert!(actions.contains(&"UPDATE"), "{actions:?}");
    let human = env.run_ok(&["memories", "history", "demo", &id]);
    assert!(human.contains("Alice prefers Zig"), "{human}");

    // documents / entities / models list don't fail on this bank
    env.json(&["documents", "list", "demo"]);
    env.json(&["entities", "list", "demo"]);
    env.json(&["models", "list", "demo"]);

    // delete: refused without --yes on non-TTY, then works
    env.cmd().args(["memories", "delete", "demo", &id]).assert().failure().stderr(predicate::str::contains("--yes"));
    env.run_ok(&["memories", "delete", "demo", &id, "--yes"]);
    env.cmd().args(["memories", "get", "demo", &id]).assert().failure().stderr(predicate::str::starts_with("error:"));

    // bulk delete requires a filter or --all
    env.cmd().args(["memories", "delete-all", "demo", "--yes"]).assert().failure();
    let d = env.json(&["memories", "delete-all", "demo", "--all", "--yes"]);
    assert_eq!(d["deleted"], 1);
    assert_eq!(env.json(&["memories", "list", "demo"])["total"], 0);
}

#[test]
fn retain_requires_content() {
    let env = setup();
    env.cmd().args(["retain", "demo", "   ", "--no-infer"]).assert().failure().stderr(predicate::str::contains("empty"));
    env.cmd().args(["recall", "demo", "q", "--kind", "bogus"]).assert().failure();
    env.cmd().args(["retain", "demo", "x", "--timestamp", "not-a-date"]).assert().failure();
}

#[test]
fn reflect_and_models_with_mock_llm() {
    let env = setup();
    env.run_ok(&["retain", "demo", "Carol is allergic to peanuts.", "--no-infer"]);
    let r = env.json(&["reflect", "demo", "What should we cook for Carol?", "--no-save-opinions"]);
    assert!(r["answer"].is_string());
    // The mock LLM answers `{}`; the model is still created (content may be empty / stale).
    let m = env.json(&["models", "create", "demo", "--name", "diet", "--question", "What are Carol's dietary needs?"]);
    let mid = m["id"].as_str().unwrap().to_string();
    assert_eq!(env.json(&["models", "show", "demo", &mid])["name"], "diet");
    assert_eq!(env.json(&["models", "list", "demo"])["mental_models"].as_array().unwrap().len(), 1);
    let human = env.run_ok(&["models", "list", "demo"]);
    assert!(human.contains("diet"), "{human}");
    env.cmd().args(["models", "refresh", "demo", &mid]).assert().stderr(predicate::str::contains("panicked").not());
    env.cmd().args(["models", "delete", "demo", &mid]).assert().failure();
    env.run_ok(&["models", "delete", "demo", &mid, "-y"]);
    env.cmd()
        .args(["models", "show", "demo", &mid])
        .assert()
        .failure()
        .stderr(predicate::str::contains("not found"));
    let rep = env.json(&["consolidate", "demo"]);
    assert_eq!(rep["bank_id"], "demo");
    env.json(&["worker", "run-once"]);
}

#[test]
fn init_writes_config() {
    let dir = tempfile::tempdir().unwrap();
    let dd = dir.path().join("home");
    let dd_s = dd.to_str().unwrap();
    let out = bare(dir.path()).args(["--data-dir", dd_s, "init", "--provider", "mock"]).assert().success();
    let stdout = String::from_utf8(out.get_output().stdout.clone()).unwrap();
    assert!(stdout.contains("Next steps"), "{stdout}");
    let path = dd.join("engram.toml");
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains("provider = \"mock\""), "{text}");

    // refuses to overwrite without --force
    bare(dir.path())
        .args(["--data-dir", dd_s, "init", "--provider", "ollama"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("--force"));
    // the generated config is picked up from --data-dir and is usable
    bare(dir.path()).args(["--data-dir", dd_s, "retain", "x", "hello world", "--no-infer"]).assert().success();
    let out = bare(dir.path()).args(["--data-dir", dd_s, "--json", "memories", "list", "x"]).assert().success();
    let v: Value = serde_json::from_slice(&out.get_output().stdout).unwrap();
    assert_eq!(v["total"], 1);

    bare(dir.path())
        .args(["--data-dir", dd_s, "init", "--provider", "ollama", "--model", "llama3.2", "--force"])
        .assert()
        .success();
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains("provider = \"ollama\"") && text.contains("model = \"llama3.2\""), "{text}");

    bare(dir.path())
        .args(["--data-dir", dd_s, "init", "--provider", "nope", "--force"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("valid providers"));
}

#[test]
fn config_masks_secrets() {
    let env = setup_with("api_key = \"sk-supersecret123\"");
    let out = env.run_ok(&["config"]);
    assert!(!out.contains("sk-supersecret123"), "{out}");
    assert!(out.contains("***"), "{out}");
    assert!(out.contains("provider = \"mock\""), "{out}");
    let out = env.run_ok(&["config", "--show-secrets"]);
    assert!(out.contains("sk-supersecret123"), "{out}");
    let v = env.json(&["config"]);
    assert_eq!(v["llm"]["api_key"], "***");
    // --data-dir overrides the file
    let out = env.run_ok(&["--data-dir", "elsewhere", "config"]);
    assert!(out.contains("data_dir = \"elsewhere\""), "{out}");
}

// ------------------------------------------------------------------ remote

struct ServerGuard(Child);

impl Drop for ServerGuard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port()
}

fn start_server(env: &Env, port: u16, api_key: Option<&str>) -> ServerGuard {
    let mut cmd = std::process::Command::new(env!("CARGO_BIN_EXE_engram"));
    cmd.current_dir(env.dir.path())
        .arg("--config")
        .arg(&env.config)
        .args(["serve", "--host", "127.0.0.1", "--port", &port.to_string(), "--no-ui", "--no-worker"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    for v in ENV_VARS {
        cmd.env_remove(v);
    }
    if let Some(k) = api_key {
        cmd.arg("--api-key").arg(k);
    }
    let mut guard = ServerGuard(cmd.spawn().expect("spawn engram serve"));
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        if std::net::TcpStream::connect(("127.0.0.1", port)).is_ok() {
            return guard;
        }
        if let Ok(Some(status)) = guard.0.try_wait() {
            panic!("engram serve exited early: {status}");
        }
        assert!(Instant::now() < deadline, "server did not start");
        std::thread::sleep(Duration::from_millis(100));
    }
}

#[test]
fn remote_mode_against_running_server() {
    let env = setup();
    let port = free_port();
    let _server = start_server(&env, port, None);
    let url = format!("http://127.0.0.1:{port}");

    let remote = |args: &[&str]| -> Value {
        let mut c = bare(env.dir.path());
        c.args(["--url", &url, "--json"]).args(args);
        let out = c.assert().success().get_output().stdout.clone();
        serde_json::from_slice(&out).expect("json")
    };

    let b = remote(&["banks", "create", "rb", "--name", "Remote"]);
    assert_eq!(b["name"], "Remote");
    let r = remote(&["retain", "rb", "Dana runs the Berlin office.", "--no-infer", "--document-id", "doc-1"]);
    let id = r["memories"][0]["id"].as_str().unwrap().to_string();
    let rec = remote(&["recall", "rb", "Who runs the Berlin office?"]);
    assert!(rec["results"].as_array().unwrap().iter().any(|h| h["memory"]["id"] == id.as_str()));
    let list = remote(&["memories", "list", "rb"]);
    assert_eq!(list["total"], 1);
    let docs = remote(&["documents", "list", "rb"]);
    assert_eq!(docs["documents"][0]["id"], "doc-1");
    let show = remote(&["banks", "show", "rb"]);
    assert_eq!(show["stats"]["total_memories"], 1);
    let cfg = remote(&["config"]);
    assert_eq!(cfg["llm"]["provider"], "mock");

    // env var works too, and errors map to a non-zero exit
    bare(env.dir.path())
        .env("ENGRAM_URL", &url)
        .args(["banks", "show", "nope"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("not found"));
    bare(env.dir.path()).args(["--url", &url, "banks", "delete", "rb"]).assert().failure();
    remote(&["banks", "delete", "rb", "--yes"]);
    // serve is local-only
    bare(env.dir.path()).args(["--url", &url, "serve"]).assert().failure();
}

#[test]
fn remote_mode_with_api_key() {
    let env = setup();
    let port = free_port();
    let _server = start_server(&env, port, Some("s3cret"));
    let url = format!("http://127.0.0.1:{port}");
    bare(env.dir.path())
        .args(["--url", &url, "banks", "list"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("unauthorized"));
    bare(env.dir.path()).args(["--url", &url, "--api-key", "s3cret", "banks", "list"]).assert().success();
    bare(env.dir.path()).env("ENGRAM_API_KEY", "s3cret").args(["--url", &url, "banks", "list"]).assert().success();
}

#[test]
fn unreachable_server_is_a_clean_error() {
    let dir = tempfile::tempdir().unwrap();
    bare(dir.path())
        .args(["--url", "http://127.0.0.1:1", "banks", "list"])
        .assert()
        .failure()
        .stderr(predicate::str::starts_with("error:").and(predicate::str::contains("cannot connect")));
}
