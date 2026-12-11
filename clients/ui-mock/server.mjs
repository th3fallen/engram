// Throwaway in-memory mock of the engram REST API (docs/API.md) for exercising the web UI.
// Usage: node clients/ui-mock/server.mjs [port]   (env MOCK_API_KEY=secret to require auth, MOCK_DELAY=ms)
import http from 'node:http';
import { readFile } from 'node:fs/promises';
import { randomUUID, createHash } from 'node:crypto';
import { fileURLToPath } from 'node:url';
import path from 'node:path';

const here = path.dirname(fileURLToPath(import.meta.url));
const UI = path.resolve(here, '../../crates/engram-server/ui');
const PORT = Number(process.argv[2] || process.env.PORT || 8899);
const API_KEY = process.env.MOCK_API_KEY || '';
const DELAY = Number(process.env.MOCK_DELAY ?? 120);

const now = () => new Date().toISOString().replace(/\.\d{3}Z$/, 'Z');
const daysAgo = (d) => new Date(Date.now() - d * 86400000).toISOString().replace(/\.\d{3}Z$/, 'Z');

class HttpError extends Error {
  constructor(status, code, message) { super(message); this.status = status; this.code = code; }
}
const notFound = (what) => new HttpError(404, 'not_found', `${what} not found`);
const bad = (msg) => new HttpError(400, 'invalid_request', msg);

// ---------------------------------------------------------------------------
// In-memory store
// ---------------------------------------------------------------------------
const banks = new Map(); // id -> {bank, memories: Map, entities: Map, documents: Map, models: Map, history: [], links: number}

function newBank(id, extra = {}) {
  const t = now();
  const bank = { id, name: extra.name || id, background: extra.background || '', disposition: extra.disposition || { skepticism: 3, literalism: 3, empathy: 3 }, metadata: extra.metadata || {}, created_at: t, updated_at: t };
  const b = { bank, memories: new Map(), entities: new Map(), documents: new Map(), models: new Map(), history: [], links: 0 };
  banks.set(id, b);
  return b;
}
function getBank(id) {
  const b = banks.get(id);
  if (!b) throw notFound(`bank '${id}'`);
  return b;
}

const TYPES = { Alice: 'person', Bob: 'person', Carol: 'person', Dave: 'person', Acme: 'organization', Globex: 'organization', Berlin: 'place', Lisbon: 'place', Rust: 'product', Python: 'product', Atlas: 'product', Kubernetes: 'product', Postgres: 'product', Hackathon: 'event', Kickoff: 'event' };
const STOP = new Set(['The', 'She', 'He', 'They', 'It', 'We', 'I', 'On', 'In', 'At', 'Last', 'Next', 'This', 'That', 'Monday', 'Tuesday', 'Friday', 'After', 'Before', 'Yesterday', 'Today', 'Their', 'His', 'Her', 'Our', 'A', 'An', 'And', 'But']);

function extractEntities(text) {
  const found = new Set();
  for (const m of text.matchAll(/\b[A-Z][a-zA-Z]+\b/g)) if (!STOP.has(m[0])) found.add(m[0]);
  return [...found];
}

function upsertEntity(b, name, when) {
  for (const e of b.entities.values()) {
    if (e.name.toLowerCase() === name.toLowerCase()) { e.mention_count++; if (when > e.last_seen) e.last_seen = when; if (when < e.first_seen) e.first_seen = when; return e; }
  }
  const e = { id: randomUUID(), bank_id: b.bank.id, name, entity_type: TYPES[name] || 'concept', aliases: name === 'Alice' ? ['Ali', 'A. Smith'] : [], mention_count: 1, first_seen: when, last_seen: when, metadata: {} };
  b.entities.set(e.id, e);
  return e;
}

