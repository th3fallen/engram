/**
 * Wire types for the engram REST API. They mirror the Rust types in
 * `crates/engram-types/src/{model,api}.rs`; field names are snake_case exactly as on the wire.
 * Timestamps are RFC 3339 strings; ids are strings (UUIDs for memories/entities/mental models).
 */

export type Metadata = Record<string, unknown>;
/** RFC 3339 timestamp, e.g. `"2026-12-09T10:00:00Z"`. `Date` objects are accepted on input. */
export type Timestamp = string;
export type TimestampInput = string | Date;

export type MemoryKind = "world" | "experience" | "observation" | "opinion";
export type MemoryEvent = "ADD" | "UPDATE" | "DELETE" | "NONE";
export type HistoryAction = "ADD" | "UPDATE" | "DELETE";
export type Strategy = "semantic" | "keyword" | "graph" | "temporal";
export type Budget = "low" | "mid" | "high";
export type RedactionMode = "off" | "redact" | "block";
export type Role = "system" | "user" | "assistant" | "tool";

// ---------------------------------------------------------------------------
// Banks
// ---------------------------------------------------------------------------

export interface Disposition {
  /** 1 (low) .. 5 (high) */
  skepticism: number;
  literalism: number;
  empathy: number;
}

export interface Bank {
  id: string;
  name: string;
  background: string;
  disposition: Disposition;
  metadata: Metadata;
  created_at: Timestamp;
  updated_at: Timestamp;
}

export interface BankStats {
  memories_by_kind: Record<string, number>;
  total_memories: number;
  entities: number;
  documents: number;
  links: number;
  mental_models: number;
  unconsolidated: number;
}

export interface BankWithStats {
  bank: Bank;
  stats: BankStats;
}

/** Create-or-update body. Missing fields keep current values (or defaults on create). */
export interface BankUpsert {
  /** Required for `createBank`; ignored when the id comes from the path. */
  id?: string;
  name?: string;
  background?: string;
  disposition?: Disposition;
  metadata?: Metadata;
}

// ---------------------------------------------------------------------------
// Memories
// ---------------------------------------------------------------------------

export interface Evidence {
  memory_id: string;
  quote: string;
}

export interface Memory {
  id: string;
  bank_id: string;
  kind: MemoryKind;
  text: string;
  context?: string;
  user_id?: string;
  agent_id?: string;
  run_id?: string;
  document_id?: string;
  occurred_start?: Timestamp;
  occurred_end?: Timestamp;
  mentioned_at: Timestamp;
  confidence?: number;
  proof_count: number;
  /** Present for observations/opinions only. */
  evidence?: Evidence[];
  entities: string[];
  tags: string[];
  metadata: Metadata;
  consolidated: boolean;
  created_at: Timestamp;
  updated_at: Timestamp;
}

export interface MemoryList {
  memories: Memory[];
  total: number;
}

export interface HistoryEvent {
  id: string;
  bank_id: string;
  memory_id: string;
  action: HistoryAction;
  old_text?: string | null;
  new_text?: string | null;
  actor?: string | null;
  created_at: Timestamp;
}

export interface MemoryUpdate {
  text?: string;
  tags?: string[];
  metadata?: Metadata;
  occurred_start?: TimestampInput;
  occurred_end?: TimestampInput;
}

/** Conjunctive filter: every set field must match. */
export interface MemoryFilter {
  kinds?: MemoryKind[];
  user_id?: string;
  agent_id?: string;
  run_id?: string;
  document_id?: string;
  /** Matches if the memory has ANY of these tags. */
  tags?: string[];
  /** Top-level metadata equality. */
  metadata?: Metadata;
  time_start?: TimestampInput;
  time_end?: TimestampInput;
  consolidated?: boolean;
  ids?: string[];
}

/** Query parameters of `GET /v1/banks/{bank}/memories`. */
export interface ListMemoriesParams {
  kind?: MemoryKind | MemoryKind[] | string;
  user_id?: string;
  agent_id?: string;
  run_id?: string;
  document_id?: string;
  /** Any-of. */
  tag?: string | string[];
  /** Keyword search. */
  q?: string;
  /** Default 50, max 1000. */
  limit?: number;
  offset?: number;
}

/** Query parameters of `DELETE /v1/banks/{bank}/memories`. At least one filter, or `all: true`. */
export interface DeleteMemoriesParams {
  kind?: MemoryKind | MemoryKind[] | string;
  user_id?: string;
  agent_id?: string;
  run_id?: string;
  document_id?: string;
  tag?: string | string[];
  all?: boolean;
}

export interface PageParams {
  limit?: number;
  offset?: number;
}

// ---------------------------------------------------------------------------
// Entities, graph, documents
// ---------------------------------------------------------------------------

export interface Entity {
  id: string;
  bank_id: string;
  name: string;
  /** person | organization | place | product | event | concept | other */
  entity_type: string;
  aliases: string[];
  mention_count: number;
  first_seen: Timestamp;
  last_seen: Timestamp;
  metadata: Metadata;
}

export interface RelatedEntity {
  entity: Entity;
  count: number;
}

export interface EntityDetail {
  entity: Entity;
  memories: Memory[];
  related: RelatedEntity[];
}

export interface GraphNode {
  id: string;
  label: string;
  entity_type: string;
  count: number;
}

