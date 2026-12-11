/**
 * Automatic memory for LLM SDK clients (duck-typed; no openai/anthropic dependency).
 *
 * Each `chat.completions.create(...)` / `messages.create(...)` call recalls memories for the last
 * user message, injects them into the system prompt, calls the real client, then retains the
 * exchange. Memory failures never break the LLM call.
 */

import type { Engram } from "./client.js";
import type { RecallResponse } from "./types.js";

export interface AutoMemoryOptions {
  /** Bank to recall from / retain into. */
  bank: string;
  /** Scope recall to and tag retained memories with this user. */
  userId?: string;
  agentId?: string;
  /** Memories to inject. Default 8. */
  topK?: number;
  /** Token budget for recalled memories. */
  maxTokens?: number;
  /** Stored as `context` on retained memories. Default `"chat conversation"`. */
  context?: string;
  tags?: string[];
  /** Set false to disable either half. */
  recall?: boolean;
  retain?: boolean;
  /** Text placed above the memory list. */
  header?: string;
  /** Called when recall/retain fails (default: `console.warn`). */
  onError?: (error: unknown, phase: "recall" | "retain") => void;
}

/** Per-call overrides, passed as extra fields on the request body and stripped before the real call. */
export interface AutoMemoryOverrides {
  engram_user_id?: string;
  engram_bank?: string;
}

export const DEFAULT_HEADER =
  "Relevant long-term memories (from engram). Use them if helpful; they may be outdated:";

type AnyRecord = Record<string, unknown>;

function textOf(content: unknown): string {
  if (content == null) return "";
  if (typeof content === "string") return content;
  if (Array.isArray(content)) {
    return content
      .map((p) => {
        if (typeof p === "string") return p;
        if (p && typeof p === "object") {
          const part = p as AnyRecord;
          const t = part.type;
          if (typeof part.text === "string" && (t === undefined || t === "text" || t === "input_text" || t === "output_text")) {
            return part.text;
          }
        }
        return "";
      })
      .filter(Boolean)
      .join("\n");
  }
  return String(content);
}

function lastUserText(messages: unknown): string {
  if (!Array.isArray(messages)) return "";
  for (let i = messages.length - 1; i >= 0; i--) {
    const m = messages[i] as AnyRecord | undefined;
    if (m && m.role === "user") return textOf(m.content).trim();
  }
  return "";
}

export function formatMemories(res: RecallResponse, header = DEFAULT_HEADER): string | undefined {
  const lines = (res.results ?? [])
    .map((h) => {
      const m = h.memory;
      if (!m?.text) return "";
      return m.occurred_start ? `- ${m.text} (${m.occurred_start.slice(0, 10)})` : `- ${m.text}`;
    })
    .filter(Boolean);
  return lines.length ? `${header}\n${lines.join("\n")}` : undefined;
}

class Hook {
  constructor(
    private readonly engram: Engram,
    private readonly o: AutoMemoryOptions,
  ) {}

  private fail(err: unknown, phase: "recall" | "retain"): void {
    try {
      (this.o.onError ?? ((e, p) => console.warn(`[engram] ${p} failed:`, e)))(err, phase);
    } catch {
      /* never throw from the error hook */
    }
  }

  async recall(query: string, ov: AutoMemoryOverrides): Promise<string | undefined> {
    if (this.o.recall === false || !query) return undefined;
    try {
      const userId = ov.engram_user_id ?? this.o.userId;
      const res = await this.engram.recall(ov.engram_bank ?? this.o.bank, query, {
        top_k: this.o.topK ?? 8,
        ...(this.o.maxTokens ? { max_tokens: this.o.maxTokens } : {}),
        ...(userId ? { filter: { user_id: userId } } : {}),
      });
      return formatMemories(res, this.o.header);
    } catch (err) {
      this.fail(err, "recall");
      return undefined;
    }
  }

  async retain(user: string, assistant: string | undefined, ov: AutoMemoryOverrides): Promise<void> {
    if (this.o.retain === false || !user) return;
    try {
      const userId = ov.engram_user_id ?? this.o.userId;
      const messages: Array<{ role: "user" | "assistant"; content: string }> = [{ role: "user", content: user }];
      if (assistant) messages.push({ role: "assistant", content: assistant });
      await this.engram.retain(ov.engram_bank ?? this.o.bank, {
        messages,
        context: this.o.context ?? "chat conversation",
        ...(userId ? { user_id: userId } : {}),
        ...(this.o.agentId ? { agent_id: this.o.agentId } : {}),
        ...(this.o.tags?.length ? { tags: this.o.tags } : {}),
      });
    } catch (err) {
      this.fail(err, "retain");
    }
  }
}

