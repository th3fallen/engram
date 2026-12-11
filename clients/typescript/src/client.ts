import {
  EngramConnectionError,
  EngramError,
  EngramTimeoutError,
  errorFromResponse,
} from "./errors.js";
import type {
  BackgroundReport,
  Bank,
  BankUpsert,
  BankWithStats,
  ChatMessage,
  ConsolidationReport,
  DeleteMemoriesParams,
  Document,
  DocumentDetail,
  Entity,
  EntityDetail,
  EntityGraph,
  HealthResponse,
  HistoryEvent,
  ListMemoriesParams,
  Memory,
  MemoryFilter,
  MemoryList,
  MemoryUpdate,
  MentalModel,
  MentalModelCreate,
  PageParams,
  RecallRequest,
  RecallResponse,
  ReflectRequest,
  ReflectResponse,
  RetainRequest,
  RetainResponse,
  TimestampInput,
} from "./types.js";

export const DEFAULT_BASE_URL = "http://127.0.0.1:8888";
export const VERSION = "0.1.0";

export type FetchLike = (input: string, init?: RequestInit) => Promise<Response>;

export interface EngramOptions {
  /** Server URL. Default `http://127.0.0.1:8888`. */
  baseUrl?: string;
  /** Sent as `Authorization: Bearer <apiKey>`. */
  apiKey?: string;
  /** Per-request timeout in milliseconds. Default 120000. `0` disables it. */
  timeoutMs?: number;
  /** Custom fetch implementation (tests, proxies, older runtimes). Defaults to `globalThis.fetch`. */
  fetch?: FetchLike;
  /** Extra headers sent with every request. */
  headers?: Record<string, string>;
}

type QueryValue = string | number | boolean | undefined | null | readonly string[];

export interface RequestSpec {
  query?: Record<string, QueryValue>;
  body?: unknown;
}

// ---------------------------------------------------------------------------
// helpers
// ---------------------------------------------------------------------------

const seg = (v: string): string => encodeURIComponent(v);

function ts(v: TimestampInput | undefined | null): string | undefined {
  if (v === undefined || v === null) return undefined;
  if (v instanceof Date) return v.toISOString().replace(/\.000Z$/, "Z");
  return v;
}

/** Drop `undefined` values (the server treats absent and null alike). */
function compact<T extends object>(obj: T): T {
  const out: Record<string, unknown> = {};
  for (const [k, v] of Object.entries(obj)) if (v !== undefined) out[k] = v;
  return out as T;
}

function normFilter(f: MemoryFilter | undefined): MemoryFilter | undefined {
  if (!f) return undefined;
  return compact({ ...f, time_start: ts(f.time_start), time_end: ts(f.time_end) });
}

function normMessages(m: ChatMessage[] | undefined): ChatMessage[] | undefined {
  if (!m) return undefined;
  return m.map((x) => (x.timestamp !== undefined ? { ...x, timestamp: ts(x.timestamp) } : x));
}

function normRetain(req: RetainRequest): RetainRequest {
  if (req.content === undefined && !(req.messages && req.messages.length)) {
    throw new TypeError("retain requires `content` and/or `messages`");
  }
  return compact({ ...req, timestamp: ts(req.timestamp), messages: normMessages(req.messages) });
}

function csv(v: string | readonly string[] | undefined): string | undefined {
  if (v === undefined) return undefined;
  return typeof v === "string" ? v : v.join(",");
}

function buildQuery(q: Record<string, QueryValue> | undefined): string {
  if (!q) return "";
  const p = new URLSearchParams();
  for (const [k, v] of Object.entries(q)) {
    if (v === undefined || v === null) continue;
    p.append(k, Array.isArray(v) ? v.join(",") : String(v));
  }
  const s = p.toString();
  return s ? `?${s}` : "";
}

const deleted = (d: unknown): boolean => Boolean((d as { deleted?: unknown } | null)?.deleted);

// ---------------------------------------------------------------------------
// client
// ---------------------------------------------------------------------------

