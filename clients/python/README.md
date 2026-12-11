# engram-client (Python)

Python client for [engram](../../docs/API.md), a self-hosted agent-memory server (mem0 + Hindsight
re-implementation). Sync and async clients, typed results, a mem0-compatible facade and auto-memory
wrappers for OpenAI / Anthropic SDK clients. Only runtime dependency: `httpx`.

```bash
pip install ./clients/python        # or: pip install engram-client
```

## Quick start

```python
from engram_client import Engram

client = Engram("http://127.0.0.1:8888", api_key=None)   # api_key falls back to $ENGRAM_API_KEY

client.retain("default", "Alice joined Acme as CTO last Monday. She prefers Rust.",
              context="onboarding call", user_id="u1", tags=["onboarding"])

res = client.recall("default", "What does Alice like?", top_k=5, filter={"user_id": "u1"})
for hit in res.results:
    print(f"{hit.score:.2f}  {hit.memory.text}")

answer = client.reflect("default", "Should we invite Alice to the Rust guild?")
print(answer.answer)
```

Async: same methods, awaited.

```python
from engram_client import AsyncEngram

async with AsyncEngram() as client:
    res = await client.recall("default", "Alice")
```

### Methods

| Area | Methods |
|---|---|
| Service | `health()`, `config()` |
| Banks | `list_banks()`, `create_bank(id, ...)`, `get_bank(bank)`, `update_bank(bank, ...)`, `upsert_bank(bank, ...)`, `delete_bank(bank)` |
| Memory ops | `retain(bank, content=None, messages=..., ...)`, `retain_batch(bank, items)`, `recall(bank, query, ...)`, `reflect(bank, query, ...)` |
| Memories | `list_memories(bank, kind=, user_id=, tag=, q=, limit=, offset=)`, `get_memory`, `update_memory`, `delete_memory`, `delete_memories(bank, ..., all=False)` (alias `delete_many`), `memory_history` |
| Entities | `list_entities(bank, q=, limit=, offset=)`, `get_entity`, `entity_graph(bank, limit=)` |
| Documents | `list_documents`, `get_document`, `delete_document` |
| Mental models | `list_mental_models`, `create_mental_model(bank, name, question, auto_refresh=, filter=)`, `get_mental_model`, `refresh_mental_model`, `delete_mental_model` |
| Maintenance | `consolidate(bank)`, `run_background()` |

Keyword arguments mirror the JSON request fields (`None` = omitted). Results are dataclasses
(`Bank`, `Memory`, `RecallResponse`, `ReflectResponse`, `RetainResponse`, `Entity`, `MentalModel`, ...)
built leniently: unknown fields are ignored and the original JSON is kept in `.raw`. Timestamps are
RFC 3339 strings; `datetime` arguments are converted to UTC automatically.

### Errors

Non-2xx responses raise `EngramError(status, code, message)` subclasses: `InvalidRequestError` (400),
`AuthError` (401), `NotFoundError` (404), `ConflictError` (409), `BlockedError` (422, memory defense),
`UpstreamError` (502 LLM/embedding/rerank), `ServerError` (5xx). Network failures raise
`EngramConnectionError` / `EngramTimeoutError` (status 0).

## mem0 compatibility

Change the import, keep the code:

```python
# from mem0 import MemoryClient
from engram_client.mem0 import MemoryClient   # also: Memory, AsyncMemory, AsyncMemoryClient

m = MemoryClient(host="http://127.0.0.1:8888", bank_id=None)   # bank_id=None -> server's default bank
m.add([{"role": "user", "content": "I'm vegetarian and allergic to nuts"}], user_id="alice")
m.search("What can alice eat?", user_id="alice", limit=5)
m.get_all(user_id="alice"); m.history(memory_id); m.update(memory_id, "...")
m.delete(memory_id); m.delete_all(user_id="alice"); m.reset()
```

## Automatic memory for LLM clients

```python
from openai import OpenAI
from anthropic import Anthropic
from engram_client import Engram
from engram_client.integrations import wrap_openai, wrap_anthropic

engram = Engram()
openai = wrap_openai(OpenAI(), engram, bank="assistant", user_id="alice", top_k=8)
openai.chat.completions.create(model="gpt-4.1", messages=[{"role": "user", "content": "Plan my dinner"}])

claude = wrap_anthropic(Anthropic(), engram, bank="assistant", user_id="alice")
claude.messages.create(model="claude-sonnet-4-5", max_tokens=512,
                       messages=[{"role": "user", "content": "Plan my dinner"}])
```

Each call recalls memories for the last user message, appends them to the system prompt, calls the
real client and then retains the exchange. Memory failures are logged (`engram_client.integrations`
logger) and never break the LLM call. Async clients (`AsyncOpenAI`, `AsyncAnthropic`) work with either
`AsyncEngram` or `Engram`. Per call you can pass `engram_user_id=` / `engram_bank=`; streaming calls
get memories injected but only the user turn is retained.

## Development

```bash
cd clients/python
python -m venv .venv && .venv/Scripts/pip install -e . pytest pytest-asyncio   # bin/ on Unix
.venv/Scripts/python -m pytest
```
