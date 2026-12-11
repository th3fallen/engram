//! LLM providers: OpenAI-compatible chat completions (most providers), Ollama native `/api/chat`,
//! Anthropic Messages API, and the mock.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};

use async_trait::async_trait;
use engram_types::testing::MockLlm;
use engram_types::{Error, Llm, LlmConfig, LlmRequest, LlmResponse, Result, Role};
use serde_json::{Map, Value, json};
use tokio::sync::Semaphore;

use crate::http::{Http, HttpFailure, Kind, join};
use crate::util::{non_empty, resolve_key, strip_json_fence, strip_reasoning};

/// Wire protocol spoken by a provider.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Protocol {
    OpenAi,
    Azure,
    Ollama,
    Anthropic,
    Mock,
}

/// Structured-output support of an OpenAI-compatible provider.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum JsonSupport {
    /// `response_format: {type: json_schema}` and `json_object`.
    Schema,
    /// Only `json_object`.
    Object,
    /// `json_schema` only (no `json_object`; e.g. LM Studio).
    SchemaOnly,
}

struct Preset {
    name: &'static str,
    protocol: Protocol,
    base_url: Option<&'static str>,
    key_env: &'static [&'static str],
    key_required: bool,
    json: JsonSupport,
    default_model: &'static str,
}

const fn p(
    name: &'static str,
    base_url: &'static str,
    key_env: &'static [&'static str],
    json: JsonSupport,
    default_model: &'static str,
) -> Preset {
    Preset { name, protocol: Protocol::OpenAi, base_url: Some(base_url), key_env, key_required: true, json, default_model }
}

const fn local(name: &'static str, base_url: &'static str, key_env: &'static [&'static str], json: JsonSupport) -> Preset {
    Preset { name, protocol: Protocol::OpenAi, base_url: Some(base_url), key_env, key_required: false, json, default_model: "" }
}

use JsonSupport::{Object, Schema, SchemaOnly};