/**
 * engram REST client.
 *
 * ```ts
 * const engram = new Engram({ baseUrl: "http://127.0.0.1:8888" });
 * await engram.retain("default", "Alice joined Acme as CTO.");
 * const { results } = await engram.recall("default", "Who is Acme's CTO?");
 * ```
 */
export class Engram {
  readonly baseUrl: string;
  readonly timeoutMs: number;
  private readonly apiKey: string | undefined;
  private readonly fetchImpl: FetchLike;
  private readonly headers: Record<string, string>;

  constructor(options: EngramOptions = {}) {
    this.baseUrl = (options.baseUrl ?? DEFAULT_BASE_URL).replace(/\/+$/, "");
    this.apiKey = options.apiKey;
    this.timeoutMs = options.timeoutMs ?? 120_000;
    const f = options.fetch ?? (globalThis.fetch as FetchLike | undefined);
    if (!f) throw new TypeError("no fetch implementation available; pass options.fetch");
    // Bind the global fetch so it is not invoked with `this` = Engram (illegal invocation in browsers).
    this.fetchImpl = options.fetch ?? ((input, init) => f.call(globalThis, input, init));
    this.headers = { Accept: "application/json", ...(options.headers ?? {}) };
    if (this.apiKey) this.headers["Authorization"] = `Bearer ${this.apiKey}`;
  }

  /** Low-level request helper (escape hatch for routes not covered by a method). */
  async request<T = unknown>(method: string, path: string, spec: RequestSpec = {}): Promise<T> {
    const url = this.baseUrl + path + buildQuery(spec.query);
    const headers: Record<string, string> = { ...this.headers };
    const init: RequestInit = { method, headers };
    if (spec.body !== undefined) {
      headers["Content-Type"] = "application/json";
      init.body = JSON.stringify(spec.body);
    }
    let timer: ReturnType<typeof setTimeout> | undefined;
    let timedOut = false;
    if (this.timeoutMs > 0 && typeof AbortController !== "undefined") {
      const ctrl = new AbortController();
      init.signal = ctrl.signal;
      timer = setTimeout(() => {
        timedOut = true;
        ctrl.abort();
      }, this.timeoutMs);
    }
    let res: Response;
    let text: string;
    try {
      res = await this.fetchImpl(url, init);
      text = await res.text();
    } catch (err) {
      if (err instanceof EngramError) throw err;
      if (timedOut) throw new EngramTimeoutError(0, "timeout", `request timed out after ${this.timeoutMs} ms`);
      const msg = err instanceof Error ? err.message : String(err);
      throw new EngramConnectionError(0, "connection_error", msg || "network error");
    } finally {
      if (timer !== undefined) clearTimeout(timer);
    }
    let data: unknown = undefined;
    if (text) {
      try {
        data = JSON.parse(text);
      } catch {
        data = undefined;
      }
    }
    if (!res.ok) throw errorFromResponse(res.status, data, text);
    return (data === undefined ? (text || {}) : data) as T;
  }

  // -- service --------------------------------------------------------------

  /** `GET /health` */
  health(): Promise<HealthResponse> {
    return this.request("GET", "/health");
  }

  /** `GET /v1/config` -- effective config, secrets masked. */
  config(): Promise<Record<string, unknown>> {
    return this.request("GET", "/v1/config");
  }

  // -- banks ----------------------------------------------------------------

  async listBanks(): Promise<Bank[]> {
    const d = await this.request<{ banks?: Bank[] }>("GET", "/v1/banks");
    return d.banks ?? [];
  }

  /** `POST /v1/banks` -- 409 if it exists. */
  createBank(bank: BankUpsert & { id: string }): Promise<Bank> {
    return this.request("POST", "/v1/banks", { body: compact(bank) });
  }

  getBank(bank: string): Promise<BankWithStats> {
    return this.request("GET", `/v1/banks/${seg(bank)}`);
  }