function addMemory(b, fields) {
  const t = fields.mentioned_at || now();
  const m = {
    id: randomUUID(), bank_id: b.bank.id, kind: fields.kind || 'world', text: fields.text,
    ...(fields.context ? { context: fields.context } : {}),
    ...(fields.user_id ? { user_id: fields.user_id } : {}),
    ...(fields.document_id ? { document_id: fields.document_id } : {}),
    ...(fields.occurred_start ? { occurred_start: fields.occurred_start, occurred_end: fields.occurred_end || fields.occurred_start } : {}),
    mentioned_at: t,
    ...(fields.confidence != null ? { confidence: fields.confidence } : {}),
    proof_count: fields.proof_count || 1,
    ...(fields.evidence?.length ? { evidence: fields.evidence } : {}),
    entities: fields.entities || extractEntities(fields.text),
    tags: fields.tags || [],
    metadata: fields.metadata || {},
    consolidated: fields.consolidated ?? ['observation', 'opinion'].includes(fields.kind),
    created_at: t, updated_at: t,
  };
  for (const n of m.entities) upsertEntity(b, n, t);
  b.memories.set(m.id, m);
  b.history.push({ id: randomUUID(), bank_id: b.bank.id, memory_id: m.id, action: 'ADD', old_text: null, new_text: m.text, actor: fields.actor || 'retain', created_at: t });
  b.links += Math.min(3, b.memories.size - 1);
  return m;
}

function patchMemory(b, m, patch, actor = 'api') {
  const old = m.text;
  if (patch.text != null) m.text = patch.text;
  if (patch.tags) m.tags = patch.tags;
  if (patch.metadata) m.metadata = patch.metadata;
  if (patch.occurred_start) m.occurred_start = patch.occurred_start;
  if (patch.occurred_end) m.occurred_end = patch.occurred_end;
  m.updated_at = now();
  b.history.push({ id: randomUUID(), bank_id: b.bank.id, memory_id: m.id, action: 'UPDATE', old_text: old, new_text: m.text, actor, created_at: m.updated_at });
  for (const md of b.models.values()) md.stale = true;
}

function deleteMemory(b, id, actor = 'api') {
  const m = b.memories.get(id);
  if (!m) return false;
  b.memories.delete(id);
  b.history.push({ id: randomUUID(), bank_id: b.bank.id, memory_id: id, action: 'DELETE', old_text: m.text, new_text: null, actor, created_at: now() });
  return true;
}

// ---------------------------------------------------------------------------
// Fake "LLM" operations
// ---------------------------------------------------------------------------
function tokens(s) { return String(s).toLowerCase().match(/[a-z0-9]+/g) || []; }

function redact(text) {
  const hits = {};
  const rules = [['openai_api_key', /sk-[A-Za-z0-9]{16,}/g], ['email', /[\w.+-]+@[\w-]+\.[\w.]+/g], ['aws_access_key', /AKIA[0-9A-Z]{16}/g]];
  for (const [kind, re] of rules) {
    text = text.replace(re, () => { hits[kind] = (hits[kind] || 0) + 1; return `[REDACTED:${kind}]`; });
  }
  return { text, redactions: Object.entries(hits).map(([kind, count]) => ({ kind, count })) };
}

function retain(b, req) {
  let content = String(req.content || '');
  if (req.messages?.length) content += `\n${req.messages.map((m) => `${m.role}: ${m.content}`).join('\n')}`;
  content = content.trim();
  if (!content) throw bad('content or messages is required');
  const { text, redactions } = req.redaction === 'off' ? { text: content, redactions: [] } : redact(content);
  if (req.redaction === 'block' && redactions.length) throw new HttpError(422, 'blocked', `retain blocked: content contains ${redactions.map((r) => r.kind).join(', ')}`);
  const ts = req.timestamp || now();
  const out = [];
  if (req.document_id) {
    const prev = b.documents.get(req.document_id);
    for (const m of [...b.memories.values()]) {
      if (m.document_id === req.document_id) { deleteMemory(b, m.id, 'retain'); out.push({ id: m.id, text: m.text, kind: m.kind, event: 'DELETE', entities: m.entities }); }
    }
    b.documents.set(req.document_id, { id: req.document_id, bank_id: b.bank.id, content: text, context: req.context ?? null, metadata: req.metadata || {}, created_at: prev?.created_at || now(), updated_at: now() });
  }
  const facts = req.infer === false ? [text] : text.split(/(?<=[.!?])\s+/).map((s) => s.trim()).filter((s) => s.length > 3);
  const touched = new Set();
  for (const f of facts) {
    const dup = [...b.memories.values()].find((m) => m.text.toLowerCase() === f.toLowerCase());
    if (dup) { out.push({ id: dup.id, text: dup.text, kind: dup.kind, event: 'NONE', entities: dup.entities }); continue; }
    // "update" if it shares >= 70% tokens with an existing memory
    const ft = new Set(tokens(f));
    const similar = [...b.memories.values()].find((m) => {
      const mt = tokens(m.text);
      return mt.length > 3 && mt.filter((t) => ft.has(t)).length / Math.max(ft.size, mt.length) >= 0.7;
    });
    if (similar) {
      const prev = similar.text;
      patchMemory(b, similar, { text: f }, 'retain');
      similar.entities = extractEntities(f);
      similar.entities.forEach((n) => touched.add(n));
      out.push({ id: similar.id, text: f, kind: similar.kind, event: 'UPDATE', previous_text: prev, entities: similar.entities });
      continue;
    }
    const occurred = /last week/i.test(f) ? daysAgo(7) : /yesterday/i.test(f) ? daysAgo(1) : /last monday/i.test(f) ? daysAgo(2) : null;
    const m = addMemory(b, { kind: req.infer === false ? (req.kind || 'world') : (/\b(I|we)\b/.test(f) ? 'experience' : 'world'), text: f, context: req.context, user_id: req.user_id, document_id: req.document_id, tags: req.tags, metadata: req.metadata, mentioned_at: ts, occurred_start: occurred, consolidated: false });
    m.entities.forEach((n) => touched.add(n));
    out.push({ id: m.id, text: m.text, kind: m.kind, event: 'ADD', entities: m.entities, ...(m.occurred_start ? { occurred_start: m.occurred_start, occurred_end: m.occurred_end } : {}) });
  }
  for (const md of b.models.values()) md.stale = true;
  return { bank_id: b.bank.id, ...(req.document_id ? { document_id: req.document_id } : {}), memories: out, entities: [...touched], redactions };
}