static PRESETS: &[Preset] = &[
    p("openai", "https://api.openai.com/v1", &["OPENAI_API_KEY"], Schema, "gpt-5-mini"),
    Preset {
        name: "anthropic",
        protocol: Protocol::Anthropic,
        base_url: Some("https://api.anthropic.com"),
        key_env: &["ANTHROPIC_API_KEY"],
        key_required: true,
        json: Object,
        default_model: "claude-sonnet-4-5",
    },
    p("gemini", "https://generativelanguage.googleapis.com/v1beta/openai", &["GEMINI_API_KEY", "GOOGLE_API_KEY"], Schema, "gemini-2.5-flash"),
    Preset {
        name: "ollama",
        protocol: Protocol::Ollama,
        base_url: Some("http://localhost:11434"),
        key_env: &["OLLAMA_API_KEY"],
        key_required: false,
        json: Schema,
        default_model: "qwen3:8b",
    },
    local("lmstudio", "http://localhost:1234/v1", &["LMSTUDIO_API_KEY", "LM_API_TOKEN"], SchemaOnly),
    local("vllm", "http://localhost:8000/v1", &["VLLM_API_KEY"], Schema),
    p("groq", "https://api.groq.com/openai/v1", &["GROQ_API_KEY"], Schema, "llama-3.3-70b-versatile"),
    p("openrouter", "https://openrouter.ai/api/v1", &["OPENROUTER_API_KEY"], Schema, "openai/gpt-5-mini"),
    p("together", "https://api.together.xyz/v1", &["TOGETHER_API_KEY", "TOGETHERAI_API_KEY"], Schema, "meta-llama/Llama-3.3-70B-Instruct-Turbo"),
    p("fireworks", "https://api.fireworks.ai/inference/v1", &["FIREWORKS_API_KEY"], Schema, "accounts/fireworks/models/llama-v3p3-70b-instruct"),
    p("deepseek", "https://api.deepseek.com/v1", &["DEEPSEEK_API_KEY"], Object, "deepseek-chat"),
    p("mistral", "https://api.mistral.ai/v1", &["MISTRAL_API_KEY"], Schema, "mistral-small-latest"),
    p("xai", "https://api.x.ai/v1", &["XAI_API_KEY"], Schema, "grok-3-mini"),
    p("perplexity", "https://api.perplexity.ai", &["PERPLEXITY_API_KEY", "PPLX_API_KEY"], Schema, "sonar"),
    p("cerebras", "https://api.cerebras.ai/v1", &["CEREBRAS_API_KEY"], Schema, "llama-3.3-70b"),
    p("sambanova", "https://api.sambanova.ai/v1", &["SAMBANOVA_API_KEY"], Object, "Meta-Llama-3.3-70B-Instruct"),
    p("deepinfra", "https://api.deepinfra.com/v1/openai", &["DEEPINFRA_API_KEY", "DEEPINFRA_TOKEN"], Schema, "meta-llama/Llama-3.3-70B-Instruct"),
    p("nebius", "https://api.studio.nebius.com/v1", &["NEBIUS_API_KEY"], Schema, "meta-llama/Llama-3.3-70B-Instruct"),
    p("hyperbolic", "https://api.hyperbolic.xyz/v1", &["HYPERBOLIC_API_KEY"], Object, "meta-llama/Llama-3.3-70B-Instruct"),
    p("novita", "https://api.novita.ai/v3/openai", &["NOVITA_API_KEY"], Object, "meta-llama/llama-3.3-70b-instruct"),
    p("moonshot", "https://api.moonshot.ai/v1", &["MOONSHOT_API_KEY"], Object, "kimi-k2-0905-preview"),
    p("zhipu", "https://open.bigmodel.cn/api/paas/v4", &["ZHIPUAI_API_KEY", "ZHIPU_API_KEY", "ZAI_API_KEY"], Object, "glm-4.5-flash"),
    p("qwen", "https://dashscope-intl.aliyuncs.com/compatible-mode/v1", &["DASHSCOPE_API_KEY", "QWEN_API_KEY"], Object, "qwen-plus"),
    Preset {
        name: "azure",
        protocol: Protocol::Azure,
        base_url: None,
        key_env: &["AZURE_OPENAI_API_KEY", "AZURE_API_KEY"],
        key_required: true,
        json: Schema,
        default_model: "",
    },
    local("litellm", "http://localhost:4000", &["LITELLM_API_KEY", "LITELLM_MASTER_KEY"], Schema),
    Preset {
        name: "openai_compatible",
        protocol: Protocol::OpenAi,
        base_url: None,
        key_env: &[],
        key_required: false,
        json: Schema,
        default_model: "",
    },
    Preset { name: "mock", protocol: Protocol::Mock, base_url: None, key_env: &[], key_required: false, json: Schema, default_model: "mock" },
];

static NAMES: &[&str] = &[
    "openai",
    "anthropic",
    "gemini",
    "ollama",
    "lmstudio",
    "vllm",
    "groq",
    "openrouter",
    "together",
    "fireworks",
    "deepseek",
    "mistral",
    "xai",
    "perplexity",
    "cerebras",
    "sambanova",
    "deepinfra",
    "nebius",
    "hyperbolic",
    "novita",
    "moonshot",
    "zhipu",
    "qwen",
    "azure",
    "litellm",
    "openai_compatible",
    "mock",
];

pub(crate) fn provider_names() -> &'static [&'static str] {
    NAMES
}

const DEFAULT_AZURE_API_VERSION: &str = "2024-10-21";

