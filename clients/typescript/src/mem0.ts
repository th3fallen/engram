/**
 * mem0-compatible facade over engram's `/memories`, `/search` and `/reset` routes.
 * Accepts both mem0 platform-style (`user_id`) and OSS-style (`userId`) option names.
 */

import { DEFAULT_BASE_URL, Engram, type FetchLike } from "./client.js";
import type {
  Mem0AddResult,
  Mem0HistoryEntry,
  Mem0MemoryItem,
  Mem0Message,
  Mem0SearchResult,
  Metadata,
} from "./types.js";

export interface Mem0Options {
  /** engram server URL (mem0 calls this `host`). */
  host?: string;
  baseUrl?: string;
  apiKey?: string;
  /** Target bank (default: the server's default bank). */
  bankId?: string;
  timeoutMs?: number;
  fetch?: FetchLike;
  /** Reuse an existing client instead of creating one. */
  client?: Engram;
}

export interface Mem0Scope {
  user_id?: string;
  agent_id?: string;
  run_id?: string;
  userId?: string;
  agentId?: string;
  runId?: string;
}

export interface Mem0AddOptions extends Mem0Scope {
  metadata?: Metadata;
  infer?: boolean;
  [extra: string]: unknown;
}

export interface Mem0SearchOptions extends Mem0Scope {
  limit?: number;
  top_k?: number;
  topK?: number;
  filters?: Record<string, unknown>;
  [extra: string]: unknown;
}

export interface Mem0GetAllOptions extends Mem0Scope {
  limit?: number;
}

export type Mem0Messages = string | { role: string; content: string } | Array<{ role: string; content: string }>;

const CAMEL: Record<string, string> = { userId: "user_id", agentId: "agent_id", runId: "run_id", topK: "top_k" };

function snake(opts: Record<string, unknown> | undefined): Record<string, unknown> {
  const out: Record<string, unknown> = {};
  for (const [k, v] of Object.entries(opts ?? {})) {
    if (v === undefined) continue;
    const key = CAMEL[k] ?? k;
    if (out[key] === undefined) out[key] = v;
  }
  return out;
}

function pickScope(o: Record<string, unknown>): Record<string, string | undefined> {
  return {
    user_id: o.user_id as string | undefined,
    agent_id: o.agent_id as string | undefined,
    run_id: o.run_id as string | undefined,
  };
}

/** Drop-in replacement for mem0's `MemoryClient` / `Memory`, backed by an engram server. */
export class Mem0Memory {
  readonly client: Engram;
  readonly bankId: string | undefined;

  constructor(options: Mem0Options = {}) {
    this.bankId = options.bankId;
    this.client =
      options.client ??
      new Engram({
        baseUrl: options.baseUrl ?? options.host ?? DEFAULT_BASE_URL,
        ...(options.apiKey !== undefined ? { apiKey: options.apiKey } : {}),
        ...(options.timeoutMs !== undefined ? { timeoutMs: options.timeoutMs } : {}),
        ...(options.fetch !== undefined ? { fetch: options.fetch } : {}),
      });
  }

  private q(extra: Record<string, string | number | undefined> = {}): Record<string, string | number | undefined> {
    return { bank_id: this.bankId, ...extra };
  }

  /** Extract and store memories from `messages`. */
  add(messages: Mem0Messages, options: Mem0AddOptions = {}): Promise<Mem0AddResult> {
    const msgs = typeof messages === "string" ? [{ role: "user", content: messages }] : Array.isArray(messages) ? messages : [messages];
    const o = snake(options);
    const body: Record<string, unknown> = { ...o, messages: msgs, infer: o.infer ?? true };
    if (this.bankId !== undefined) body.bank_id = this.bankId;
    return this.client.request("POST", "/memories", { query: this.q(), body });
  }

  /** Semantic search -> `{ results: [Mem0Memory & { score }] }`. */
  search(query: string, options: Mem0SearchOptions = {}): Promise<Mem0SearchResult> {
    const o = snake(options);
    if (o.limit === undefined && o.top_k !== undefined) o.limit = o.top_k;
    delete o.top_k;
    const body: Record<string, unknown> = { ...o, query };
    if (this.bankId !== undefined) body.bank_id = this.bankId;
    return this.client.request("POST", "/search", { query: this.q(), body });
  }

  get(memoryId: string): Promise<Mem0MemoryItem> {
    return this.client.request("GET", `/memories/${encodeURIComponent(memoryId)}`, { query: this.q() });
  }

  getAll(options: Mem0GetAllOptions = {}): Promise<Mem0SearchResult> {
    const o = snake(options as Record<string, unknown>);
    return this.client.request("GET", "/memories", {
      query: this.q({ ...pickScope(o), limit: o.limit as number | undefined }),
    });
  }

  /** Update a memory's text. Accepts a string or `{ text }` / `{ data }` / `{ memory }`. */
  update(memoryId: string, data: string | { text?: string; data?: string; memory?: string }): Promise<Mem0Message> {
    const text = typeof data === "string" ? data : (data.text ?? data.data ?? data.memory);
    return this.client.request("PUT", `/memories/${encodeURIComponent(memoryId)}`, {
      query: this.q(),
      body: { text },
    });
  }

  delete(memoryId: string): Promise<Mem0Message> {
    return this.client.request("DELETE", `/memories/${encodeURIComponent(memoryId)}`, { query: this.q() });
  }

  /** Delete all memories of a user / agent / run (one scope is required). */
  async deleteAll(options: Mem0Scope): Promise<Mem0Message> {
    const scope = pickScope(snake(options as Record<string, unknown>));
    if (!scope.user_id && !scope.agent_id && !scope.run_id) {
      throw new TypeError("deleteAll requires user_id, agent_id or run_id");
    }
    return this.client.request("DELETE", "/memories", { query: this.q(scope) });
  }

  history(memoryId: string): Promise<Mem0HistoryEntry[]> {
    return this.client.request("GET", `/memories/${encodeURIComponent(memoryId)}/history`, { query: this.q() });
  }

  /** Delete every memory in the bank. */
  reset(): Promise<Mem0Message> {
    return this.client.request("POST", "/reset", { query: this.q() });
  }
}

/** Alias matching mem0's platform client name. */
export { Mem0Memory as MemoryClient };