  /** `PUT /v1/banks/{bank}` -- create or update. */
  upsertBank(bank: string, body: BankUpsert = {}): Promise<Bank> {
    return this.request("PUT", `/v1/banks/${seg(bank)}`, { body: compact(body) });
  }

  /** `PATCH /v1/banks/{bank}` -- 404 if missing. */
  updateBank(bank: string, body: BankUpsert): Promise<Bank> {
    return this.request("PATCH", `/v1/banks/${seg(bank)}`, { body: compact(body) });
  }

  /** `DELETE /v1/banks/{bank}` -- cascades. */
  async deleteBank(bank: string): Promise<boolean> {
    return deleted(await this.request("DELETE", `/v1/banks/${seg(bank)}`));
  }

  // -- retain / recall / reflect ----------------------------------------------

  /**
   * `POST /v1/banks/{bank}/retain`.
   * `retain(bank, "text", { context })` or `retain(bank, { messages, user_id })`.
   */
  async retain(bank: string, content: string | RetainRequest, options: RetainRequest = {}): Promise<RetainResponse> {
    const req = typeof content === "string" ? { ...options, content } : { ...content, ...options };
    return this.request("POST", `/v1/banks/${seg(bank)}/retain`, { body: normRetain(req) });
  }

  /** `POST /v1/banks/{bank}/retain/batch` */
  async retainBatch(bank: string, items: RetainRequest[]): Promise<RetainResponse[]> {
    const d = await this.request<{ results?: RetainResponse[] }>("POST", `/v1/banks/${seg(bank)}/retain/batch`, {
      body: { items: items.map(normRetain) },
    });
    return d.results ?? [];
  }

  /** `POST /v1/banks/{bank}/recall` */
  recall(bank: string, query: string | RecallRequest, options: Omit<RecallRequest, "query"> = {}): Promise<RecallResponse> {
    const req: RecallRequest = typeof query === "string" ? { ...options, query } : { ...query, ...options };
    const body = compact({ ...req, filter: normFilter(req.filter), reference_time: ts(req.reference_time) });
    return this.request("POST", `/v1/banks/${seg(bank)}/recall`, { body });
  }

  /** `POST /v1/banks/{bank}/reflect` */
  reflect(bank: string, query: string | ReflectRequest, options: Omit<ReflectRequest, "query"> = {}): Promise<ReflectResponse> {
    const req: ReflectRequest = typeof query === "string" ? { ...options, query } : { ...query, ...options };
    const body = compact({ ...req, filter: normFilter(req.filter), reference_time: ts(req.reference_time) });
    return this.request("POST", `/v1/banks/${seg(bank)}/reflect`, { body });
  }

  // -- memories -----------------------------------------------------------------

  /** `GET /v1/banks/{bank}/memories` */
  listMemories(bank: string, params: ListMemoriesParams = {}): Promise<MemoryList> {
    return this.request("GET", `/v1/banks/${seg(bank)}/memories`, {
      query: { ...params, kind: csv(params.kind), tag: csv(params.tag) },
    });
  }

  getMemory(bank: string, id: string): Promise<Memory> {
    return this.request("GET", `/v1/banks/${seg(bank)}/memories/${seg(id)}`);
  }

  /** `PATCH /v1/banks/{bank}/memories/{id}` */
  updateMemory(bank: string, id: string, update: MemoryUpdate): Promise<Memory> {
    const body = compact({ ...update, occurred_start: ts(update.occurred_start), occurred_end: ts(update.occurred_end) });
    return this.request("PATCH", `/v1/banks/${seg(bank)}/memories/${seg(id)}`, { body });
  }

  async deleteMemory(bank: string, id: string): Promise<boolean> {
    return deleted(await this.request("DELETE", `/v1/banks/${seg(bank)}/memories/${seg(id)}`));
  }