pub(crate) fn build(cfg: &LlmConfig) -> Result<Arc<dyn Llm>> {
    let provider = cfg.provider.trim().to_lowercase().replace('-', "_");
    let provider = match provider.as_str() {
        "openai_compat" | "compatible" | "custom" => "openai_compatible".to_string(),
        "lm_studio" => "lmstudio".to_string(),
        "dashscope" => "qwen".to_string(),
        "google" => "gemini".to_string(),
        "grok" => "xai".to_string(),
        "azure_openai" => "azure".to_string(),
        "claude" => "anthropic".to_string(),
        _ => provider,
    };
    let Some(preset) = PRESETS.iter().find(|p| p.name == provider) else {
        return Err(Error::Config(format!(
            "unknown LLM provider `{}`; valid providers: {}",
            cfg.provider,
            NAMES.join(", ")
        )));
    };
    if preset.protocol == Protocol::Mock {
        return Ok(Arc::new(MockLlm::new()));
    }
    let base_url = match non_empty(&cfg.base_url).or(preset.base_url.map(String::from)) {
        Some(b) => b.trim_end_matches('/').to_string(),
        None => {
            return Err(Error::Config(format!(
                "LLM provider `{}` requires `base_url` (ENGRAM_LLM_BASE_URL)",
                preset.name
            )));
        }
    };
    let model = non_empty(&Some(cfg.model.clone())).unwrap_or_else(|| preset.default_model.to_string());
    if model.is_empty() {
        return Err(Error::Config(format!("LLM provider `{}` requires `model`", preset.name)));
    }
    let key = resolve_key("LLM", preset.name, &cfg.api_key, &cfg.api_key_env, preset.key_env, preset.key_required)?;
    let common = Common {
        provider: preset.name.to_string(),
        model,
        http: Http::new(cfg.timeout_secs, cfg.max_retries)?,
        sem: Arc::new(Semaphore::new(cfg.concurrency.max(1))),
        temperature: cfg.temperature,
        max_tokens: cfg.max_tokens.max(1),
        disable_thinking: cfg.disable_thinking,
    };
    Ok(match preset.protocol {
        Protocol::Ollama => Arc::new(OllamaLlm::new(common, &base_url, key)),
        Protocol::Anthropic => Arc::new(AnthropicLlm { c: common, base_url, key: key.unwrap_or_default() }),
        Protocol::Azure => {
            let version = non_empty(&cfg.api_version).unwrap_or_else(|| DEFAULT_AZURE_API_VERSION.to_string());
            Arc::new(OpenAiLlm::new(common, &base_url, key, preset.json, Some(version)))
        }
        Protocol::OpenAi => Arc::new(OpenAiLlm::new(common, &base_url, key, preset.json, None)),
        Protocol::Mock => Arc::new(MockLlm::new()),
    })
}

struct Common {
    provider: String,
    model: String,
    http: Http,
    sem: Arc<Semaphore>,
    temperature: f32,
    max_tokens: u32,
    disable_thinking: bool,
}

impl Common {
    fn label(&self) -> String {
        format!("{}/{}", self.provider, self.model)
    }

    async fn permit(&self) -> Result<tokio::sync::SemaphorePermit<'_>> {
        self.sem.acquire().await.map_err(|_| Error::Llm("LLM client closed".into()))
    }
}

fn role_str(r: Role) -> &'static str {
    match r {
        Role::System => "system",
        Role::User | Role::Tool => "user",
        Role::Assistant => "assistant",
    }
}

fn wants_json(req: &LlmRequest) -> bool {
    req.json || req.json_schema.is_some()
}

/// Instruction appended to the system prompt when JSON output is wanted but cannot be enforced
/// natively (or to satisfy APIs that require the word "JSON" in the prompt).
fn json_instruction(schema: Option<&Value>) -> String {
    let mut s = String::from(
        "Respond with only a single valid JSON object. Do not add any prose, explanations or Markdown code fences.",
    );
    if let Some(schema) = schema {
        s.push_str("\nThe JSON object must conform to this JSON schema:\n");
        s.push_str(&serde_json::to_string(schema).unwrap_or_default());
    }
    s
}

fn with_system_suffix(system: Option<&str>, suffix: &str) -> String {
    match system.map(str::trim).filter(|s| !s.is_empty()) {
        Some(s) => format!("{s}\n\n{suffix}"),
        None => suffix.to_string(),
    }
}

fn finish_text(raw: &str, json: bool) -> String {
    let t = strip_reasoning(raw);
    if json { strip_json_fence(&t) } else { t }
}

fn u32_at(v: &Value, ptr: &str) -> Option<u32> {
    v.pointer(ptr).and_then(Value::as_u64).map(|n| n.min(u32::MAX as u64) as u32)
}

// ---------------------------------------------------------------------------
// OpenAI-compatible chat completions
// ---------------------------------------------------------------------------