function matchesFilter(m, f = {}) {
  if (f.kinds?.length && !f.kinds.includes(m.kind)) return false;
  for (const k of ['user_id', 'agent_id', 'run_id', 'document_id']) if (f[k] && m[k] !== f[k]) return false;
  if (f.tags?.length && !f.tags.some((t) => m.tags.includes(t))) return false;
  return true;
}

function recall(b, req) {
  if (!req.query?.trim()) throw bad('query is required');
  const q = tokens(req.query);
  const strategies = req.strategies || ['semantic', 'keyword', 'graph', 'temporal'];
  const filter = { ...(req.filter || {}), ...(req.kinds ? { kinds: req.kinds } : {}) };
  const pool = [...b.memories.values()].filter((m) => matchesFilter(m, filter));
  let time_range = null;
  if (/last week/i.test(req.query)) time_range = { start: daysAgo(14), end: daysAgo(7), expression: 'last week' };
  else if (/yesterday/i.test(req.query)) time_range = { start: daysAgo(1), end: now(), expression: 'yesterday' };
  const lists = {};
  for (const s of strategies) {
    const scored = pool.map((m) => {
      const mt = tokens(m.text);
      let score = 0;
      if (s === 'keyword') score = q.filter((t) => mt.includes(t)).length / Math.max(1, q.length);
      if (s === 'semantic') score = (q.filter((t) => mt.some((x) => x.startsWith(t.slice(0, 4)))).length / Math.max(1, q.length)) * 0.9 + (m.text.length % 7) / 100;
      if (s === 'graph') score = m.entities.filter((e) => q.includes(e.toLowerCase())).length * 0.5;
      if (s === 'temporal') score = time_range && m.occurred_start ? 0.6 : 0;
      return { m, score };
    }).filter((x) => x.score > 0).sort((a, b) => b.score - a.score).slice(0, 50);
    lists[s] = scored;
  }
  const fused = new Map();
  for (const [s, list] of Object.entries(lists)) {
    list.forEach((x, i) => {
      const e = fused.get(x.m.id) || { memory: x.m, score: 0, sources: [] };
      e.score += 1 / (60 + i + 1);
      e.sources.push({ strategy: s, rank: i + 1, score: Number(x.score.toFixed(4)) });
      fused.set(x.m.id, e);
    });
  }
  let results = [...fused.values()].sort((a, b) => b.score - a.score);
  if (req.rerank !== false) results = results.map((r) => ({ ...r, score: Math.min(0.99, r.score * 25 + r.sources.length * 0.05) })).sort((a, b) => b.score - a.score);
  results = results.slice(0, req.top_k || 20);
  let total = 0;
  const budget = req.max_tokens || 4096;
  results = results.filter((r) => { const t = Math.ceil(r.memory.text.length / 4); if (total + t > budget) return false; total += t; return true; });
  const names = new Set(results.flatMap((r) => r.memory.entities));
  const entities = req.include_entities ? [...b.entities.values()].filter((e) => names.has(e.name)) : [];
  return {
    results: results.map((r) => ({ ...r, score: Number(r.score.toFixed(4)) })),
    entities,
    ...(time_range ? { time_range } : {}),
    total_tokens: total,
    ...(req.trace ? { trace: { query_tokens: q, strategies: Object.fromEntries(Object.entries(lists).map(([s, l]) => [s, { candidates: l.length, top: l.slice(0, 3).map((x) => ({ id: x.m.id, score: x.score })) }])), fusion: { method: 'rrf', k: 60 }, rerank: { applied: req.rerank !== false, model: 'mock-cross-encoder' }, timings_ms: { semantic: 3.1, keyword: 0.8, graph: 2.2, temporal: 0.4, rerank: 11.7 } } } : {}),
  };
}

