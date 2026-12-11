import assert from "node:assert/strict";
import { describe, it } from "node:test";

import {
  AuthError,
  BlockedError,
  ConflictError,
  Engram,
  EngramConnectionError,
  EngramError,
  EngramTimeoutError,
  InvalidRequestError,
  NotFoundError,
  ServerError,
  UpstreamError,
} from "../src/index.js";
import { BANK, EID, ENTITY, MEMORY, MENTAL_MODEL, MID, MockFetch, RECALL_RESPONSE, RETAIN_RESPONSE, TS } from "./helpers.js";

function setup(): { mock: MockFetch; engram: Engram } {
  const mock = new MockFetch();
  const engram = new Engram({ baseUrl: "http://engram.test/", apiKey: "sekret", fetch: mock.fetch });
  return { mock, engram };
}

interface Case {
  name: string;
  call: (e: Engram) => Promise<unknown>;
  method: string;
  path: string;
  response: unknown;
  body?: unknown;
  query?: Record<string, string>;
  check: (r: any) => void;
}

const CASES: Case[] = [
  { name: "health", call: (e) => e.health(), method: "GET", path: "/health", response: { status: "ok", version: "0.1.0" },
    check: (r) => assert.equal(r.status, "ok") },
  { name: "config", call: (e) => e.config(), method: "GET", path: "/v1/config", response: { server: {} },
    check: (r) => assert.deepEqual(r, { server: {} }) },
  { name: "listBanks", call: (e) => e.listBanks(), method: "GET", path: "/v1/banks", response: { banks: [BANK] },
    check: (r) => assert.equal(r[0].disposition.skepticism, 4) },
  { name: "createBank", call: (e) => e.createBank({ id: "default", name: "Default", background: undefined }),
    method: "POST", path: "/v1/banks", response: BANK, body: { id: "default", name: "Default" },
    check: (r) => assert.equal(r.id, "default") },
  { name: "getBank", call: (e) => e.getBank("my bank"), method: "GET", path: "/v1/banks/my%20bank",
    response: { bank: BANK, stats: { total_memories: 3 } }, check: (r) => assert.equal(r.stats.total_memories, 3) },
  { name: "upsertBank", call: (e) => e.upsertBank("default", { metadata: { a: 1 } }), method: "PUT",
    path: "/v1/banks/default", response: BANK, body: { metadata: { a: 1 } }, check: (r) => assert.equal(r.name, "default") },
  { name: "updateBank", call: (e) => e.updateBank("default", { background: "x" }), method: "PATCH",
    path: "/v1/banks/default", response: BANK, body: { background: "x" }, check: (r) => assert.equal(r.id, "default") },
  { name: "deleteBank", call: (e) => e.deleteBank("default"), method: "DELETE", path: "/v1/banks/default",
    response: { deleted: true }, check: (r) => assert.equal(r, true) },
  { name: "retain", call: (e) => e.retain("default", "Alice joined Acme.", {
      context: "call", timestamp: new Date(TS), document_id: "d1", user_id: "u1", tags: ["t"], infer: true, redaction: "block" }),
    method: "POST", path: "/v1/banks/default/retain", response: RETAIN_RESPONSE,
    body: { context: "call", timestamp: TS, document_id: "d1", user_id: "u1", tags: ["t"], infer: true, redaction: "block",
            content: "Alice joined Acme." },
    check: (r) => assert.equal(r.memories[0].event, "ADD") },
  { name: "retain(messages)", call: (e) => e.retain("default", { messages: [{ role: "user", content: "hi" }], infer: false, kind: "experience" }),
    method: "POST", path: "/v1/banks/default/retain", response: RETAIN_RESPONSE,
    body: { messages: [{ role: "user", content: "hi" }], infer: false, kind: "experience" },
    check: (r) => assert.equal(r.bank_id, "default") },
  { name: "retainBatch", call: (e) => e.retainBatch("default", [{ content: "a" }, { content: "b", metadata: { x: 1 } }]),
    method: "POST", path: "/v1/banks/default/retain/batch", response: { results: [RETAIN_RESPONSE, RETAIN_RESPONSE] },
    body: { items: [{ content: "a" }, { content: "b", metadata: { x: 1 } }] }, check: (r) => assert.equal(r.length, 2) },
  { name: "recall", call: (e) => e.recall("default", "What did Alice do?", {
      top_k: 10, max_tokens: 2048, kinds: ["world"], filter: { user_id: "u1", time_start: new Date("2026-12-01T00:00:00Z") },
      strategies: ["semantic", "graph"], rerank: true, budget: "high", include_entities: true, trace: false }),
    method: "POST", path: "/v1/banks/default/recall", response: RECALL_RESPONSE,
    body: { top_k: 10, max_tokens: 2048, kinds: ["world"], filter: { user_id: "u1", time_start: "2026-12-01T00:00:00Z" },
            strategies: ["semantic", "graph"], rerank: true, budget: "high", include_entities: true, trace: false,
            query: "What did Alice do?" },
    check: (r) => { assert.equal(r.results[0].memory.id, MID); assert.equal(r.entities[0].name, "Alice"); } },
  { name: "recall(request)", call: (e) => e.recall("default", { query: "q", top_k: 1 }), method: "POST",
    path: "/v1/banks/default/recall", response: { results: [], entities: [], total_tokens: 0 }, body: { query: "q", top_k: 1 },
    check: (r) => assert.deepEqual(r.results, []) },
  { name: "reflect", call: (e) => e.reflect("default", "Invite Alice?", { context: "c", max_iterations: 2, save_opinions: false,
      response_schema: { type: "object" }, budget: "low" }),
    method: "POST", path: "/v1/banks/default/reflect",
    response: { answer: "Yes", sources: [MEMORY], opinions: [], mental_models: [], queries: ["q"] },
    body: { context: "c", max_iterations: 2, save_opinions: false, response_schema: { type: "object" }, budget: "low", query: "Invite Alice?" },
    check: (r) => assert.equal(r.answer, "Yes") },
  { name: "listMemories", call: (e) => e.listMemories("default", { kind: ["world", "opinion"], user_id: "u1", tag: "a", q: "x", limit: 5, offset: 2 }),
    method: "GET", path: "/v1/banks/default/memories", response: { memories: [MEMORY], total: 1 },
    query: { kind: "world,opinion", user_id: "u1", tag: "a", q: "x", limit: "5", offset: "2" },
    check: (r) => assert.equal(r.total, 1) },
  { name: "getMemory", call: (e) => e.getMemory("default", MID), method: "GET", path: `/v1/banks/default/memories/${MID}`,
    response: MEMORY, check: (r) => assert.equal(r.text, MEMORY.text) },
  { name: "updateMemory", call: (e) => e.updateMemory("default", MID, { text: "n", occurred_end: new Date(TS) }), method: "PATCH",
    path: `/v1/banks/default/memories/${MID}`, response: MEMORY, body: { text: "n", occurred_end: TS },
    check: (r) => assert.equal(r.id, MID) },
  { name: "deleteMemory", call: (e) => e.deleteMemory("default", MID), method: "DELETE", path: `/v1/banks/default/memories/${MID}`,
    response: { deleted: true }, check: (r) => assert.equal(r, true) },
  { name: "deleteMemories", call: (e) => e.deleteMemories("default", { user_id: "u1", tag: ["a", "b"] }), method: "DELETE",
    path: "/v1/banks/default/memories", response: { deleted: 3 }, query: { user_id: "u1", tag: "a,b" },
    check: (r) => assert.equal(r, 3) },
  { name: "deleteMemories(all)", call: (e) => e.deleteMemories("default", { all: true }), method: "DELETE",
    path: "/v1/banks/default/memories", response: { deleted: 7 }, query: { all: "true" }, check: (r) => assert.equal(r, 7) },
  { name: "memoryHistory", call: (e) => e.memoryHistory("default", MID), method: "GET", path: `/v1/banks/default/memories/${MID}/history`,
    response: { history: [{ id: MID, bank_id: "default", memory_id: MID, action: "ADD", new_text: "x", created_at: TS }] },
    check: (r) => assert.equal(r[0].action, "ADD") },
  { name: "listEntities", call: (e) => e.listEntities("default", { q: "al", limit: 3 }), method: "GET",
    path: "/v1/banks/default/entities", response: { entities: [ENTITY] }, query: { q: "al", limit: "3" },
    check: (r) => assert.equal(r[0].name, "Alice") },
  { name: "getEntity", call: (e) => e.getEntity("default", EID), method: "GET", path: `/v1/banks/default/entities/${EID}`,
    response: { entity: ENTITY, memories: [MEMORY], related: [{ entity: ENTITY, count: 2 }] },
    check: (r) => assert.equal(r.related[0].count, 2) },
  { name: "entityGraph", call: (e) => e.entityGraph("default", { limit: 100 }), method: "GET", path: "/v1/banks/default/graph",
    response: { nodes: [{ id: EID, label: "Alice", entity_type: "person", count: 1 }], edges: [] }, query: { limit: "100" },
    check: (r) => assert.equal(r.nodes[0].label, "Alice") },
  { name: "listDocuments", call: (e) => e.listDocuments("default", { offset: 4 }), method: "GET",
    path: "/v1/banks/default/documents", response: { documents: [{ id: "d1" }] }, query: { offset: "4" },
    check: (r) => assert.equal(r[0].id, "d1") },
  { name: "getDocument", call: (e) => e.getDocument("default", "a/b"), method: "GET", path: "/v1/banks/default/documents/a%2Fb",
    response: { document: { id: "a/b" }, memories: [] }, check: (r) => assert.equal(r.document.id, "a/b") },
  { name: "deleteDocument", call: (e) => e.deleteDocument("default", "d1"), method: "DELETE", path: "/v1/banks/default/documents/d1",
    response: { deleted: true }, check: (r) => assert.equal(r, true) },
  { name: "listMentalModels", call: (e) => e.listMentalModels("default"), method: "GET", path: "/v1/banks/default/mental-models",
    response: { mental_models: [MENTAL_MODEL] }, check: (r) => assert.equal(r[0].name, "food") },
  { name: "createMentalModel", call: (e) => e.createMentalModel("default", { name: "food", question: "q?", auto_refresh: true, filter: { user_id: "u1" } }),
    method: "POST", path: "/v1/banks/default/mental-models", response: MENTAL_MODEL,
    body: { name: "food", question: "q?", auto_refresh: true, filter: { user_id: "u1" } }, check: (r) => assert.equal(r.content, "Vegetarian.") },
  { name: "getMentalModel", call: (e) => e.getMentalModel("default", MID), method: "GET", path: `/v1/banks/default/mental-models/${MID}`,
    response: MENTAL_MODEL, check: (r) => assert.equal(r.id, MID) },
  { name: "refreshMentalModel", call: (e) => e.refreshMentalModel("default", MID), method: "POST",
    path: `/v1/banks/default/mental-models/${MID}/refresh`, response: MENTAL_MODEL, check: (r) => assert.equal(r.stale, false) },
  { name: "deleteMentalModel", call: (e) => e.deleteMentalModel("default", MID), method: "DELETE",
    path: `/v1/banks/default/mental-models/${MID}`, response: { deleted: true }, check: (r) => assert.equal(r, true) },
  { name: "consolidate", call: (e) => e.consolidate("default"), method: "POST", path: "/v1/banks/default/consolidate",
    response: { bank_id: "default", processed: 4, created: 1, updated: 1, unchanged: 2 }, check: (r) => assert.equal(r.processed, 4) },
  { name: "runBackground", call: (e) => e.runBackground(), method: "POST", path: "/v1/background/run",
    response: { consolidation: [], refreshed_models: [MID] }, check: (r) => assert.deepEqual(r.refreshed_models, [MID]) },
];

