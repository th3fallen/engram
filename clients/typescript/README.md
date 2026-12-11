# @engram/client (TypeScript / JavaScript)

Client for [engram](../../docs/API.md), a self-hosted agent-memory server (mem0 + Hindsight
re-implementation). ESM, `fetch`-based, zero runtime dependencies; works in Node >= 18, Deno, Bun
and browsers. Ships `.d.ts` types that mirror the server's JSON (snake_case fields, as on the wire).

```bash
npm install ./clients/typescript      # or: npm install @engram/client
```

## Quick start

```ts
import { Engram } from "@engram/client";

const engram = new Engram({ baseUrl: "http://127.0.0.1:8888", apiKey: process.env.ENGRAM_API_KEY });

await engram.retain("default", "Alice joined Acme as CTO last Monday. She prefers Rust.", {
  context: "onboarding call",
  user_id: "u1",
  tags: ["onboarding"],
});

const { results } = await engram.recall("default", "What does Alice like?", { top_k: 5, filter: { user_id: "u1" } });
for (const hit of results) console.log(hit.score.toFixed(2), hit.memory.text);

const { answer } = await engram.reflect("default", "Should we invite Alice to the Rust guild?");
```

Options: `baseUrl` (default `http://127.0.0.1:8888`), `apiKey` (sent as `Authorization: Bearer`),
`timeoutMs` (default 120000, `0` = none), `fetch` (custom implementation), `headers`.

### Methods

| Area | Methods |
|---|---|
| Service | `health()`, `config()` |
| Banks | `listBanks()`, `createBank({ id, ... })`, `getBank(bank)`, `updateBank(bank, patch)`, `upsertBank(bank, body)`, `deleteBank(bank)` |
| Memory ops | `retain(bank, text \| RetainRequest, opts?)`, `retainBatch(bank, items)`, `recall(bank, query, opts?)`, `reflect(bank, query, opts?)` |
| Memories | `listMemories(bank, { kind, user_id, tag, q, limit, offset })`, `getMemory`, `updateMemory`, `deleteMemory`, `deleteMemories(bank, { ...filters } \| { all: true })`, `memoryHistory` |
| Entities | `listEntities(bank, { q, limit, offset })`, `getEntity`, `entityGraph(bank, { limit })` |
| Documents | `listDocuments`, `getDocument`, `deleteDocument` |
| Mental models | `listMentalModels`, `createMentalModel(bank, { name, question, auto_refresh, filter })`, `getMentalModel`, `refreshMentalModel`, `deleteMentalModel` |
| Maintenance | `consolidate(bank)`, `runBackground()` |
| Escape hatch | `request(method, path, { query, body })` |

`Date` objects are accepted wherever a timestamp is expected and sent as RFC 3339 UTC.

### Errors

Non-2xx responses reject with `EngramError` (`status`, `code`, `message`, `body`) or a subclass:
`InvalidRequestError` (400), `AuthError` (401), `NotFoundError` (404), `ConflictError` (409),
`BlockedError` (422, memory defense), `UpstreamError` (502 LLM/embedding/rerank), `ServerError` (5xx).
Network failures and timeouts reject with `EngramConnectionError` / `EngramTimeoutError` (status 0).

```ts
import { NotFoundError } from "@engram/client";
try { await engram.getBank("nope"); } catch (e) { if (e instanceof NotFoundError) { /* ... */ } }
```

## mem0 compatibility

```ts
// import MemoryClient from "mem0ai";
import { Mem0Memory as MemoryClient } from "@engram/client";

const m = new MemoryClient({ host: "http://127.0.0.1:8888", bankId: undefined });
await m.add([{ role: "user", content: "I'm vegetarian" }], { user_id: "alice" });   // userId also accepted
await m.search("What can alice eat?", { user_id: "alice", limit: 5 });
await m.getAll({ user_id: "alice" });
await m.update(id, "new text"); await m.delete(id); await m.history(id);
await m.deleteAll({ user_id: "alice" }); await m.reset();
```

## Automatic memory for LLM clients

```ts
import OpenAI from "openai";
import Anthropic from "@anthropic-ai/sdk";
import { Engram, wrapOpenAI, wrapAnthropic } from "@engram/client";

const engram = new Engram();
const openai = wrapOpenAI(new OpenAI(), engram, { bank: "assistant", userId: "alice", topK: 8 });
await openai.chat.completions.create({ model: "gpt-4.1", messages: [{ role: "user", content: "Plan my dinner" }] });

const claude = wrapAnthropic(new Anthropic(), engram, { bank: "assistant", userId: "alice" });
await claude.messages.create({ model: "claude-sonnet-4-5", max_tokens: 512, messages: [{ role: "user", content: "Plan my dinner" }] });
```

Each `create` recalls memories for the last user message, appends them to the system prompt, calls
the real client and retains the exchange. Recall/retain failures go to `onError` (default
`console.warn`) and never break the LLM call. Per-call overrides: add `engram_user_id` /
`engram_bank` to the request body (stripped before the real call). Streaming requests get memories
injected; only the user turn is retained. Everything else on the client is passed through untouched.

## Development

```bash
cd clients/typescript
npm install
npm run build   # tsc -> dist/ (+ .d.ts)
npm test        # node:test against a mocked fetch
```