function reflect(b, req) {
  if (!req.query?.trim()) throw bad('query is required');
  const r = recall(b, { query: req.query, top_k: 6, filter: req.filter, include_entities: false });
  const sources = r.results.map((x) => x.memory);
  const models = [...b.models.values()].slice(0, 1).map((m) => m.id);
  const opinions = [];
  if (sources.length) {
    const op = addMemory(b, { kind: 'opinion', text: `Based on ${sources.length} memories, the answer to "${req.query.slice(0, 60)}" is likely positive.`, confidence: 0.55 + (sources.length % 4) / 10, actor: 'reflect', evidence: sources.slice(0, 2).map((s) => ({ memory_id: s.id, quote: s.text.slice(0, 80) })) });
    if (req.save_opinions === false) b.memories.delete(op.id);
    opinions.push(op);
  }
  const answer = sources.length
    ? `## Answer\n\nBased on what I remember, here is what I know about **${req.query.replace(/[?]/g, '')}**:\n\n${sources.slice(0, 4).map((s) => `- ${s.text}`).join('\n')}\n\nOverall I'd say *yes*, with moderate confidence. See \`sources\` for details, or [the docs](https://example.com/docs).\n\n<script>alert('xss test — must render as text')</script>`
    : "I don't have any memories relevant to that question yet.";
  return { answer, sources, opinions, mental_models: models, queries: [req.query, `${tokens(req.query).slice(0, 2).join(' ')} details`] };
}

function consolidate(b) {
  const pending = [...b.memories.values()].filter((m) => !m.consolidated && (m.kind === 'world' || m.kind === 'experience'));
  let created = 0; let updated = 0; let unchanged = 0;
  const byEntity = new Map();
  for (const m of pending) {
    m.consolidated = true;
    const e = m.entities[0];
    if (!e) { unchanged++; continue; }
    if (!byEntity.has(e)) byEntity.set(e, []);
    byEntity.get(e).push(m);
  }
  for (const [e, ms] of byEntity) {
    const existing = [...b.memories.values()].find((m) => m.kind === 'observation' && m.entities[0] === e);
    if (existing) {
      patchMemory(b, existing, { text: `${e}: ${ms.map((m) => m.text.replace(/\.$/, '')).join('; ')}.` }, 'consolidation');
      existing.proof_count += ms.length;
      existing.evidence = [...(existing.evidence || []), ...ms.map((m) => ({ memory_id: m.id, quote: m.text }))];
      updated++;
    } else {
      addMemory(b, { kind: 'observation', text: `${e}: ${ms.map((m) => m.text.replace(/\.$/, '')).join('; ')}.`, proof_count: ms.length, evidence: ms.map((m) => ({ memory_id: m.id, quote: m.text })), entities: [e], actor: 'consolidation' });
      created++;
    }
  }
  return { bank_id: b.bank.id, processed: pending.length, created, updated, unchanged };
}

function modelContent(b, question) {
  const r = recall(b, { query: question, top_k: 5 });
  const lines = r.results.map((x) => `- ${x.memory.text}`);
  return {
    content: lines.length ? `### Summary\n\nAnswer to: _${question}_\n\n${lines.join('\n')}\n\n**Confidence:** moderate. Uses \`${lines.length}\` memories.` : '_No relevant memories yet._',
    source_ids: r.results.map((x) => x.memory.id),
  };
}