/// Response-format levels, downgraded on 400s that mention it.
const RF_SCHEMA: u8 = 0;
const RF_OBJECT: u8 = 1;
const RF_NONE: u8 = 2;

pub(crate) struct OpenAiLlm {
    c: Common,
    url: String,
    headers: Vec<(String, String)>,
    json_support: JsonSupport,
    /// Current response_format level (see RF_*), only ever increases.
    rf_level: AtomicU8,
    /// Server rejected `temperature` (e.g. OpenAI reasoning models).
    no_temperature: AtomicBool,
    /// Server wants `max_completion_tokens` instead of `max_tokens`.
    use_max_completion_tokens: AtomicBool,
    /// `max_tokens` / `max_completion_tokens` already switched once.
    tokens_toggled: AtomicBool,
    /// Server rejected provider-specific extras (thinking switches).
    no_extras: AtomicBool,
    /// Azure: the deployment is in the URL, so `model` is optional in the body.
    azure: bool,
}

impl OpenAiLlm {
    fn new(c: Common, base_url: &str, key: Option<String>, json_support: JsonSupport, azure_version: Option<String>) -> Self {
        let mut headers = Vec::new();
        let azure = azure_version.is_some();
        let url = if let Some(version) = azure_version {
            if let Some(k) = key {
                headers.push(("api-key".to_string(), k));
            }
            if base_url.contains("/openai/v1") {
                // New Azure "v1" API: OpenAI-style paths, model in the body.
                join(base_url, "chat/completions")
            } else if base_url.contains("/deployments/") {
                format!("{}/chat/completions?api-version={version}", base_url)
            } else {
                let base = base_url.trim_end_matches("/openai");
                format!("{base}/openai/deployments/{}/chat/completions?api-version={version}", c.model)
            }
        } else {
            if let Some(k) = key {
                headers.push(("Authorization".to_string(), format!("Bearer {k}")));
            }
            if c.provider == "openrouter" {
                headers.push(("X-Title".to_string(), "engram".to_string()));
            }
            if base_url.ends_with("/chat/completions") { base_url.to_string() } else { join(base_url, "chat/completions") }
        };
        let m = c.model.to_lowercase();
        let m = m.rsplit('/').next().unwrap_or(&m).to_string();
        // OpenAI reasoning models reject custom temperature and `max_tokens`.
        let reasoning_model = m.starts_with("gpt-5") || m.starts_with("o1") || m.starts_with("o3") || m.starts_with("o4");
        let openai_like = matches!(c.provider.as_str(), "openai" | "azure");
        let rf = match json_support {
            JsonSupport::Object => RF_OBJECT,
            _ => RF_SCHEMA,
        };
        Self {
            url,
            headers,
            json_support,
            rf_level: AtomicU8::new(rf),
            no_temperature: AtomicBool::new(openai_like && reasoning_model),
            use_max_completion_tokens: AtomicBool::new(openai_like),
            tokens_toggled: AtomicBool::new(false),
            no_extras: AtomicBool::new(false),
            azure,
            c,
        }
    }

