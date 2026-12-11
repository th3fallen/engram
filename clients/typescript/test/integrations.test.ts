import assert from "node:assert/strict";
import { describe, it } from "node:test";

import { Engram, wrapAnthropic, wrapOpenAI } from "../src/index.js";
import { MEMORY, MockFetch, RECALL_RESPONSE, RETAIN_RESPONSE } from "./helpers.js";

interface FakeServerOpts {
  failRecall?: boolean;
  failRetain?: boolean;
}

function fakeServer(opts: FakeServerOpts = {}) {
  const mock = new MockFetch();
  const recalls: any[] = [];
  const retains: any[] = [];
  mock.responder = (call) => {
    if (call.path.endsWith("/recall")) {
      recalls.push({ path: call.path, ...(call.body as object) });
      return opts.failRecall ? { status: 500, body: { error: { code: "internal", message: "db" } } } : { body: RECALL_RESPONSE };
    }
    if (call.path.endsWith("/retain")) {
      retains.push({ path: call.path, ...(call.body as object) });
      return opts.failRetain ? { status: 502, body: { error: { code: "llm_error", message: "llm" } } } : { body: RETAIN_RESPONSE };
    }
    return { status: 404, body: { error: { code: "not_found", message: "?" } } };
  };
  const engram = new Engram({ baseUrl: "http://e.test", fetch: mock.fetch });
  return { engram, recalls, retains };
}