function createModel(b, body) {
  if (!body.name || !body.question) throw bad('name and question are required');
  const t = now();
  const m = { id: randomUUID(), bank_id: b.bank.id, name: body.name, question: body.question, ...modelContent(b, body.question), auto_refresh: body.auto_refresh ?? true, stale: false, filter: body.filter || {}, last_refreshed_at: t, created_at: t, updated_at: t };
  b.models.set(m.id, m);
  return m;
}

// ---------------------------------------------------------------------------
// Seed data
// ---------------------------------------------------------------------------
function seed() {
  const b = newBank('default', { name: 'Acme assistant', background: 'I am a coding assistant for Acme. I help the platform team remember decisions and people.', disposition: { skepticism: 4, literalism: 2, empathy: 3 } });
  const facts = [
    ['Alice joined Acme as CTO.', 30, 'onboarding call', 'u1', ['onboarding']],
    ['Alice prefers Rust over Python for backend services.', 29, 'onboarding call', 'u1', ['preferences']],
    ['Bob leads the Atlas project at Acme.', 25, 'slack #eng', 'u1', ['projects']],
    ['Atlas is migrating from Postgres to a sharded Postgres cluster on Kubernetes.', 20, 'design review', 'u1', ['projects', 'infra']],
    ['Carol moved from Globex to Acme in Berlin.', 18, 'hallway chat', 'u2', []],
    ['Carol is allergic to peanuts.', 17, 'team lunch', 'u2', ['health']],
    ['Dave organised the Acme Hackathon in Lisbon.', 15, 'newsletter', 'u2', ['events']],
    ['Alice and Bob paired on the Atlas Kickoff last week.', 9, 'standup', 'u1', ['projects']],
    ['I suggested using Rust for the Atlas ingestion service.', 8, 'chat', 'u1', []],
    ['Bob thinks Kubernetes is overkill for small services.', 6, 'slack #eng', 'u1', ['opinions']],
    ['Alice gave a talk about Rust async at the Berlin meetup.', 4, 'calendar', 'u1', ['events']],
    ['Dave prefers Python for data pipelines.', 3, 'chat', 'u2', ['preferences']],
    ['Carol and Alice reviewed the Atlas security design yesterday.', 1, 'design review', 'u2', ['projects']],
    ['I helped Bob debug a Postgres deadlock.', 1, 'chat', 'u1', []],
  ];
  for (let i = 0; i < 40; i++) {
    const [text, d, context, user_id, tags] = facts[i % facts.length];
    const suffix = i < facts.length ? '' : ` (note ${Math.floor(i / facts.length)})`;
    addMemory(b, { kind: /^I /.test(text) ? 'experience' : 'world', text: text.replace(/\.$/, `${suffix}.`), context, user_id, tags, mentioned_at: daysAgo(d + i * 0.01), occurred_start: i % 3 === 0 ? daysAgo(d + 1) : null, document_id: i < 3 ? 'call-17' : i < 6 ? 'slack-dump-2' : null, consolidated: i < 20 });
  }
  b.documents.set('call-17', { id: 'call-17', bank_id: 'default', content: 'Onboarding call transcript.\nAlice joined Acme as CTO. Alice prefers Rust over Python for backend services.\nBob leads the Atlas project.', context: 'onboarding call', metadata: { source: 'zoom', duration_min: 32 }, created_at: daysAgo(30), updated_at: daysAgo(30) });
  b.documents.set('slack-dump-2', { id: 'slack-dump-2', bank_id: 'default', content: 'Atlas is migrating to a sharded Postgres cluster.\nCarol moved from Globex to Acme in Berlin.\nCarol is allergic to peanuts. <b>not bold</b>', context: 'slack export', metadata: {}, created_at: daysAgo(20), updated_at: daysAgo(18) });
  const ws = [...b.memories.values()];
  addMemory(b, { kind: 'observation', text: 'Alice consistently advocates Rust for performance-critical services.', proof_count: 3, evidence: ws.filter((m) => /Rust/.test(m.text)).slice(0, 3).map((m) => ({ memory_id: m.id, quote: m.text })), entities: ['Alice', 'Rust'], actor: 'consolidation', mentioned_at: daysAgo(2) });
  addMemory(b, { kind: 'opinion', text: 'Alice would be a strong candidate to lead the Rust guild.', confidence: 0.78, evidence: ws.filter((m) => /Alice/.test(m.text)).slice(0, 2).map((m) => ({ memory_id: m.id, quote: m.text })), entities: ['Alice', 'Rust'], actor: 'reflect', mentioned_at: daysAgo(1) });
  const first = ws[1];
  patchMemory(b, first, { text: 'Alice strongly prefers Rust over Python for backend services.' }, 'retain');
  createModel(b, { name: 'Team tech preferences', question: 'Which languages and tools does each team member prefer?', auto_refresh: true });
  const m2 = createModel(b, { name: 'Atlas status', question: 'What is the current state of the Atlas project?', auto_refresh: false });
  m2.stale = true;
  b.links = 57;

  const e = newBank('empty-bank', { name: 'Empty bank' });
  e.bank.background = '';
}
seed();