/** Proxy `target`, overriding some properties and binding passthrough methods to the original. */
function overlay<T extends object>(target: T, overrides: Record<string | symbol, unknown>): T {
  return new Proxy(target, {
    get(t, prop) {
      if (Object.prototype.hasOwnProperty.call(overrides, prop)) return overrides[prop];
      const v = Reflect.get(t, prop, t);
      return typeof v === "function" ? (v as (...a: unknown[]) => unknown).bind(t) : v;
    },
  });
}

function splitOverrides(body: AnyRecord): [AnyRecord, AutoMemoryOverrides] {
  const { engram_user_id, engram_bank, ...rest } = body;
  const ov: AutoMemoryOverrides = {};
  if (typeof engram_user_id === "string") ov.engram_user_id = engram_user_id;
  if (typeof engram_bank === "string") ov.engram_bank = engram_bank;
  return [rest, ov];
}

type CreateFn = (body: AnyRecord, ...rest: unknown[]) => unknown;

function makeCreate(
  original: CreateFn,
  hook: Hook,
  inject: (body: AnyRecord, block: string) => AnyRecord,
  reply: (res: unknown) => string | undefined,
): CreateFn {
  return async (rawBody: AnyRecord, ...rest: unknown[]) => {
    const [body, ov] = splitOverrides(rawBody ?? {});
    const query = lastUserText(body.messages);
    const block = await hook.recall(query, ov);
    const finalBody = block ? inject(body, block) : body;
    const res = await original(finalBody, ...rest);
    let answer: string | undefined;
    if (!body.stream) {
      try {
        answer = reply(res);
      } catch {
        answer = undefined;
      }
    }
    await hook.retain(query, answer, ov);
    return res;
  };
}

// ---------------------------------------------------------------------------
// OpenAI
// ---------------------------------------------------------------------------

function injectOpenAI(body: AnyRecord, block: string): AnyRecord {
  const messages = Array.isArray(body.messages) ? [...(body.messages as AnyRecord[])] : [];
  const first = messages[0];
  if (first && (first.role === "system" || first.role === "developer")) {
    const c = first.content;
    const content =
      typeof c === "string" || c == null
        ? c
          ? `${c}\n\n${block}`
          : block
        : [...(c as unknown[]), { type: "text", text: block }];
    messages[0] = { ...first, content };
  } else {
    messages.unshift({ role: "system", content: block });
  }
  return { ...body, messages };
}

function openAIReply(res: unknown): string | undefined {
  const choice = (res as { choices?: Array<{ message?: { content?: unknown } }> })?.choices?.[0];
  return textOf(choice?.message?.content) || undefined;
}

interface OpenAILike {
  chat: { completions: { create: (...args: never[]) => unknown } };
}

/**
 * Wrap an `OpenAI` client (or anything shaped like it) with automatic engram memory.
 *
 * ```ts
 * const openai = wrapOpenAI(new OpenAI(), engram, { bank: "assistant", userId: "alice" });
 * await openai.chat.completions.create({ model: "gpt-4.1", messages: [...] });
 * ```
 */
export function wrapOpenAI<T extends OpenAILike>(client: T, engram: Engram, options: AutoMemoryOptions): T {
  const hook = new Hook(engram, options);
  const completions = client.chat.completions;
  const create = makeCreate(
    completions.create.bind(completions) as unknown as CreateFn,
    hook,
    injectOpenAI,
    openAIReply,
  );
  const wrappedCompletions = overlay(completions, { create });
  const wrappedChat = overlay(client.chat, { completions: wrappedCompletions });
  return overlay(client, { chat: wrappedChat, engram });
}

// ---------------------------------------------------------------------------
// Anthropic
// ---------------------------------------------------------------------------

function injectAnthropic(body: AnyRecord, block: string): AnyRecord {
  const s = body.system;
  let system: unknown;
  if (!s) system = block;
  else if (typeof s === "string") system = `${s}\n\n${block}`;
  else system = [...(s as unknown[]), { type: "text", text: block }];
  return { ...body, system };
}

function anthropicReply(res: unknown): string | undefined {
  return textOf((res as { content?: unknown })?.content) || undefined;
}

interface AnthropicLike {
  messages: { create: (...args: never[]) => unknown };
}

/** Wrap an `Anthropic` client (or anything shaped like it) with automatic engram memory. */
export function wrapAnthropic<T extends AnthropicLike>(client: T, engram: Engram, options: AutoMemoryOptions): T {
  const hook = new Hook(engram, options);
  const messages = client.messages;
  const create = makeCreate(
    messages.create.bind(messages) as unknown as CreateFn,
    hook,
    injectAnthropic,
    anthropicReply,
  );
  return overlay(client, { messages: overlay(messages, { create }), engram });
}
