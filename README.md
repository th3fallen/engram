# engram

Long-term memory for AI agents, in Rust. engram combines the ideas of
[mem0](https://github.com/mem0ai/mem0) (LLM fact extraction, hybrid search, entity linking, a simple
`add`/`search` API) and [Hindsight](https://github.com/hindsightai/hindsight) (retain / recall / reflect,
four-strategy retrieval with rank fusion and reranking, consolidated observations, opinions, mental
models, dispositions, memory defense) in a **single self-contained binary**.

There's no Qdrant, Docker or Python runtime: storage is embedded SQLite (FTS5 + an exact in-memory
vector index) by default, or PostgreSQL with pgvector when you want a shared server. Embeddings and
reranking run in-process via ONNX. The LLM can be local (Ollama, LM Studio, vLLM) or any of 25+
hosted providers.

```
engram serve      →  REST API · mem0-compatible API · MCP (HTTP + stdio) · web UI · background worker
engram <command>  →  the same engine from the command line (embedded, or --url to a server)
```

## Features

| | engram | mem0 | Hindsight |
|---|---|---|---|
| LLM fact extraction (self-contained facts, absolute dates, entities) | ✅ | ✅ | ✅ |
| ADD-only append with dedup, or LLM ADD/UPDATE/DELETE reconcile | ✅ both (`retain.mode`) | ✅ | – |
| Memory kinds: world facts, experiences, observations, opinions | ✅ | – | ✅ |
| Retrieval: semantic + BM25 + entity/link graph + temporal | ✅ | partial | ✅ |
| Reciprocal rank fusion + cross-encoder rerank + token budget | ✅ | – | ✅ |
| Relative-time queries ("what happened last week?") | ✅ | ✅ | ✅ |
| Entity resolution with aliases, co-occurrence graph | ✅ | ✅ | ✅ |
| Background consolidation into observations (evidence, proof count) | ✅ | – | ✅ |
| Reflect: agentic multi-round reasoning, opinions with confidence | ✅ | – | ✅ |
| Bank disposition (skepticism / literalism / empathy), background | ✅ | – | ✅ |
| Mental models (standing answers refreshed in the background) | ✅ | – | ✅ |
| Memory defense: ~35 secret patterns + optional PII, redact or block | ✅ | – | ✅ |
| Documents (re-retaining a document id replaces its memories) | ✅ | – | ✅ |
| History / audit trail per memory | ✅ | ✅ | – |
| Scopes: banks + user_id / agent_id / run_id / tags / metadata filters | ✅ | ✅ | ✅ |
| REST API, mem0-compatible routes, MCP (HTTP per bank + stdio) | ✅ | ✅ | ✅ |
| Web UI | ✅ | hosted | ✅ |
| SDKs: Rust, Python (+ mem0 drop-in, OpenAI/Anthropic wrappers), TypeScript | ✅ | ✅ | ✅ |
| Runs as one binary with embedded storage and local models | ✅ | – | – |

## Quick start (macOS / Linux / Windows)