function stats(b) {
  const memories_by_kind = {};
  for (const m of b.memories.values()) memories_by_kind[m.kind] = (memories_by_kind[m.kind] || 0) + 1;
  return {
    memories_by_kind, total_memories: b.memories.size, entities: b.entities.size, documents: b.documents.size, links: b.links, mental_models: b.models.size,
    unconsolidated: [...b.memories.values()].filter((m) => !m.consolidated && ['world', 'experience'].includes(m.kind)).length,
  };
}

function entityGraph(b, limit) {
  const ents = [...b.entities.values()].sort((a, c) => c.mention_count - a.mention_count).slice(0, limit);
  const byName = new Map(ents.map((e) => [e.name, e]));
  const w = new Map();
  for (const m of b.memories.values()) {
    const es = m.entities.filter((n) => byName.has(n));
    for (let i = 0; i < es.length; i++) for (let j = i + 1; j < es.length; j++) {
      const [a, c] = [byName.get(es[i]).id, byName.get(es[j]).id].sort();
      const k = `${a}|${c}`;
      w.set(k, (w.get(k) || 0) + 1);
    }
  }
  return {
    nodes: ents.map((e) => ({ id: e.id, label: e.name, entity_type: e.entity_type, count: e.mention_count })),
    edges: [...w].map(([k, weight]) => { const [source, target] = k.split('|'); return { source, target, weight }; }),
  };
}

const CONFIG = {
  server: { host: '127.0.0.1', port: 8888, ui: true, api_key: '***', cors: false },
  store: { backend: 'sqlite', path: 'engram.db' },
  llm: { provider: 'openai', model: 'gpt-4.1-mini', base_url: 'https://api.openai.com/v1', api_key: 'sk-…***', temperature: 0.1, timeout_secs: 60 },
  embedding: { provider: 'local', model: 'bge-small-en-v1.5', dimensions: 384 },
  reranker: { enabled: true, model: 'bge-reranker-base' },
  retain: { infer: true, dedupe_threshold: 0.92 },
  recall: { top_k: 20, max_tokens: 4096, rrf_k: 60, strategies: ['semantic', 'keyword', 'graph', 'temporal'] },
  reflect: { max_iterations: 3, max_tokens: 6000, save_opinions: true },
  consolidation: { enabled: true, interval_secs: 300, batch_size: 50 },
  mental_models: { refresh_interval_secs: 600 },
  redaction: { mode: 'redact', patterns: ['openai_api_key', 'aws_access_key', 'email'] },
};

// ---------------------------------------------------------------------------
// HTTP
// ---------------------------------------------------------------------------
async function readBody(req) {
  const chunks = [];
  for await (const c of req) chunks.push(c);
  const s = Buffer.concat(chunks).toString('utf8');
  if (!s) return {};
  try { return JSON.parse(s); } catch { throw bad('invalid JSON body'); }
}