  /** `DELETE /v1/banks/{bank}/memories` -- bulk delete; needs ≥1 filter or `all: true`. Returns the count. */
  async deleteMemories(bank: string, params: DeleteMemoriesParams): Promise<number> {
    const { all, ...filters } = params;
    const query = compact({ ...filters, kind: csv(filters.kind), tag: csv(filters.tag) });
    if (Object.keys(query).length === 0 && !all) {
      throw new TypeError("deleteMemories requires at least one filter, or { all: true }");
    }
    const d = await this.request<{ deleted?: number }>("DELETE", `/v1/banks/${seg(bank)}/memories`, {
      query: all ? { ...query, all: "true" } : query,
    });
    return Number(d.deleted ?? 0);
  }

  async memoryHistory(bank: string, id: string): Promise<HistoryEvent[]> {
    const d = await this.request<{ history?: HistoryEvent[] }>(
      "GET",
      `/v1/banks/${seg(bank)}/memories/${seg(id)}/history`,
    );
    return d.history ?? [];
  }

  // -- entities -----------------------------------------------------------------

  async listEntities(bank: string, params: PageParams & { q?: string } = {}): Promise<Entity[]> {
    const d = await this.request<{ entities?: Entity[] }>("GET", `/v1/banks/${seg(bank)}/entities`, {
      query: { ...params },
    });
    return d.entities ?? [];
  }

  getEntity(bank: string, id: string): Promise<EntityDetail> {
    return this.request("GET", `/v1/banks/${seg(bank)}/entities/${seg(id)}`);
  }

  entityGraph(bank: string, params: { limit?: number } = {}): Promise<EntityGraph> {
    return this.request("GET", `/v1/banks/${seg(bank)}/graph`, { query: { ...params } });
  }

  // -- documents ----------------------------------------------------------------

  async listDocuments(bank: string, params: PageParams = {}): Promise<Document[]> {
    const d = await this.request<{ documents?: Document[] }>("GET", `/v1/banks/${seg(bank)}/documents`, {
      query: { ...params },
    });
    return d.documents ?? [];
  }

  getDocument(bank: string, id: string): Promise<DocumentDetail> {
    return this.request("GET", `/v1/banks/${seg(bank)}/documents/${seg(id)}`);
  }

  /** Deletes the document and every memory derived from it. */
  async deleteDocument(bank: string, id: string): Promise<boolean> {
    return deleted(await this.request("DELETE", `/v1/banks/${seg(bank)}/documents/${seg(id)}`));
  }

  // -- mental models --------------------------------------------------------------

  async listMentalModels(bank: string): Promise<MentalModel[]> {
    const d = await this.request<{ mental_models?: MentalModel[] }>("GET", `/v1/banks/${seg(bank)}/mental-models`);
    return d.mental_models ?? [];
  }

  /** `POST /v1/banks/{bank}/mental-models` (content generated synchronously). */
  createMentalModel(bank: string, body: MentalModelCreate): Promise<MentalModel> {
    return this.request("POST", `/v1/banks/${seg(bank)}/mental-models`, {
      body: compact({ ...body, filter: normFilter(body.filter) }),
    });
  }

  getMentalModel(bank: string, id: string): Promise<MentalModel> {
    return this.request("GET", `/v1/banks/${seg(bank)}/mental-models/${seg(id)}`);
  }

  refreshMentalModel(bank: string, id: string): Promise<MentalModel> {
    return this.request("POST", `/v1/banks/${seg(bank)}/mental-models/${seg(id)}/refresh`);
  }

  async deleteMentalModel(bank: string, id: string): Promise<boolean> {
    return deleted(await this.request("DELETE", `/v1/banks/${seg(bank)}/mental-models/${seg(id)}`));
  }

  // -- maintenance ----------------------------------------------------------------

  /** `POST /v1/banks/{bank}/consolidate` */
  consolidate(bank: string): Promise<ConsolidationReport> {
    return this.request("POST", `/v1/banks/${seg(bank)}/consolidate`);
  }

  /** `POST /v1/background/run` -- one background-worker tick over all banks. */
  runBackground(): Promise<BackgroundReport> {
    return this.request("POST", "/v1/background/run");
  }
}