    fn body(&self, req: &LlmRequest) -> Value {
        let json = wants_json(req);
        let rf = self.rf_level.load(Ordering::Relaxed);
        let schema = req.json_schema.as_ref();
        let mut system = req.system.clone();
        if json {
            // Native schema enforcement makes the schema text redundant; otherwise put it in the prompt.
            let native_schema = rf == RF_SCHEMA && (schema.is_some() || self.json_support == JsonSupport::SchemaOnly);
            let suffix = json_instruction(if native_schema { None } else { schema });
            system = Some(with_system_suffix(system.as_deref(), &suffix));
        }
        let mut messages = Vec::with_capacity(req.messages.len() + 1);
        if let Some(s) = system.filter(|s| !s.trim().is_empty()) {
            messages.push(json!({"role": "system", "content": s}));
        }
        for m in &req.messages {
            messages.push(json!({"role": role_str(m.role), "content": m.content}));
        }
        let mut body = Map::new();
        if !(self.azure && !self.url.contains("/openai/v1")) {
            body.insert("model".into(), json!(self.c.model));
        }
        body.insert("messages".into(), Value::Array(messages));
        if !self.no_temperature.load(Ordering::Relaxed) {
            body.insert("temperature".into(), json!(req.temperature.unwrap_or(self.c.temperature)));
        }
        let max_tokens = req.max_tokens.unwrap_or(self.c.max_tokens);
        let key = if self.use_max_completion_tokens.load(Ordering::Relaxed) { "max_completion_tokens" } else { "max_tokens" };
        body.insert(key.into(), json!(max_tokens));
        body.insert("stream".into(), json!(false));
        if json {
            let schema_fmt = |s: &Value| json!({"type": "json_schema", "json_schema": {"name": "response", "schema": s, "strict": false}});
            match rf {
                RF_SCHEMA => {
                    let rf = match (schema, self.json_support) {
                        (Some(s), _) => schema_fmt(s),
                        (None, JsonSupport::SchemaOnly) => schema_fmt(&json!({"type": "object"})),
                        (None, _) => json!({"type": "json_object"}),
                    };
                    body.insert("response_format".into(), rf);
                }
                RF_OBJECT => {
                    let rf = if self.json_support == JsonSupport::SchemaOnly {
                        schema_fmt(&json!({"type": "object"}))
                    } else {
                        json!({"type": "json_object"})
                    };
                    body.insert("response_format".into(), rf);
                }
                _ => {}
            }
        }
        if self.c.disable_thinking && !self.no_extras.load(Ordering::Relaxed) {
            match self.c.provider.as_str() {
                "vllm" => {
                    body.insert("chat_template_kwargs".into(), json!({"enable_thinking": false}));
                }
                "qwen" => {
                    body.insert("enable_thinking".into(), json!(false));
                }
                _ => {}
            }
        }
        Value::Object(body)
    }

    /// Adjust request parameters after a 400/422. Returns true if a retry makes sense.
    fn downgrade(&self, f: &HttpFailure, json: bool) -> bool {
        if !f.is_bad_request() {
            return false;
        }
        let b = f.body_lc();
        if json
            && (b.contains("response_format") || b.contains("json_schema") || b.contains("json_object") || b.contains("structured output"))
        {
            let cur = self.rf_level.load(Ordering::Relaxed);
            if cur < RF_NONE {
                let next = if self.json_support == JsonSupport::SchemaOnly { RF_NONE } else { cur + 1 };
                tracing::warn!(provider = %self.c.provider, "server rejected response_format; downgrading (level {cur} -> {next})");
                self.rf_level.store(next, Ordering::Relaxed);
                return true;
            }
        }
        if b.contains("max_completion_tokens") && !self.tokens_toggled.swap(true, Ordering::Relaxed) {
            // Either "use max_completion_tokens instead" or "unknown parameter max_completion_tokens".
            let cur = self.use_max_completion_tokens.load(Ordering::Relaxed);
            self.use_max_completion_tokens.store(!cur, Ordering::Relaxed);
            return true;
        }
        if b.contains("temperature") && !self.no_temperature.load(Ordering::Relaxed) {
            self.no_temperature.store(true, Ordering::Relaxed);
            return true;
        }
        if (b.contains("enable_thinking") || b.contains("chat_template_kwargs")) && !self.no_extras.load(Ordering::Relaxed) {
            self.no_extras.store(true, Ordering::Relaxed);
            return true;
        }
        false
    }
}