async function handle(req, res) {
  const url = new URL(req.url, 'http://x');
  const p = url.pathname;
  const send = (status, data) => { res.writeHead(status, { 'content-type': 'application/json' }); res.end(JSON.stringify(data)); };

  // static UI
  const statics = { '/': ['index.html', 'text/html; charset=utf-8'], '/ui/app.js': ['app.js', 'text/javascript; charset=utf-8'], '/ui/styles.css': ['styles.css', 'text/css; charset=utf-8'] };
  if (req.method === 'GET' && statics[p]) {
    const [f, ct] = statics[p];
    res.writeHead(200, { 'content-type': ct, 'cache-control': 'no-store' });
    res.end(await readFile(path.join(UI, f)));
    return;
  }
  if (p === '/health') return send(200, { status: 'ok', version: '0.1.0-mock' });

  if (API_KEY) {
    const auth = req.headers.authorization || '';
    if (auth !== `Bearer ${API_KEY}` && req.headers['x-api-key'] !== API_KEY) throw new HttpError(401, 'unauthorized', 'missing or invalid API key');
  }
  if (DELAY) await new Promise((r) => setTimeout(r, DELAY));
  const body = ['POST', 'PUT', 'PATCH'].includes(req.method) ? await readBody(req) : {};
  const M = req.method;
  const seg = p.split('/').filter(Boolean).map(decodeURIComponent);

  if (p === '/v1/config' && M === 'GET') return send(200, CONFIG);
  if (p === '/v1/background/run' && M === 'POST') {
    const consolidation = [...banks.values()].map(consolidate);
    const refreshed_models = [];
    for (const b of banks.values()) for (const m of b.models.values()) if (m.auto_refresh && m.stale) { Object.assign(m, modelContent(b, m.question), { stale: false, last_refreshed_at: now() }); refreshed_models.push(m.id); }
    return send(200, { consolidation, refreshed_models });
  }
  if (p === '/v1/banks') {
    if (M === 'GET') return send(200, { banks: [...banks.values()].map((b) => b.bank) });
    if (M === 'POST') {
      if (!body.id || !/^[A-Za-z0-9_.:-]{1,128}$/.test(body.id)) throw bad('invalid bank id');
      if (banks.has(body.id)) throw new HttpError(409, 'conflict', `bank '${body.id}' already exists`);
      return send(201, newBank(body.id, body).bank);
    }
  }
  if (seg[0] !== 'v1' || seg[1] !== 'banks' || !seg[2]) throw notFound(`route ${M} ${p}`);
  const bankId = seg[2];
  const rest = seg.slice(3);

  if (!rest.length) {
    if (M === 'GET') { const b = getBank(bankId); return send(200, { bank: b.bank, stats: stats(b) }); }
    if (M === 'PUT' || M === 'PATCH') {
      let b = banks.get(bankId);
      if (!b) { if (M === 'PATCH') throw notFound(`bank '${bankId}'`); b = newBank(bankId); }
      for (const k of ['name', 'background', 'disposition', 'metadata']) if (body[k] !== undefined) b.bank[k] = body[k];
      b.bank.updated_at = now();
      return send(200, b.bank);
    }
    if (M === 'DELETE') { getBank(bankId); banks.delete(bankId); return send(200, { deleted: true }); }
  }
  const [r0, r1, r2] = rest;
  if (r0 === 'retain' && M === 'POST') {
    const b = banks.get(bankId) || newBank(bankId);
    if (r1 === 'batch') return send(200, { results: (body.items || []).map((it) => retain(b, it)) });
    return send(200, retain(b, body));
  }
  const b = getBank(bankId);
  if (r0 === 'recall' && M === 'POST') return send(200, recall(b, body));
  if (r0 === 'reflect' && M === 'POST') {
    if (/fail/i.test(body.query || '')) throw new HttpError(502, 'llm_error', 'LLM provider returned 503: upstream overloaded (mock)');
    return send(200, reflect(b, body));
  }
  if (r0 === 'consolidate' && M === 'POST') return send(200, consolidate(b));

  if (r0 === 'memories') {
    const qp = url.searchParams;
    const filt = (m) => {
      const kinds = qp.get('kind') ? qp.get('kind').split(',') : null;
      if (kinds && !kinds.includes(m.kind)) return false;
      for (const k of ['user_id', 'agent_id', 'run_id', 'document_id']) if (qp.get(k) && m[k] !== qp.get(k)) return false;
      const tags = qp.get('tag') ? qp.get('tag').split(',') : null;
      if (tags && !tags.some((t) => m.tags.includes(t))) return false;
      if (qp.get('q') && !tokens(qp.get('q')).every((t) => tokens(m.text).includes(t))) return false;
      return true;
    };
    if (!r1) {
      if (M === 'GET') {
        const all = [...b.memories.values()].filter(filt).sort((a, c) => c.mentioned_at.localeCompare(a.mentioned_at));
        const limit = Math.min(1000, Number(qp.get('limit') || 50)); const offset = Number(qp.get('offset') || 0);
        return send(200, { memories: all.slice(offset, offset + limit), total: all.length });
      }
      if (M === 'DELETE') {
        const hasFilter = ['kind', 'user_id', 'agent_id', 'run_id', 'document_id', 'tag'].some((k) => qp.get(k));
        if (!hasFilter && qp.get('all') !== 'true') throw bad('refusing to delete all memories without a filter or all=true');
        let n = 0;
        for (const m of [...b.memories.values()]) if (filt(m) && deleteMemory(b, m.id)) n++;
        return send(200, { deleted: n });
      }
    }
    const m = b.memories.get(r1);
    if (r2 === 'history' && M === 'GET') {
      if (!m && !b.history.some((hh) => hh.memory_id === r1)) throw notFound(`memory '${r1}'`);
      return send(200, { history: b.history.filter((hh) => hh.memory_id === r1) });
    }
    if (!m) throw notFound(`memory '${r1}'`);
    if (M === 'GET') return send(200, m);
    if (M === 'PATCH') { if (body.text === '') throw bad('text must not be empty'); patchMemory(b, m, body); return send(200, m); }
    if (M === 'DELETE') { deleteMemory(b, m.id); return send(200, { deleted: true }); }
  }

  if (r0 === 'entities' && M === 'GET') {
    if (!r1) {
      const q = (url.searchParams.get('q') || '').toLowerCase();
      const limit = Number(url.searchParams.get('limit') || 100); const offset = Number(url.searchParams.get('offset') || 0);
      const all = [...b.entities.values()].filter((e) => !q || e.name.toLowerCase().includes(q) || e.aliases.some((a) => a.toLowerCase().includes(q))).sort((a, c) => c.mention_count - a.mention_count);
      return send(200, { entities: all.slice(offset, offset + limit) });
    }
    const e = b.entities.get(r1);
    if (!e) throw notFound(`entity '${r1}'`);
    const memories = [...b.memories.values()].filter((m) => m.entities.includes(e.name));
    const counts = new Map();
    for (const m of memories) for (const n of m.entities) if (n !== e.name) counts.set(n, (counts.get(n) || 0) + 1);
    const related = [...counts].map(([n, count]) => ({ entity: [...b.entities.values()].find((x) => x.name === n), count })).filter((x) => x.entity);
    return send(200, { entity: e, memories, related });
  }
  if (r0 === 'graph' && M === 'GET') return send(200, entityGraph(b, Number(url.searchParams.get('limit') || 100)));

  if (r0 === 'documents') {
    if (!r1 && M === 'GET') {
      const limit = Number(url.searchParams.get('limit') || 100); const offset = Number(url.searchParams.get('offset') || 0);
      return send(200, { documents: [...b.documents.values()].slice(offset, offset + limit) });
    }
    const d = b.documents.get(r1);
    if (!d) throw notFound(`document '${r1}'`);
    if (M === 'GET') return send(200, { document: d, memories: [...b.memories.values()].filter((m) => m.document_id === d.id) });
    if (M === 'DELETE') {
      for (const m of [...b.memories.values()]) if (m.document_id === d.id) deleteMemory(b, m.id);
      b.documents.delete(d.id);
      return send(200, { deleted: true });
    }
  }

  if (r0 === 'mental-models') {
    if (!r1) {
      if (M === 'GET') return send(200, { mental_models: [...b.models.values()] });
      if (M === 'POST') return send(201, createModel(b, body));
    }
    const m = b.models.get(r1);
    if (!m) throw notFound(`mental model '${r1}'`);
    if (r2 === 'refresh' && M === 'POST') { Object.assign(m, modelContent(b, m.question), { stale: false, last_refreshed_at: now(), updated_at: now() }); return send(200, m); }
    if (!r2 && M === 'GET') return send(200, m);
    if (!r2 && M === 'DELETE') { b.models.delete(m.id); return send(200, { deleted: true }); }
  }
  throw notFound(`route ${M} ${p}`);
}

http.createServer(async (req, res) => {
  try {
    await handle(req, res);
  } catch (e) {
    const status = e.status || 500;
    if (status === 500) console.error(e);
    res.writeHead(status, { 'content-type': 'application/json' });
    res.end(JSON.stringify({ error: { code: e.code || 'internal', message: e.message } }));
  }
  console.log(`${req.method} ${req.url} -> ${res.statusCode}`);
}).listen(PORT, '127.0.0.1', () => console.log(`engram UI mock on http://127.0.0.1:${PORT}${API_KEY ? ' (API key required)' : ''}`));

// keep md5-ish helper referenced for parity with mem0 API (unused by the UI)
export const hash = (t) => createHash('md5').update(t).digest('hex');