class FakeCompletions {
  calls: any[] = [];
  #secret = "private-field"; // ensures methods are invoked with the real `this`
  async create(body: any, options?: unknown) {
    this.calls.push({ body, options, secret: this.#secret });
    return { choices: [{ message: { role: "assistant", content: "Hi Alice!" } }] };
  }
  async parse() {
    return this.#secret;
  }
}

class FakeOpenAI {
  apiKey = "sk-test";
  chat = { completions: new FakeCompletions() };
  models = { list: async () => ["gpt-x"] };
}

class FakeMessages {
  calls: any[] = [];
  async create(body: any) {
    this.calls.push(body);
    return { role: "assistant", content: [{ type: "text", text: "Hello from Claude" }] };
  }
}

class FakeAnthropic {
  messages = new FakeMessages();
}

const quiet = { onError: () => {} };

describe("wrapOpenAI", () => {
  it("recalls, injects into system prompt, calls through, retains", async () => {
    const { engram, recalls, retains } = fakeServer();
    const raw = new FakeOpenAI();
    const openai = wrapOpenAI(raw, engram, { bank: "bank1", userId: "u1", topK: 5 });
    const original = [
      { role: "system", content: "You are helpful." },
      { role: "user", content: "Who runs Acme?" },
    ];
    const res = await openai.chat.completions.create({ model: "gpt-x", messages: original }, { timeout: 5 });
    assert.equal(res.choices[0]?.message.content, "Hi Alice!");

    assert.deepEqual(recalls, [{ path: "/v1/banks/bank1/recall", query: "Who runs Acme?", top_k: 5, filter: { user_id: "u1" } }]);
    const sent = raw.chat.completions.calls[0];
    assert.equal(sent.secret, "private-field");
    assert.deepEqual(sent.options, { timeout: 5 });
    assert.match(sent.body.messages[0].content, /^You are helpful\.\n\n/);
    assert.ok(sent.body.messages[0].content.includes(`${MEMORY.text} (2026-12-07)`));
    assert.equal(original[0]?.content, "You are helpful.", "caller's messages are not mutated");

    assert.deepEqual(retains, [{
      path: "/v1/banks/bank1/retain",
      messages: [{ role: "user", content: "Who runs Acme?" }, { role: "assistant", content: "Hi Alice!" }],
      context: "chat conversation",
      user_id: "u1",
    }]);

    // passthrough
    assert.equal(openai.apiKey, "sk-test");
    assert.deepEqual(await openai.models.list(), ["gpt-x"]);
    assert.equal(await openai.chat.completions.parse(), "private-field");
  });

  it("inserts a system message when none exists; handles content parts", async () => {
    const { engram, recalls } = fakeServer();
    const raw = new FakeOpenAI();
    await wrapOpenAI(raw, engram, { bank: "b" }).chat.completions.create({
      model: "m",
      messages: [{ role: "user", content: [{ type: "text", text: "part one" }, { type: "image_url" }] }],
    });
    const msgs = raw.chat.completions.calls[0].body.messages;
    assert.equal(msgs[0].role, "system");
    assert.ok(msgs[0].content.includes(MEMORY.text));
    assert.equal(recalls[0].query, "part one");
    assert.equal(recalls[0].filter, undefined);
  });

  it("memory failures never break the call", async () => {
    const { engram, retains } = fakeServer({ failRecall: true, failRetain: true });
    const raw = new FakeOpenAI();
    const errors: string[] = [];
    const openai = wrapOpenAI(raw, engram, { bank: "b", onError: (_e, phase) => errors.push(phase) });
    const res = await openai.chat.completions.create({ model: "m", messages: [{ role: "user", content: "hi" }] });
    assert.equal(res.choices[0]?.message.content, "Hi Alice!");
    assert.deepEqual(raw.chat.completions.calls[0].body.messages, [{ role: "user", content: "hi" }]);
    assert.equal(retains.length, 1);
    assert.deepEqual(errors, ["recall", "retain"]);
  });

  it("unreachable engram is tolerated", async () => {
    const engram = new Engram({ fetch: async () => { throw new TypeError("fetch failed"); } });
    const raw = new FakeOpenAI();
    const res = await wrapOpenAI(raw, engram, { bank: "b", ...quiet }).chat.completions.create({
      messages: [{ role: "user", content: "x" }],
    });
    assert.ok(res.choices.length);
  });

  it("per-call overrides, streaming, tags, agentId", async () => {
    const { engram, recalls, retains } = fakeServer();
    const raw = new FakeOpenAI();
    const openai = wrapOpenAI(raw, engram, { bank: "b", userId: "u1", agentId: "bot", tags: ["chat"] });
    await openai.chat.completions.create({
      messages: [{ role: "user", content: "x" }],
      stream: true,
      engram_user_id: "u2",
      engram_bank: "other",
    });
    const body = raw.chat.completions.calls[0].body;
    assert.equal(body.engram_user_id, undefined);
    assert.equal(body.engram_bank, undefined);
    assert.equal(recalls[0].path, "/v1/banks/other/recall");
    assert.deepEqual(recalls[0].filter, { user_id: "u2" });
    assert.deepEqual(retains[0].messages, [{ role: "user", content: "x" }]);
    assert.equal(retains[0].user_id, "u2");
    assert.equal(retains[0].agent_id, "bot");
    assert.deepEqual(retains[0].tags, ["chat"]);
  });

  it("skips memory when there is no user message", async () => {
    const { engram, recalls, retains } = fakeServer();
    await wrapOpenAI(new FakeOpenAI(), engram, { bank: "b" }).chat.completions.create({
      messages: [{ role: "system", content: "s" }],
    });
    assert.equal(recalls.length, 0);
    assert.equal(retains.length, 0);
  });

  it("recall/retain can be disabled", async () => {
    const { engram, recalls, retains } = fakeServer();
    await wrapOpenAI(new FakeOpenAI(), engram, { bank: "b", recall: false, retain: false }).chat.completions.create({
      messages: [{ role: "user", content: "x" }],
    });
    assert.equal(recalls.length + retains.length, 0);
  });
});

describe("wrapAnthropic", () => {
  it("appends memories to the system string and retains the reply", async () => {
    const { engram, recalls, retains } = fakeServer();
    const raw = new FakeAnthropic();
    const claude = wrapAnthropic(raw, engram, { bank: "b", userId: "u1", topK: 3 });
    const res = await claude.messages.create({
      model: "claude",
      max_tokens: 100,
      system: "Be brief.",
      messages: [{ role: "user", content: "Who runs Acme?" }],
    });
    assert.equal(res.content[0]?.text, "Hello from Claude");
    assert.match(raw.messages.calls[0].system, /^Be brief\.\n\n/);
    assert.ok(raw.messages.calls[0].system.includes(MEMORY.text));
    assert.equal(recalls[0].top_k, 3);
    assert.deepEqual(retains[0].messages, [
      { role: "user", content: "Who runs Acme?" },
      { role: "assistant", content: "Hello from Claude" },
    ]);
  });

  it("handles missing and block-array system prompts", async () => {
    const { engram } = fakeServer();
    const raw = new FakeAnthropic();
    const claude = wrapAnthropic(raw, engram, { bank: "b" });
    await claude.messages.create({ messages: [{ role: "user", content: "q" }] });
    assert.ok(raw.messages.calls[0].system.includes(MEMORY.text));
    await claude.messages.create({ system: [{ type: "text", text: "S" }], messages: [{ role: "user", content: "q" }] });
    const blocks = raw.messages.calls[1].system;
    assert.deepEqual(blocks[0], { type: "text", text: "S" });
    assert.ok(blocks[1].text.includes(MEMORY.text));
  });
});