#[async_trait]
impl Llm for OpenAiLlm {
    async fn complete(&self, req: &LlmRequest) -> Result<LlmResponse> {
        let json = wants_json(req);
        let _permit = self.c.permit().await?;
        let mut downgrades = 0;
        let v = loop {
            let body = self.body(req);
            let res = self
                .c
                .http
                .send_json(|cl| {
                    let mut rb = cl.post(&self.url).json(&body);
                    for (k, v) in &self.headers {
                        rb = rb.header(k, v);
                    }
                    rb
                })
                .await;
            match res {
                Ok(v) => break v,
                Err(f) if downgrades < 5 && self.downgrade(&f, json) => downgrades += 1,
                Err(f) => return Err(f.into_error(Kind::Llm, &self.c.label())),
            }
        };
        let choice = v.pointer("/choices/0").ok_or_else(|| {
            Error::Llm(format!("{}: response has no choices: {}", self.c.label(), crate::http::truncate(&v.to_string(), 300)))
        })?;
        let content = match choice.pointer("/message/content") {
            Some(Value::String(s)) => s.clone(),
            Some(Value::Array(parts)) => parts.iter().filter_map(|p| p.get("text").and_then(Value::as_str)).collect::<Vec<_>>().join(""),
            _ => {
                if let Some(r) = choice.pointer("/message/refusal").and_then(Value::as_str) {
                    return Err(Error::Llm(format!("{}: model refused: {r}", self.c.label())));
                }
                String::new()
            }
        };
        Ok(LlmResponse {
            text: finish_text(&content, json),
            input_tokens: u32_at(&v, "/usage/prompt_tokens"),
            output_tokens: u32_at(&v, "/usage/completion_tokens"),
        })
    }

    fn name(&self) -> String {
        self.c.label()
    }
}

// ---------------------------------------------------------------------------
// Ollama native /api/chat
// ---------------------------------------------------------------------------

pub(crate) struct OllamaLlm {
    c: Common,
    url: String,
    key: Option<String>,
    /// Server/model rejected the `think` field.
    no_think: AtomicBool,
}

/// Derive the Ollama host root from a base URL that may end in `/v1` or `/api`.
pub(crate) fn ollama_root(base_url: &str) -> String {
    let mut b = base_url.trim_end_matches('/').to_string();
    for suffix in ["/v1", "/api"] {
        if b.ends_with(suffix) {
            b.truncate(b.len() - suffix.len());
        }
    }
    b.trim_end_matches('/').to_string()
}

impl OllamaLlm {
    fn new(c: Common, base_url: &str, key: Option<String>) -> Self {
        let url = join(&ollama_root(base_url), "api/chat");
        Self { c, url, key, no_think: AtomicBool::new(false) }
    }

    fn body(&self, req: &LlmRequest) -> Value {
        let json = wants_json(req);
        let mut system = req.system.clone();
        if json {
            // The schema is enforced via `format`, but stating it helps smaller models.
            system = Some(with_system_suffix(system.as_deref(), &json_instruction(req.json_schema.as_ref())));
        }
        let mut messages = Vec::new();
        if let Some(s) = system.filter(|s| !s.trim().is_empty()) {
            messages.push(json!({"role": "system", "content": s}));
        }
        for m in &req.messages {
            messages.push(json!({"role": role_str(m.role), "content": m.content}));
        }
        let mut body = json!({
            "model": self.c.model,
            "messages": messages,
            "stream": false,
            "keep_alive": "30m",
            "options": {
                "temperature": req.temperature.unwrap_or(self.c.temperature),
                "num_predict": req.max_tokens.unwrap_or(self.c.max_tokens),
                "num_ctx": 16384,
            },
        });
        if self.c.disable_thinking && !self.no_think.load(Ordering::Relaxed) {
            body["think"] = json!(false);
        }
        if json {
            body["format"] = match &req.json_schema {
                Some(s) => s.clone(),
                None => json!("json"),
            };
        }
        body
    }
}

#[async_trait]
impl Llm for OllamaLlm {
    async fn complete(&self, req: &LlmRequest) -> Result<LlmResponse> {
        let json = wants_json(req);
        let _permit = self.c.permit().await?;
        let mut retried = false;
        let v = loop {
            let body = self.body(req);
            let res = self
                .c
                .http
                .send_json(|cl| {
                    let mut rb = cl.post(&self.url).json(&body);
                    if let Some(k) = &self.key {
                        rb = rb.bearer_auth(k);
                    }
                    rb
                })
                .await;
            match res {
                Ok(v) => break v,
                Err(f) if !retried && f.is_bad_request() && f.body_lc().contains("think") && !self.no_think.load(Ordering::Relaxed) => {
                    self.no_think.store(true, Ordering::Relaxed);
                    retried = true;
                }
                Err(f) => {
                    let mut e = f.clone().into_error(Kind::Llm, &self.c.label());
                    if f.status == Some(404) && f.body_lc().contains("not found") {
                        e = Error::Llm(format!("{e} (try `ollama pull {}`)", self.c.model));
                    }
                    return Err(e);
                }
            }
        };
        if let Some(err) = v.get("error").and_then(Value::as_str) {
            return Err(Error::Llm(format!("{}: {err}", self.c.label())));
        }
        let content = v.pointer("/message/content").and_then(Value::as_str).unwrap_or_default();
        Ok(LlmResponse {
            text: finish_text(content, json),
            input_tokens: u32_at(&v, "/prompt_eval_count"),
            output_tokens: u32_at(&v, "/eval_count"),
        })
    }