describe("Engram endpoints", () => {
  for (const c of CASES) {
    it(c.name, async () => {
      const { mock, engram } = setup();
      mock.reply(c.response);
      const result = await c.call(engram);
      const call = mock.last;
      assert.equal(call.method, c.method);
      assert.equal(call.url.pathname, c.path);
      assert.equal(call.url.origin, "http://engram.test");
      assert.equal(call.headers["authorization"], "Bearer sekret");
      assert.deepEqual(call.query, c.query ?? {});
      if (c.body === undefined) {
        assert.equal(call.body, undefined);
      } else {
        assert.equal(call.headers["content-type"], "application/json");
        assert.deepEqual(call.body, c.body);
      }
      c.check(result);
    });
  }

  it("covers every public method", () => {
    const methods = Object.getOwnPropertyNames(Engram.prototype).filter((n) => n !== "constructor" && n !== "request");
    const covered = new Set(CASES.map((c) => c.name.replace(/\(.*\)$/, "")));
    assert.deepEqual(methods.filter((m) => !covered.has(m)), []);
  });
});

describe("errors", () => {
  const table: Array<[number, string, new (...a: any[]) => EngramError]> = [
    [400, "invalid_request", InvalidRequestError],
    [401, "unauthorized", AuthError],
    [404, "not_found", NotFoundError],
    [409, "conflict", ConflictError],
    [422, "blocked", BlockedError],
    [502, "llm_error", UpstreamError],
    [502, "embedding_error", UpstreamError],
    [502, "rerank_error", UpstreamError],
    [500, "internal", ServerError],
  ];
  for (const [status, code, cls] of table) {
    it(`${status} ${code}`, async () => {
      const { mock, engram } = setup();
      mock.reply({ error: { code, message: `boom ${code}` } }, status);
      const err = await engram.getBank("x").then(
        () => assert.fail("expected rejection"),
        (e: unknown) => e,
      );
      assert.ok(err instanceof cls, `expected ${cls.name}`);
      assert.ok(err instanceof EngramError);
      assert.equal(err.status, status);
      assert.equal(err.code, code);
      assert.equal(err.message, `boom ${code}`);
      assert.equal(err.name, cls.name);
    });
  }

  it("non-JSON error body falls back to status mapping", async () => {
    const { mock, engram } = setup();
    mock.responder = () => ({ status: 404, raw: "nope" });
    await assert.rejects(engram.health(), (e: unknown) => e instanceof NotFoundError && e.message === "nope" && e.code === "not_found");
    mock.responder = () => ({ status: 503, raw: "" });
    await assert.rejects(engram.health(), (e: unknown) => e instanceof ServerError && e.message === "HTTP 503");
  });

  it("network failure -> EngramConnectionError", async () => {
    const engram = new Engram({ fetch: async () => { throw new TypeError("fetch failed"); } });
    await assert.rejects(engram.health(), (e: unknown) => e instanceof EngramConnectionError && e.status === 0);
  });

  it("timeout -> EngramTimeoutError", async () => {
    const hang = (_url: string, init?: RequestInit) =>
      new Promise<Response>((_res, rej) => init?.signal?.addEventListener("abort", () => rej(new Error("aborted"))));
    const engram = new Engram({ fetch: hang, timeoutMs: 20 });
    await assert.rejects(engram.health(), (e: unknown) => e instanceof EngramTimeoutError);
  });

  it("local validation does not hit the network", async () => {
    const { mock, engram } = setup();
    await assert.rejects(engram.retain("b", {}), TypeError);
    await assert.rejects(engram.deleteMemories("b", {}), TypeError);
    assert.equal(mock.calls.length, 0);
  });
});

describe("options", () => {
  it("defaults to localhost and no auth header", async () => {
    const mock = new MockFetch().reply({ status: "ok", version: "x" });
    await new Engram({ fetch: mock.fetch }).health();
    assert.equal(mock.last.url.href, "http://127.0.0.1:8888/health");
    assert.equal(mock.last.headers["authorization"], undefined);
  });

  it("sends custom headers", async () => {
    const mock = new MockFetch().reply({});
    await new Engram({ fetch: mock.fetch, headers: { "X-Trace": "1" } }).config();
    assert.equal(mock.last.headers["x-trace"], "1");
  });

  it("request() escape hatch", async () => {
    const mock = new MockFetch().reply({ openapi: "3.1.0" });
    const doc = await new Engram({ fetch: mock.fetch }).request<{ openapi: string }>("GET", "/openapi.json");
    assert.equal(doc.openapi, "3.1.0");
  });
});