You need an LLM; the commands below use [Ollama](https://ollama.com) locally. Prebuilt `engram`
binaries for macOS (Apple silicon), Linux (x64, arm64; glibc 2.38+, e.g. Ubuntu 24.04) and Windows
are on the [releases page](https://github.com/th3fallen/engram/releases):

```sh
ollama pull qwen3:8b

# macOS (Apple silicon); for Linux use x86_64-unknown-linux-gnu or aarch64-unknown-linux-gnu
curl -fsSL https://github.com/th3fallen/engram/releases/download/v0.1.0/engram-v0.1.0-aarch64-apple-darwin.tar.gz | tar xz
sudo mv engram-v0.1.0-aarch64-apple-darwin/engram /usr/local/bin/
```

Or build from source with Rust 1.85+ (`cargo build --release -p engram-cli`; the binary is
`target/release/engram`).

Create `engram.toml` (or run `engram init --provider ollama --model qwen3:8b`):

```toml
[llm]
provider = "ollama"
model = "qwen3:8b"          # qwen3:30b gives noticeably better extraction/consolidation if you have the VRAM

[embedding]
provider = "local"          # BAAI/bge-small-en-v1.5, downloaded on first use (~130 MB)

[reranker]
provider = "local"          # BAAI/bge-reranker-base, downloaded on first use (~1 GB)
```

Then:

```sh
engram serve
```

Open http://127.0.0.1:8888 for the web UI. See [engram.example.toml](engram.example.toml) for every option;
any option can also be set with `ENGRAM_*` environment variables (e.g. `ENGRAM_LLM_MODEL`).

### PostgreSQL instead of SQLite

By default everything lives in one SQLite file (`<data_dir>/engram.db`). To share memory between
several engram servers, or to use a managed database, point engram at PostgreSQL 14+ with the
[pgvector](https://github.com/pgvector/pgvector) extension (available on Supabase, Neon, Amazon RDS /
Aurora, Google Cloud SQL / AlloyDB, Azure, and in the `pgvector/pgvector` Docker image):

```toml
[storage]
url = "postgres://engram:secret@db.internal:5432/engram?sslmode=require"   # or ENGRAM_DATABASE_URL
schema = "engram"           # created if missing; tables live here
```

engram creates the extension (if your role may), the schema and its tables on first start. TLS
certificates are always verified against the public web roots; add `sslrootcert=/path/ca.pem` for a
private CA (for example Amazon RDS), or `sslmode=disable` for a local server without TLS. Use a direct
or session-pooled connection, not a transaction pooler. The same store test suite runs against both backends.
Moving existing data between backends is not automated yet.

### CLI

```sh
engram retain demo "I started at Northwind Labs last Monday. My manager is Priya Raman." --timestamp 2026-11-20
engram recall demo "Who is my manager?"
engram reflect demo "What should I prepare for my first 1:1?"
engram memories list demo --kind observation
engram models create demo --name diet --question "What are the user's dietary constraints?"
engram documents reprocess demo --all   # re-extract stored conversations with the current model and prompts
engram --url http://127.0.0.1:8888 recall demo "..."     # same commands against a running server
```

Every command supports `--json`. Run `engram <command> --help` for all flags.

### Use it from Claude Code / Cursor (MCP)

```sh
# HTTP (server running); tools are bound to the bank in the path
claude mcp add --transport http engram http://127.0.0.1:8888/mcp/default
# or stdio, no server needed
claude mcp add engram -- "$(command -v engram)" mcp --bank default
```

Tools: `retain`, `recall`, `reflect`, `list_memories`, `delete_memory`.

### Use it from code

```python
from engram_client import Engram
mem = Engram("http://127.0.0.1:8888")
mem.retain("demo", content="Sam is vegetarian.", user_id="sam")
print(mem.recall("demo", "What does Sam eat?").results[0].memory.text)
print(mem.reflect("demo", "Plan a team lunch for Sam").answer)

# drop-in for mem0
from engram_client.mem0 import Memory
m = Memory()  # talks to the mem0-compatible routes
m.add([{"role": "user", "content": "I love hiking"}], user_id="sam")
m.search("hobbies", user_id="sam")
```

TypeScript: `clients/typescript` (`@engram/client`); Rust: `crates/engram-client`. The full REST contract
is in [docs/API.md](docs/API.md); a live OpenAPI document is served at `/openapi.json`.

## How it works

**Retain:** redact secrets (memory defense) → chunk → LLM extracts self-contained facts (a date
lookup table helps small models resolve "last Monday" / "by March") → embed → resolve entities (exact,
alias, name containment, embedding similarity) → dedup (append mode) or LLM reconcile → store with
temporal, semantic and causal links.

**Recall:** the query is embedded once and four strategies run concurrently: vector similarity, BM25,
graph spreading activation from the entities named in the query, and a time-range strategy when the
query contains a time expression. Their rankings are merged with reciprocal rank fusion, then reranked
by a cross-encoder, de-duplicated and cut to `top_k` and a token budget.

**Reflect:** an agentic loop where the LLM sees retrieved memories (plus relevant mental models),
first names what part of the question they do not cover yet, and then either searches for that or
answers with citations. Memories carry both the event date and the date they were said, so "what is
true now" follows the latest statement. It is shaped by the bank's background and
disposition, and may form opinions with a confidence score that are saved as memories.

**Background worker:** consolidates new facts into observations, one source at a time in
chronological order, so newer information updates older beliefs. An observation that grows past a
couple of sentences is split into one observation per topic. It also refreshes stale mental
models.

## Evaluation

`engram-eval` replays four synthetic multi-month conversations (78 sessions in all) and asks 79
questions in seven categories, scored by an LLM judge (qwen3:30b). The qwen3:30b rows are from run11
(2026-12-11); the qwen3:8b rows are from run8 (2026-12-09, before reflect follow-ups). All use local
`bge-small-en-v1.5` embeddings and the eval harness's `jina-reranker-v1-turbo-en` reranker:

| LLM (Ollama) | Answer mode | Consolidation | Overall | Single | Multi-hop | Temporal | Updates | Prefs | Assistant | Abstain |
|---|---|---|---|---|---|---|---|---|---|---|
| qwen3:30b | reflect | no | **100%** | 100 | 100 | 100 | 100 | 100 | 100 | 100 |
| qwen3:30b | reflect | yes | 97% | 100 | 100 | 100 | 94 | 100 | 100 | 88 |
| qwen3:30b | recall + 1 LLM call | yes | 91% | 90 | 78 | 93 | 100 | 86 | 92 | 88 |
| qwen3:30b | recall + 1 LLM call | no | 90% | 90 | 78 | 93 | 89 | 100 | 92 | 88 |
| qwen3:8b | reflect | no | 84% | 90 | 78 | 87 | 78 | 100 | 83 | 75 |
| qwen3:8b | recall + 1 LLM call | no | 76% | 80 | 67 | 80 | 72 | 100 | 67 | 75 |

Single runs; expect a few points of run-to-run variation (one question is about 1.3%).

**Recommendation:** qwen3:30b (MoE, ~18 GB VRAM) with `reflect`. qwen3:8b works but misses more
details. Retain takes about 3 s per session, recall under 0.1 s with the turbo reranker (0.2–0.5 s
with the default `bge-reranker-base`), and a reflect answer about 7 s on average.

**Public benchmark:** `python eval/benchmarks/locomo.py` downloads [LoCoMo](https://github.com/snap-research/locomo)
(CC BY-NC 4.0, not redistributed here) and converts a seeded subset (by default 2 conversations,
40 questions each, categories 1–4) for `engram-eval --data eval/benchmarks/locomo`. Run11 on that
subset (80 questions, qwen3:30b, same judge):

| Answer mode | Consolidation | Overall | Single | Multi-hop | Temporal | Open-domain (3 q) |
|---|---|---|---|---|---|---|
| reflect | no | **76%** | 78 | 69 | 78 | 67 |
| reflect | yes | 75% | 76 | 77 | 78 | 33 |
| recall + 1 LLM call | no | 62% | 63 | 54 | 74 | 0 |
| recall + 1 LLM call | yes | 60% | 56 | 62 | 70 | 33 |

These are not comparable to published LoCoMo leaderboards, which use the full set and other judges.

Reranker sweep (retrieval only; 71 answerable questions; hit@3 = evidence in the top 3 results):

| Reranker | Weight | hit@3 | hit@10 | MRR | Recall p50 |
|---|---|---|---|---|---|
| none | – | 54 | 64 | 0.617 | 5 ms |
| jina-reranker-v1-turbo-en | 0.8 (old default) | 53 | 63 | 0.670 | 120 ms |
| **bge-reranker-base** | **0.3 (default)** | **61** | 64 | **0.757** | ~160–390 ms |
| bge-reranker-v2-m3 | 0.5 | 61 | 64 | 0.771 | ~1050 ms |

Run it yourself: `cargo build --release -p engram-eval`, then `bash eval/run_all.sh` (the reports are written to `eval/results/`).

## Workspace layout

| Crate | Purpose |
|---|---|
| `engram-types` | Domain model, API types, config, `Store`/`Llm`/`Embedder`/`Reranker` traits, test doubles |
| `engram-text` | Redaction patterns, time-expression parsing, robust LLM-JSON extraction, chunking |
| `engram-store` | Storage: SQLite (FTS5 BM25, exact vector search) and PostgreSQL (pgvector, `tsvector`); entity graph, history |
| `engram-providers` | OpenAI-compatible (25+ presets), Anthropic, Ollama native, local ONNX embedder + reranker, Cohere/Jina/Voyage/TEI |
| `engram-core` | The engine: retain, recall, reflect, consolidation, mental models |
| `engram-server` | axum REST + mem0 routes + MCP (rmcp) + embedded web UI |
| `engram-client` / `engram-cli` | Rust HTTP client; the `engram` binary |
| `engram-eval` | Memory-quality benchmark on synthetic multi-session conversations |
| `clients/python`, `clients/typescript` | SDKs |

## Development

```sh
cargo test --workspace                       # unit + integration tests, fully offline (mock LLM, hash embedder)
ENGRAM_LIVE_TESTS=1 cargo test -p engram-providers -- --nocapture   # live tests against Ollama + local models
# the store suite against PostgreSQL (any throwaway database with pgvector):
docker run -d --rm -p 5433:5432 -e POSTGRES_PASSWORD=engram pgvector/pgvector:pg17
ENGRAM_TEST_POSTGRES_URL='postgres://postgres:engram@localhost:5433/postgres?sslmode=disable' \
  cargo test -p engram-store --test postgres
(cd clients/python && python3 -m venv .venv && .venv/bin/pip install -e '.[dev]' && .venv/bin/pytest)
(cd clients/typescript && npm ci && npm test)
```

Working on the web UI (`crates/engram-server/ui`): start the server with `ENGRAM_UI_DIR` pointing at that folder
and it serves the files from disk, so edits show up on reload without a rebuild (release builds embed them):

```sh
ENGRAM_UI_DIR=crates/engram-server/ui cargo run -p engram-cli -- serve
```

## License

MIT