export interface GraphEdge {
  source: string;
  target: string;
  weight: number;
}

export interface EntityGraph {
  nodes: GraphNode[];
  edges: GraphEdge[];
}

export interface Document {
  id: string;
  bank_id: string;
  content: string;
  context?: string | null;
  metadata: Metadata;
  created_at: Timestamp;
  updated_at: Timestamp;
}

export interface DocumentDetail {
  document: Document;
  memories: Memory[];
}

// ---------------------------------------------------------------------------
// Mental models
// ---------------------------------------------------------------------------

export interface MentalModel {
  id: string;
  bank_id: string;
  name: string;
  question: string;
  content: string;
  source_ids: string[];
  auto_refresh: boolean;
  stale: boolean;
  filter: MemoryFilter;
  last_refreshed_at?: Timestamp | null;
  created_at: Timestamp;
  updated_at: Timestamp;
}

export interface MentalModelCreate {
  name: string;
  question: string;
  auto_refresh?: boolean;
  filter?: MemoryFilter;
}

// ---------------------------------------------------------------------------
// Retain
// ---------------------------------------------------------------------------

export interface ChatMessage {
  role: Role;
  content: string;
  name?: string;
  timestamp?: TimestampInput;
}

/** Provide `content` (free text) and/or `messages` (a chat transcript). */
export interface RetainRequest {
  content?: string;
  messages?: ChatMessage[];
  context?: string;
  /** When the content was produced (defaults to now). Anchors relative dates. */
  timestamp?: TimestampInput;
  /** Re-retaining the same document id replaces its previous memories. */
  document_id?: string;
  user_id?: string;
  agent_id?: string;
  run_id?: string;
  metadata?: Metadata;
  tags?: string[];
  /** `true` (default): LLM extracts facts. `false`: store verbatim as one memory. */
  infer?: boolean;
  /** Kind used when `infer === false` (default `world`). */
  kind?: MemoryKind;
  redaction?: RedactionMode;
}

export interface RetainedMemory {
  id: string;
  text: string;
  kind: MemoryKind;
  event: MemoryEvent;
  previous_text?: string;
  entities: string[];
  occurred_start?: Timestamp;
  occurred_end?: Timestamp;
}

export interface RedactionHit {
  kind: string;
  count: number;
}

export interface RetainResponse {
  bank_id: string;
  document_id?: string;
  memories: RetainedMemory[];
  entities: string[];
  redactions: RedactionHit[];
}

// ---------------------------------------------------------------------------
// Recall
// ---------------------------------------------------------------------------

export interface RecallRequest {
  query: string;
  top_k?: number;
  max_tokens?: number;
  /** Shorthand for `filter.kinds`. */
  kinds?: MemoryKind[];
  filter?: MemoryFilter;
  strategies?: Strategy[];
  rerank?: boolean;
  budget?: Budget;
  reference_time?: TimestampInput;
  include_entities?: boolean;
  trace?: boolean;
}

export interface StrategyHit {
  strategy: Strategy;
  rank: number;
  score: number;
}

export interface RecallHit {
  memory: Memory;
  score: number;
  sources: StrategyHit[];
}

export interface TimeRange {
  start?: Timestamp;
  end?: Timestamp;
  expression?: string;
}

export interface RecallResponse {
  results: RecallHit[];
  entities: Entity[];
  time_range?: TimeRange | null;
  total_tokens: number;
  trace?: unknown;
}

// ---------------------------------------------------------------------------
// Reflect
// ---------------------------------------------------------------------------

export interface ReflectRequest {
  query: string;
  context?: string;
  filter?: MemoryFilter;
  max_tokens?: number;
  max_iterations?: number;
  save_opinions?: boolean;
  response_schema?: unknown;
  budget?: Budget;
  reference_time?: TimestampInput;
}

export interface ReflectResponse {
  answer: string;
  structured?: unknown;
  sources: Memory[];
  opinions: Memory[];
  mental_models: string[];
  queries: string[];
}

// ---------------------------------------------------------------------------
// Maintenance & service
// ---------------------------------------------------------------------------

export interface ConsolidationReport {
  bank_id: string;
  processed: number;
  created: number;
  updated: number;
  unchanged: number;
}

export interface BackgroundReport {
  consolidation: ConsolidationReport[];
  refreshed_models: string[];
}

export interface HealthResponse {
  status: string;
  version: string;
  [key: string]: unknown;
}

// ---------------------------------------------------------------------------
// mem0-compatible API
// ---------------------------------------------------------------------------

export interface Mem0MemoryItem {
  id: string;
  memory: string;
  hash?: string;
  metadata?: Metadata | null;
  user_id?: string;
  agent_id?: string;
  run_id?: string;
  created_at?: Timestamp;
  updated_at?: Timestamp;
  score?: number;
  [key: string]: unknown;
}

export interface Mem0AddResult {
  results: Array<{ id: string; memory: string; event: MemoryEvent }>;
}

export interface Mem0SearchResult {
  results: Mem0MemoryItem[];
}

export interface Mem0HistoryEntry {
  id: string;
  memory_id: string;
  old_memory: string | null;
  new_memory: string | null;
  event: HistoryAction | string;
  created_at: Timestamp;
}

export interface Mem0Message {
  message: string;
}
