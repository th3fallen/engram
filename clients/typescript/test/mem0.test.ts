import assert from "node:assert/strict";
import { describe, it } from "node:test";

import { Engram, Mem0Memory, MemoryClient, NotFoundError } from "../src/index.js";
import { MockFetch } from "./helpers.js";

function setup(bankId?: string): { mock: MockFetch; m: Mem0Memory } {
  const mock = new MockFetch();
  const m = new Mem0Memory({ host: "http://engram.test", apiKey: "k", fetch: mock.fetch, ...(bankId ? { bankId } : {}) });
  return { mock, m };
}

describe("Mem0Memory", () => {
  it("is aliased as MemoryClient", () => {
    assert.equal(MemoryClient, Mem0Memory);
  });

  it("add (messages + snake_case options)", async () => {
    const { mock, m } = setup();
    mock.reply({ results: [{ id: "m1", memory: "Likes Rust", event: "ADD" }] });
    const out = await m.add([{ role: "user", content: "I like Rust" }], { user_id: "alice", metadata: { s: 1 } });
    assert.equal(out.results[0]?.event, "ADD");
    assert.equal(mock.last.method, "POST");
    assert.equal(mock.last.path, "/memories");
    assert.equal(mock.last.headers["authorization"], "Bearer k");
    assert.deepEqual(mock.last.body, {
      user_id: "alice",
      metadata: { s: 1 },
      messages: [{ role: "user", content: "I like Rust" }],
      infer: true,
    });
  });

  it("add (string + camelCase options)", async () => {
    const { mock, m } = setup();
    mock.reply({ results: [] });
    await m.add("hello", { userId: "u", agentId: "a", runId: "r", infer: false });
    assert.deepEqual(mock.last.body, {
      user_id: "u",
      agent_id: "a",
      run_id: "r",
      infer: false,
      messages: [{ role: "user", content: "hello" }],
    });
  });

  it("search", async () => {
    const { mock, m } = setup();
    mock.reply({ results: [{ id: "m1", memory: "x", score: 0.7 }] });
    const out = await m.search("what?", { user_id: "alice", limit: 3, filters: { a: 1 } });
    assert.equal(out.results[0]?.score, 0.7);
    assert.equal(mock.last.path, "/search");
    assert.deepEqual(mock.last.body, { user_id: "alice", limit: 3, filters: { a: 1 }, query: "what?" });
    await m.search("q", { topK: 2 });
    assert.deepEqual(mock.last.body, { limit: 2, query: "q" });
  });

  it("get / getAll / update / delete / deleteAll / history / reset", async () => {
    const { mock, m } = setup();
    mock.reply({ id: "m1", memory: "x" });
    assert.equal((await m.get("m1")).memory, "x");
    assert.equal(mock.last.method, "GET");
    assert.equal(mock.last.path, "/memories/m1");

    mock.reply({ results: [] });
    await m.getAll({ userId: "alice", limit: 10 });
    assert.equal(mock.last.path, "/memories");
    assert.deepEqual(mock.last.query, { user_id: "alice", limit: "10" });

    mock.reply({ message: "Memory updated successfully!" });
    await m.update("m1", "new text");
    assert.equal(mock.last.method, "PUT");
    assert.deepEqual(mock.last.body, { text: "new text" });
    await m.update("m1", { text: "other" });
    assert.deepEqual(mock.last.body, { text: "other" });

    await m.delete("m1");
    assert.equal(mock.last.method, "DELETE");
    assert.equal(mock.last.path, "/memories/m1");

    await m.deleteAll({ user_id: "alice" });
    assert.equal(mock.last.method, "DELETE");
    assert.equal(mock.last.path, "/memories");
    assert.deepEqual(mock.last.query, { user_id: "alice" });

    mock.reply([{ id: "h", memory_id: "m1", old_memory: null, new_memory: "x", event: "ADD", created_at: "t" }]);
    const hist = await m.history("m1");
    assert.equal(hist[0]?.event, "ADD");
    assert.equal(mock.last.path, "/memories/m1/history");

    mock.reply({ message: "All memories reset" });
    await m.reset();
    assert.equal(mock.last.method, "POST");
    assert.equal(mock.last.path, "/reset");
  });

  it("deleteAll requires a scope", async () => {
    const { mock, m } = setup();
    await assert.rejects(m.deleteAll({}), TypeError);
    assert.equal(mock.calls.length, 0);
  });

  it("routes to bankId", async () => {
    const { mock, m } = setup("team");
    mock.reply({ results: [] });
    await m.add("x", { user_id: "u" });
    assert.equal(mock.last.query.bank_id, "team");
    assert.equal((mock.last.body as { bank_id: string }).bank_id, "team");
    await m.getAll({ user_id: "u" });
    assert.deepEqual(mock.last.query, { bank_id: "team", user_id: "u" });
  });

  it("reuses an Engram client and propagates errors", async () => {
    const mock = new MockFetch().reply({ error: { code: "not_found", message: "gone" } }, 404);
    const m = new Mem0Memory({ client: new Engram({ baseUrl: "http://x", fetch: mock.fetch }) });
    await assert.rejects(m.get("nope"), NotFoundError);
  });
});
