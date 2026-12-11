import type { FetchLike } from "../src/index.js";

export interface Call {
  method: string;
  url: URL;
  path: string;
  query: Record<string, string>;
  headers: Record<string, string>;
  body: unknown;
}

export type Responder = (call: Call) => { status?: number; body?: unknown; raw?: string } | Promise<{ status?: number; body?: unknown; raw?: string }>;

export class MockFetch {
  calls: Call[] = [];
  status = 200;
  body: unknown = {};
  responder: Responder | undefined;

  reply(body: unknown, status = 200): this {
    this.body = body;
    this.status = status;
    return this;
  }

  get last(): Call {
    const c = this.calls[this.calls.length - 1];
    if (!c) throw new Error("no calls recorded");
    return c;
  }

  fetch: FetchLike = async (input, init) => {
    const url = new URL(input);
    const headers: Record<string, string> = {};
    for (const [k, v] of Object.entries((init?.headers ?? {}) as Record<string, string>)) headers[k.toLowerCase()] = v;
    const call: Call = {
      method: init?.method ?? "GET",
      url,
      path: url.pathname,
      query: Object.fromEntries(url.searchParams.entries()),
      headers,
      body: typeof init?.body === "string" ? JSON.parse(init.body) : undefined,
    };
    this.calls.push(call);
    const r = this.responder ? await this.responder(call) : { status: this.status, body: this.body };
    const text = r.raw ?? (r.body === undefined ? "" : JSON.stringify(r.body));
    return new Response(text, { status: r.status ?? 200, headers: { "content-type": "application/json" } });
  };
}

export const TS = "2026-12-09T10:00:00Z";
export const MID = "0193a1b2-0000-7000-8000-000000000001";
export const EID = "0193a1b2-0000-7000-8000-0000000000e1";

export const BANK = {
  id: "default",
  name: "default",
  background: "bg",
  disposition: { skepticism: 4, literalism: 3, empathy: 2 },
  metadata: {},
  created_at: TS,
  updated_at: TS,
};

export const MEMORY = {
  id: MID,
  bank_id: "default",
  kind: "world",
  text: "Alice is the CTO of Acme.",
  user_id: "u1",
  occurred_start: "2026-12-07T00:00:00Z",
  mentioned_at: TS,
  proof_count: 1,
  entities: ["Alice", "Acme"],
  tags: [],
  metadata: {},
  consolidated: true,
  created_at: TS,
  updated_at: TS,
};

export const ENTITY = {
  id: EID,
  bank_id: "default",
  name: "Alice",
  entity_type: "person",
  aliases: [],
  mention_count: 3,
  first_seen: TS,
  last_seen: TS,
  metadata: {},
};

export const MENTAL_MODEL = {
  id: MID,
  bank_id: "default",
  name: "food",
  question: "What does the user eat?",
  content: "Vegetarian.",
  source_ids: [MID],
  auto_refresh: true,
  stale: false,
  filter: {},
  created_at: TS,
  updated_at: TS,
};

export const RETAIN_RESPONSE = {
  bank_id: "default",
  memories: [{ id: MID, text: "Alice is CTO", kind: "world", event: "ADD", entities: ["Alice"] }],
  entities: ["Alice"],
  redactions: [],
};

export const RECALL_RESPONSE = {
  results: [{ memory: MEMORY, score: 0.9, sources: [{ strategy: "semantic", rank: 1, score: 0.8 }] }],
  entities: [ENTITY],
  total_tokens: 12,
};