    fn name(&self) -> String {
        self.c.label()
    }
}

// ---------------------------------------------------------------------------
// Anthropic Messages API
// ---------------------------------------------------------------------------

pub(crate) struct AnthropicLlm {
    c: Common,
    base_url: String,
    key: String,
}

impl AnthropicLlm {
    fn body(&self, req: &LlmRequest) -> Value {
        let json = wants_json(req);
        let mut system_parts: Vec<String> = req.system.iter().filter(|s| !s.trim().is_empty()).cloned().collect();
        // Anthropic wants strictly alternating user/assistant turns starting with user.
        let mut msgs: Vec<(&'static str, String)> = Vec::new();
        for m in &req.messages {
            let role = match m.role {
                Role::System => {
                    system_parts.push(m.content.clone());
                    continue;
                }
                Role::Assistant => "assistant",
                Role::User | Role::Tool => "user",
            };
            match msgs.last_mut() {
                Some((r, content)) if *r == role => {
                    content.push_str("\n\n");
                    content.push_str(&m.content);
                }
                _ => msgs.push((role, m.content.clone())),
            }
        }
        if msgs.first().is_some_and(|(r, _)| *r == "assistant") {
            msgs.insert(0, ("user", "(conversation start)".to_string()));
        }
        if msgs.is_empty() {
            // Only a system prompt: send it as the user turn.
            let content = if system_parts.is_empty() { "Hello".to_string() } else { system_parts.join("\n\n") };
            system_parts.clear();
            msgs.push(("user", content));
        }
        let mut system = system_parts.join("\n\n");
        if json {
            system = with_system_suffix(Some(&system), &json_instruction(req.json_schema.as_ref()));
        }
        let mut body = json!({
            "model": self.c.model,
            "max_tokens": req.max_tokens.unwrap_or(self.c.max_tokens),
            "messages": msgs.iter().map(|(r, c)| json!({"role": r, "content": c})).collect::<Vec<_>>(),
            "temperature": req.temperature.unwrap_or(self.c.temperature).clamp(0.0, 1.0),
        });
        if !system.trim().is_empty() {
            body["system"] = json!(system);
        }
        body
    }
}

#[async_trait]
impl Llm for AnthropicLlm {
    async fn complete(&self, req: &LlmRequest) -> Result<LlmResponse> {
        let json = wants_json(req);
        let body = self.body(req);
        let url = if self.base_url.ends_with("/v1") { join(&self.base_url, "messages") } else { join(&self.base_url, "v1/messages") };
        let _permit = self.c.permit().await?;
        let v = self
            .c
            .http
            .send_json(|cl| {
                cl.post(&url)
                    .header("x-api-key", &self.key)
                    .header("anthropic-version", "2023-06-01")
                    .json(&body)
            })
            .await
            .map_err(|f| f.into_error(Kind::Llm, &self.c.label()))?;
        let text = v
            .get("content")
            .and_then(Value::as_array)
            .map(|parts| {
                parts
                    .iter()
                    .filter(|p| p.get("type").and_then(Value::as_str) == Some("text"))
                    .filter_map(|p| p.get("text").and_then(Value::as_str))
                    .collect::<Vec<_>>()
                    .join("")
            })
            .unwrap_or_default();
        Ok(LlmResponse {
            text: finish_text(&text, json),
            input_tokens: u32_at(&v, "/usage/input_tokens"),
            output_tokens: u32_at(&v, "/usage/output_tokens"),
        })
    }

    fn name(&self) -> String {
        self.c.label()
    }
}
