// engram web UI — vanilla ES module, no dependencies, no network resources besides the engram API.
// All user / memory text is rendered via textContent (the h() helper) — never via innerHTML, except the
// markdown renderer which escapes its whole input before adding markup.

const LS_KEY = 'engram.apiKey';
const LS_BANK = 'engram.bank';
const LS_THEME = 'engram.theme';
const KINDS = ['world', 'experience', 'observation', 'opinion'];
const STRATEGIES = ['semantic', 'keyword', 'graph', 'temporal'];
const BANK_ID_RE = /^[A-Za-z0-9_.:-]{1,128}$/;

const state = {
  banks: [],
  bank: localStorage.getItem(LS_BANK) || '',
  banksError: null,
  memFilters: defaultMemFilters(),
  models: { bank: null, list: null },
};

function defaultMemFilters() {
  return { kind: '', user_id: '', tag: '', q: '', document_id: '', limit: 50, offset: 0 };
}

// ---------------------------------------------------------------------------
// DOM helpers
// ---------------------------------------------------------------------------

const $ = (sel, root = document) => root.querySelector(sel);
const PROPS = new Set(['value', 'checked', 'disabled', 'selected', 'open', 'indeterminate']);

/** Create an element. Strings/numbers become text nodes (never parsed as HTML). */
function h(tag, props, ...children) {
  const el = document.createElement(tag);
  if (props) {
    for (const [k, v] of Object.entries(props)) {
      if (v == null || v === false) continue;
      if (k === 'class') el.className = v;
      else if (k === 'style' && typeof v === 'object') Object.assign(el.style, v);
      else if (k.startsWith('on') && typeof v === 'function') el.addEventListener(k.slice(2), v);
      else if (PROPS.has(k)) el[k] = v;
      else el.setAttribute(k, v === true ? '' : String(v));
    }
  }
  append(el, children);
  return el;
}
function append(el, children) {
  for (const c of children) {
    if (c == null || c === false) continue;
    if (Array.isArray(c)) append(el, c);
    else if (c instanceof Node) el.append(c);
    else el.append(document.createTextNode(String(c)));
  }
  return el;
}

function debounce(fn, ms) {
  let t;
  return (...a) => { clearTimeout(t); t = setTimeout(() => fn(...a), ms); };
}

function escapeHtml(s) {
  return String(s).replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
}

function fmtDate(iso, withTime = true) {
  if (!iso) return '';
  const d = new Date(iso);
  if (isNaN(d)) return String(iso);
  return withTime
    ? d.toLocaleString(undefined, { dateStyle: 'medium', timeStyle: 'short' })
    : d.toLocaleDateString(undefined, { dateStyle: 'medium' });
}
function dateEl(iso, withTime = true) {
  if (!iso) return h('span', { class: 'faint' }, '—');
  return h('time', { datetime: iso, title: iso }, fmtDate(iso, withTime));
}
function fmtNum(n) {
  return typeof n === 'number' ? n.toLocaleString() : String(n ?? '—');
}
function fmtScore(n) {
  if (typeof n !== 'number') return '—';
  const a = Math.abs(n);
  return a !== 0 && a < 0.01 ? n.toExponential(2) : n.toFixed(3);
}
/** datetime-local value (local time) → RFC 3339 UTC, or undefined. */
function localToRfc3339(v) {
  if (!v) return undefined;
  const d = new Date(v);
  if (isNaN(d)) return undefined;
  return d.toISOString().replace(/\.\d{3}Z$/, 'Z');
}
function splitList(s) {
  return String(s || '').split(',').map((x) => x.trim()).filter(Boolean);
}
function shortId(id) {
  return String(id || '').slice(0, 8);
}
function plural(n, one, many = `${one}s`) {
  return `${fmtNum(n)} ${n === 1 ? one : many}`;
}

// ---------------------------------------------------------------------------
// API
// ---------------------------------------------------------------------------

class ApiError extends Error {
  constructor(code, message, status) {
    super(message);
    this.code = code;
    this.status = status;
  }
}

let keyPrompt = null; // shared promise so concurrent 401s show one dialog

async function api(method, path, body) {
  for (;;) {
    const headers = { Accept: 'application/json' };
    const key = localStorage.getItem(LS_KEY);
    if (key) headers.Authorization = `Bearer ${key}`;
    if (body !== undefined) headers['Content-Type'] = 'application/json';
    let res;
    try {
      res = await fetch(path, { method, headers, body: body !== undefined ? JSON.stringify(body) : undefined });
    } catch (e) {
      throw new ApiError('network', `Network error: ${e.message}`, 0);
    }
    if (res.status === 401) {
      const entered = await promptApiKey(true);
      if (entered != null) continue; // retry with the new key
    }
    const text = await res.text();
    let data = null;
    if (text) {
      try { data = JSON.parse(text); } catch { data = text; }
    }
    if (!res.ok) {
      const err = (data && typeof data === 'object' && data.error) || {};
      const msg = err.message || (typeof data === 'string' && data) || `${res.status} ${res.statusText}`;
      throw new ApiError(err.code || `http_${res.status}`, msg, res.status);
    }
    return data;
  }
}

const enc = encodeURIComponent;
function bp(path = '') {
  return `/v1/banks/${enc(state.bank)}${path}`;
}
function qs(params) {
  const u = new URLSearchParams();
  for (const [k, v] of Object.entries(params)) if (v !== '' && v != null) u.set(k, v);
  const s = u.toString();
  return s ? `?${s}` : '';
}

// ---------------------------------------------------------------------------
// Toasts, spinners, empty states
// ---------------------------------------------------------------------------

function toast(message, type = 'info', code) {
  const el = h('div', { class: `toast ${type}`, role: type === 'error' ? 'alert' : 'status' },
    h('div', { class: 't-body' }, h('div', null, message), code ? h('div', { class: 't-code' }, code) : null),
    h('button', { type: 'button', title: 'Dismiss', onclick: () => el.remove() }, '✕'));
  $('#toasts').append(el);
  setTimeout(() => el.remove(), type === 'error' ? 8000 : 4000);
}
function toastErr(e) {
  console.warn(e);
  toast(e?.message || String(e), 'error', e?.code);
}
function spinnerBlock(text = 'Loading…') {
  return h('div', { class: 'loading' }, h('span', { class: 'spinner' }), text);
}
function empty(title, hint, ...extra) {
  return h('div', { class: 'empty' }, h('div', { class: 'empty-title' }, title), hint ? h('div', null, hint) : null, ...extra);
}
function errorBlock(e, retry) {
  return h('div', { class: 'errbox' },
    h('strong', null, 'Error: '), e?.message || String(e), e?.code ? h('span', { class: 'mono small' }, ` (${e.code})`) : null,
    retry ? h('div', { style: { marginTop: '8px' } }, h('button', { type: 'button', class: 'small', onclick: retry }, 'Retry')) : null);
}

/** Show a spinner in `el`, run the async builder, then show its nodes (or an error with retry). */
async function mount(el, build) {
  el.replaceChildren(spinnerBlock());
  try {
    const nodes = await build();
    el.replaceChildren(...[].concat(nodes).filter(Boolean));
  } catch (e) {
    el.replaceChildren(errorBlock(e, () => mount(el, build)));
    toastErr(e);
  }
}

/** Disable a button and show a spinner on it while `fn` runs. Errors are toasted. */
async function busy(btn, fn) {
  if (btn.disabled) return undefined;
  const orig = [...btn.childNodes];
  btn.disabled = true;
  btn.prepend(h('span', { class: 'spinner' }));
  try {
    return await fn();
  } catch (e) {
    toastErr(e);
    return undefined;
  } finally {
    btn.disabled = false;
    btn.replaceChildren(...orig);
  }
}

// ---------------------------------------------------------------------------
// Modal dialogs
// ---------------------------------------------------------------------------

/**
 * buttons: [{label, cls, value, onClick}] — onClick may be async; return false to keep the modal open,
 * throw to toast an error and keep it open. Resolves with the button value / onClick result, or null.
 */
function openModal({ title, body, buttons = [], wide = false }) {
  return new Promise((resolve) => {
    let done = false;
    const close = (v) => {
      if (done) return;
      done = true;
      backdrop.remove();
      document.removeEventListener('keydown', onKey, true);
      resolve(v);
    };
    const onKey = (e) => {
      if (e.key === 'Escape') { e.stopPropagation(); close(null); }
    };
    const btnEls = buttons.map((b) => {
      const el = h('button', { type: b.submit ? 'submit' : 'button', class: b.cls || '' }, b.label);
      el.addEventListener('click', async (e) => {
        e.preventDefault();
        if (!b.onClick) return close(b.value ?? null);
        const r = await busy(el, async () => ({ v: await b.onClick() }));
        if (r && r.v !== false) close(r.v ?? b.value ?? true);
      });
      return el;
    });
    const form = h('form', { class: `modal${wide ? ' wide' : ''}`, role: 'dialog', 'aria-modal': 'true' },
      h('div', { class: 'modal-head' }, h('h3', null, title),
        h('button', { type: 'button', class: 'ghost icon', title: 'Close', onclick: () => close(null) }, '✕')),
      body,
      btnEls.length ? h('div', { class: 'modal-actions' }, btnEls) : null);
    form.addEventListener('submit', (e) => {
      e.preventDefault();
      const primary = btnEls.find((b) => b.type === 'submit');
      if (primary) primary.click();
    });
    const backdrop = h('div', { class: 'modal-backdrop' }, form);
    backdrop.addEventListener('mousedown', (e) => { if (e.target === backdrop) close(null); });
    document.addEventListener('keydown', onKey, true);
    document.body.append(backdrop);
    const first = form.querySelector('input, textarea, select');
    (first || btnEls[btnEls.length - 1])?.focus();
  });
}

async function confirmDialog(title, message, okLabel = 'Delete') {
  const r = await openModal({
    title,
    body: h('p', { style: { margin: 0 } }, message),
    buttons: [
      { label: 'Cancel', value: false },
      { label: okLabel, cls: 'danger solid', value: true, submit: true },
    ],
  });
  return r === true;
}

function field(label, input, hint) {
  return h('label', { class: 'field' }, h('span', { class: 'lbl' }, label), input, hint ? h('span', { class: 'hint' }, hint) : null);
}
function checkbox(label, checked = false, attrs = {}) {
  const input = h('input', { type: 'checkbox', checked, ...attrs });
  return { input, el: h('label', { class: 'check' }, input, label) };
}

// ---------------------------------------------------------------------------
// Settings / API key / config / banks
// ---------------------------------------------------------------------------

function promptApiKey(unauthorized = false) {
  if (keyPrompt) return keyPrompt;
  const input = h('input', { type: 'password', placeholder: 'API key', autocomplete: 'off', value: localStorage.getItem(LS_KEY) || '' });
  const show = checkbox('Show key');
  show.input.addEventListener('change', () => { input.type = show.input.checked ? 'text' : 'password'; });
  const body = h('div', null,
    unauthorized ? h('p', { class: 'errbox', style: { marginTop: 0 } }, 'The server requires an API key (401 Unauthorized).') : null,
    field('API key', input, 'Stored in this browser (localStorage) and sent as "Authorization: Bearer <key>".'),
    show.el);
  keyPrompt = openModal({
    title: 'API key',
    body,
    buttons: [
      { label: 'Clear key', cls: 'ghost', onClick: () => { localStorage.removeItem(LS_KEY); return ''; } },
      { label: 'Cancel', value: null },
      {
        label: 'Save', cls: 'primary', submit: true,
        onClick: () => {
          const v = input.value.trim();
          if (v) localStorage.setItem(LS_KEY, v); else localStorage.removeItem(LS_KEY);
          return v;
        },
      },
    ],
  }).then((v) => {
    keyPrompt = null;
    // On a 401, a cancelled dialog or a cleared key means "give up" (avoid re-prompt loops).
    if (unauthorized && !v) return null;
    return v;
  });
  return keyPrompt;
}

async function showSettings() {
  const v = await promptApiKey(false);
  if (v != null) {
    toast(v ? 'API key saved' : 'API key removed', 'ok');
    await loadBanks().catch(toastErr);
    render();
  }
}

async function showConfig() {
  const body = h('div');
  const p = openModal({ title: 'Server configuration', body, wide: true, buttons: [{ label: 'Close', value: null }] });
  mount(body, async () => {
    const cfg = await api('GET', '/v1/config');
    return [h('p', { class: 'muted small', style: { marginTop: 0 } }, 'Effective configuration (secrets masked).'), jsonTree(cfg, 2)];
  });
  await p;
}

async function newBankDialog() {
  const id = h('input', { type: 'text', placeholder: 'e.g. user-42', required: true, pattern: BANK_ID_RE.source.slice(1, -1) });
  const name = h('input', { type: 'text', placeholder: 'Display name (optional)' });
  const bg = h('textarea', { rows: 3, placeholder: 'Background / mission used during reflect (optional)' });
  const created = await openModal({
    title: 'Create bank',
    body: h('div', null, field('Bank id', id, 'Letters, digits and _ . : - (max 128)'), field('Name', name), field('Background', bg)),
    buttons: [
      { label: 'Cancel', value: null },
      {
        label: 'Create', cls: 'primary', submit: true,
        onClick: async () => {
          const v = id.value.trim();
          if (!BANK_ID_RE.test(v)) { toast('Invalid bank id: use 1–128 of A-Z a-z 0-9 _ . : -', 'error'); return false; }
          const body = { id: v };
          if (name.value.trim()) body.name = name.value.trim();
          if (bg.value.trim()) body.background = bg.value.trim();
          return api('POST', '/v1/banks', body);
        },
      },
    ],
  });
  if (created && created.id) {
    toast(`Bank "${created.id}" created`, 'ok');
    await loadBanks(created.id).catch(toastErr);
    location.hash = '#/overview';
    render();
  }
}

async function loadBanks(select) {
  try {
    const data = await api('GET', '/v1/banks');
    state.banks = data?.banks || [];
    state.banksError = null;
  } catch (e) {
    state.banksError = e;
    renderBankSelect();
    throw e;
  }
  if (select) state.bank = select;
  if (!state.banks.some((b) => b.id === state.bank)) state.bank = state.banks[0]?.id || '';
  if (state.bank) localStorage.setItem(LS_BANK, state.bank);
  renderBankSelect();
}

function renderBankSelect() {
  const sel = $('#bank-select');
  if (!state.banks.length) {
    sel.replaceChildren(h('option', { value: '' }, state.banksError ? '(unavailable)' : '(no banks)'));
    sel.disabled = true;
    return;
  }
  sel.disabled = false;
  sel.replaceChildren(...state.banks.map((b) =>
    h('option', { value: b.id, selected: b.id === state.bank }, b.name && b.name !== b.id ? `${b.name} (${b.id})` : b.id)));
}

function selectBank(id) {
  state.bank = id;
  localStorage.setItem(LS_BANK, id);
  state.memFilters = defaultMemFilters();
  state.models = { bank: null, list: null };
  viewCache.clear();
  render();
}

async function checkHealth() {
  const el = $('#health');
  const dot = $('.dot', el);
  const txt = $('.health-text', el);
  try {
    const r = await fetch('/health', { headers: { Accept: 'application/json' } });
    const j = await r.json().catch(() => ({}));
    if (!r.ok) throw new Error(`HTTP ${r.status}`);
    dot.className = 'dot ok';
    txt.textContent = j.version ? `ok · v${j.version}` : (j.status || 'ok');
    el.title = `Server healthy${j.version ? ` (version ${j.version})` : ''}`;
  } catch (e) {
    dot.className = 'dot bad';
    txt.textContent = 'offline';
    el.title = `Health check failed: ${e.message}`;
  }
}

// ---------------------------------------------------------------------------
// Shared renderers: badges, memory cards, JSON tree, markdown
// ---------------------------------------------------------------------------

function kindBadge(kind) {
  return h('span', { class: `badge ${KINDS.includes(kind) ? kind : ''}` }, kind || '?');
}
function eventBadge(ev) {
  return h('span', { class: `badge upper ev-${ev}` }, ev);
}
function confidenceBar(c, wide = false) {
  if (typeof c !== 'number') return null;
  const pct = Math.max(0, Math.min(1, c)) * 100;
  return h('span', { class: 'nowrap', title: `confidence ${c.toFixed(2)}` },
    h('span', { class: `bar warn${wide ? ' wide' : ''}` }, h('span', { style: { width: `${pct}%` } })),
    h('span', { class: 'small muted' }, ` ${Math.round(pct)}%`));
}
function entityChips(names) {
  if (!names || !names.length) return null;
  return h('div', { class: 'chips' }, names.map((n) =>
    h('a', { class: 'chip', href: `#/entities${qs({ q: n })}`, title: 'Search entities', onclick: (e) => e.stopPropagation() }, n)));
}
function tagChips(tags) {
  if (!tags || !tags.length) return null;
  return h('div', { class: 'chips' }, tags.map((t) => h('span', { class: 'chip tag' }, t)));
}

/** A memory card. opts: {onClick, prefix: Node[], extraFoot: Node[], onChange} */
function memCard(m, opts = {}) {
  const click = opts.onClick === undefined ? () => openMemory(m.id, opts.onChange) : opts.onClick;
  const when = m.occurred_start || m.mentioned_at;
  const head = h('div', { class: 'mem-head' },
    opts.prefix || null,
    kindBadge(m.kind),
    when ? dateEl(when) : null,
    m.occurred_end && m.occurred_end !== m.occurred_start ? h('span', null, '→ ', dateEl(m.occurred_end)) : null,
    m.user_id ? h('span', { class: 'chip' }, `user: ${m.user_id}`) : null,
    m.document_id ? h('span', { class: 'chip' }, `doc: ${m.document_id}`) : null,
    m.proof_count > 1 ? h('span', { class: 'chip', title: 'Supporting facts' }, `${m.proof_count} proofs`) : null,
    confidenceBar(m.confidence));
  const foot = (m.entities?.length || m.tags?.length || opts.extraFoot)
    ? h('div', { class: 'mem-foot' }, entityChips(m.entities), tagChips(m.tags), opts.extraFoot || null)
    : null;
  return h('div', {
    class: `mem${click ? ' clickable' : ''}`,
    onclick: click || null,
    tabindex: click ? 0 : null,
    onkeydown: click ? (e) => { if (e.key === 'Enter') click(); } : null,
  }, head, h('div', { class: 'mem-text' }, m.text), foot);
}

function memList(memories, opts = {}) {
  if (!memories || !memories.length) return empty(opts.emptyTitle || 'No memories', opts.emptyHint);
  return h('div', { class: 'mem-list' }, memories.map((m) => memCard(m, opts)));
}

/** Collapsible JSON tree (all values rendered as text). */
function jsonTree(value, openDepth = 2) {
  return h('div', { class: 'json' }, jsonNode(null, value, 0, openDepth));
}
function jsonNode(key, v, depth, openDepth) {
  const keyEl = key != null ? [h('span', { class: 'k' }, JSON.stringify(String(key))), h('span', { class: 'p' }, ': ')] : null;
  if (v !== null && typeof v === 'object') {
    const isArr = Array.isArray(v);
    const entries = isArr ? v.map((x, i) => [i, x]) : Object.entries(v);
    const [o, c] = isArr ? ['[', ']'] : ['{', '}'];
    if (!entries.length) return h('div', null, keyEl, h('span', { class: 'p' }, o + c));
    return h('details', { open: depth < openDepth },
      h('summary', null, keyEl, h('span', { class: 'p' }, `${o} `), h('span', { class: 'z' }, isArr ? `${entries.length} items` : `${entries.length} keys`), h('span', { class: 'p' }, ` ${c}`)),
      h('div', { class: 'jchildren' }, entries.map(([k, x]) => jsonNode(isArr ? null : k, x, depth + 1, openDepth))));
  }
  let cls = 'z';
  let text = String(v);
  if (typeof v === 'string') { cls = 's'; text = JSON.stringify(v); } else if (typeof v === 'number') cls = 'n';
  else if (typeof v === 'boolean') cls = 'b';
  else if (v === null) text = 'null';
  return h('div', null, keyEl, h('span', { class: cls }, text));
}

// --- tiny safe markdown: escape everything first, then add a fixed set of tags ---
function mdInline(s) {
  const codes = [];
  s = s.replace(/`([^`]+)`/g, (_, c) => { codes.push(c); return `\u0000${codes.length - 1}\u0000`; });
  s = s.replace(/\[([^\]]+)\]\(([^)\s]+)\)/g, (_, text, url) => {
    const raw = url.replace(/&amp;/g, '&');
    if (/^(https?:\/\/|mailto:|#|\/(?!\/))/i.test(raw)) return `<a href="${url}" target="_blank" rel="noopener noreferrer">${text}</a>`;
    return text;
  });
  s = s.replace(/\*\*(?=\S)(.+?)\*\*|__(?=\S)(.+?)__/g, (_, a, b) => `<strong>${a ?? b}</strong>`);
  s = s.replace(/\*(?=[^\s*])([^*]+?)\*/g, '<em>$1</em>');
  s = s.replace(/(^|[^\w&#])_(?=[^\s_])([^_]+?)_(?!\w)/g, '$1<em>$2</em>');
  return s.replace(/\u0000(\d+)\u0000/g, (_, i) => `<code>${codes[+i]}</code>`);
}
function renderMarkdown(src) {
  const lines = escapeHtml(String(src || '').replace(/\r\n?/g, '\n')).split('\n');
  const out = [];
  let para = [];
  const flush = () => { if (para.length) { out.push(`<p>${mdInline(para.join(' '))}</p>`); para = []; } };
  const LIST = /^\s*([-*+]|\d+[.)])\s+(.*)$/;
  let i = 0;
  while (i < lines.length) {
    const line = lines[i];
    let m;
    if (/^\s*```/.test(line)) {
      flush();
      const buf = [];
      i++;
      while (i < lines.length && !/^\s*```/.test(lines[i])) buf.push(lines[i++]);
      i++;
      out.push(`<pre><code>${buf.join('\n')}</code></pre>`);
    } else if ((m = /^(#{1,6})\s+(.*?)\s*#*\s*$/.exec(line))) {
      flush();
      const n = m[1].length;
      out.push(`<h${n}>${mdInline(m[2])}</h${n}>`);
      i++;
    } else if (/^\s*([-*_])(\s*\1){2,}\s*$/.test(line)) {
      flush(); out.push('<hr>'); i++;
    } else if (/^&gt;\s?/.test(line)) {
      flush();
      const buf = [];
      while (i < lines.length && /^&gt;\s?/.test(lines[i])) buf.push(lines[i++].replace(/^&gt;\s?/, ''));
      out.push(`<blockquote>${mdInline(buf.join(' '))}</blockquote>`);
    } else if ((m = LIST.exec(line))) {
      flush();
      const ordered = /\d/.test(m[1]);
      const items = [];
      while (i < lines.length && (m = LIST.exec(lines[i])) && /\d/.test(m[1]) === ordered) {
        items.push(m[2]);
        i++;
        while (i < lines.length && /^\s{2,}\S/.test(lines[i]) && !LIST.test(lines[i])) items[items.length - 1] += ` ${lines[i++].trim()}`;
      }
      const tag = ordered ? 'ol' : 'ul';
      out.push(`<${tag}>${items.map((t) => `<li>${mdInline(t)}</li>`).join('')}</${tag}>`);
    } else if (!line.trim()) {
      flush(); i++;
    } else {
      para.push(line.trim()); i++;
    }
  }
  flush();
  return out.join('\n');
}
function mdEl(src) {
  const el = h('div', { class: 'md' });
  el.innerHTML = renderMarkdown(src); // safe: input fully HTML-escaped before markup is added
  return el;
}

function pager({ offset, limit, total, count, onPage }) {
  const from = count ? offset + 1 : 0;
  const to = offset + count;
  const hasNext = total != null ? to < total : count >= limit;
  return h('div', { class: 'pager' },
    h('span', null, total != null ? `${fmtNum(from)}–${fmtNum(to)} of ${fmtNum(total)}` : `${fmtNum(from)}–${fmtNum(to)}`),
    h('button', { type: 'button', class: 'small', disabled: offset <= 0, onclick: () => onPage(Math.max(0, offset - limit)) }, '‹ Prev'),
    h('button', { type: 'button', class: 'small', disabled: !hasNext, onclick: () => onPage(offset + limit) }, 'Next ›'));
}

async function getModels(force = false) {
  if (!force && state.models.bank === state.bank && state.models.list) return state.models.list;
  const r = await api('GET', bp('/mental-models'));
  state.models = { bank: state.bank, list: r.mental_models || [] };
  return state.models.list;
}

// ---------------------------------------------------------------------------
// Memory drawer
// ---------------------------------------------------------------------------

let drawerEl = null;
function closeDrawer() {
  if (drawerEl) { drawerEl.remove(); drawerEl = null; }
}
document.addEventListener('keydown', (e) => {
  if (e.key === 'Escape' && drawerEl && !document.querySelector('.modal-backdrop')) closeDrawer();
});

function openMemory(id, onChange = refreshCurrent) {
  closeDrawer();
  const body = h('div', { class: 'drawer-body' });
  const title = h('h3', null, 'Memory');
  drawerEl = h('div', null,
    h('div', { class: 'drawer-backdrop', onclick: closeDrawer }),
    h('aside', { class: 'drawer', role: 'dialog', 'aria-label': 'Memory detail' },
      h('div', { class: 'drawer-head' }, title, h('button', { type: 'button', class: 'ghost icon', title: 'Close (Esc)', onclick: closeDrawer }, '✕')),
      body));
  document.body.append(drawerEl);
  mount(body, async () => {
    const [m, hist] = await Promise.all([
      api('GET', bp(`/memories/${enc(id)}`)),
      api('GET', bp(`/memories/${enc(id)}/history`)).catch(() => ({ history: [] })),
    ]);
    title.replaceChildren('Memory ', h('span', { class: 'mono faint small' }, shortId(m.id)));
    return memoryDetail(m, hist.history || [], onChange);
  });
}

function memoryDetail(m, history, onChange) {
  const text = h('textarea', { rows: 4, value: m.text });
  const tags = h('input', { type: 'text', value: (m.tags || []).join(', '), placeholder: 'comma, separated' });
  const save = h('button', { type: 'button', class: 'primary', disabled: true }, 'Save changes');
  const dirty = () => {
    save.disabled = text.value.trim() === m.text && splitList(tags.value).join(',') === (m.tags || []).join(',');
  };
  text.addEventListener('input', dirty);
  tags.addEventListener('input', dirty);
  save.addEventListener('click', () => busy(save, async () => {
    const patch = {};
    if (text.value.trim() !== m.text) patch.text = text.value.trim();
    const t = splitList(tags.value);
    if (t.join(',') !== (m.tags || []).join(',')) patch.tags = t;
    if (patch.text === '') { toast('Text cannot be empty', 'error'); return; }
    await api('PATCH', bp(`/memories/${enc(m.id)}`), patch);
    toast('Memory updated', 'ok');
    onChange?.();
    openMemory(m.id, onChange);
  }));
  const del = h('button', { type: 'button', class: 'danger' }, 'Delete memory');
  del.addEventListener('click', async () => {
    if (!(await confirmDialog('Delete memory', `Delete this ${m.kind} memory? This cannot be undone.`))) return;
    await busy(del, async () => {
      await api('DELETE', bp(`/memories/${enc(m.id)}`));
      toast('Memory deleted', 'ok');
      closeDrawer();
      onChange?.();
    });
  });
  const copy = h('button', {
    type: 'button', class: 'ghost small', title: 'Copy id',
    onclick: () => navigator.clipboard?.writeText(m.id).then(() => toast('Id copied', 'ok'), () => toast('Copy failed', 'error')),
  }, 'Copy id');

  const rows = [
    ['id', h('span', { class: 'mono' }, m.id)],
    ['bank', m.bank_id],
    ['kind', kindBadge(m.kind)],
    ['context', m.context],
    ['user_id', m.user_id],
    ['agent_id', m.agent_id],
    ['run_id', m.run_id],
    ['document', m.document_id ? h('a', { href: `#/documents/${enc(m.document_id)}` }, m.document_id) : null],
    ['occurred', m.occurred_start ? h('span', null, dateEl(m.occurred_start), m.occurred_end && m.occurred_end !== m.occurred_start ? [' → ', dateEl(m.occurred_end)] : null) : null],
    ['mentioned_at', dateEl(m.mentioned_at)],
    ['confidence', confidenceBar(m.confidence, true)],
    ['proof_count', m.proof_count],
    ['consolidated', m.consolidated ? 'yes' : 'no'],
    ['created', dateEl(m.created_at)],
    ['updated', dateEl(m.updated_at)],
  ].filter(([, v]) => v != null && v !== '');

  return [
    h('section', null,
      h('div', { class: 'row', style: { marginBottom: '8px' } }, kindBadge(m.kind), m.consolidated ? h('span', { class: 'badge fresh' }, 'consolidated') : null, h('span', { class: 'grow' }), copy),
      field('Text', text),
      field('Tags', tags),
      h('div', { class: 'row end' }, save)),
    h('section', null, h('h4', null, 'Details'), h('dl', { class: 'kv' }, rows.map(([k, v]) => [h('dt', null, k), h('dd', null, v)]))),
    m.entities?.length ? h('section', null, h('h4', null, 'Entities'), entityChips(m.entities)) : null,
    m.evidence?.length ? h('section', null, h('h4', null, `Evidence (${m.evidence.length})`),
      h('div', { class: 'mem-list' }, m.evidence.map((ev) => h('div', {
        class: 'mem clickable', title: 'Open source memory', onclick: () => openMemory(ev.memory_id, onChange),
      }, h('div', { class: 'mem-text' }, `“${ev.quote}”`), h('div', { class: 'mem-head', style: { marginTop: '4px', marginBottom: 0 } }, 'from ', h('span', { class: 'mono' }, shortId(ev.memory_id))))))) : null,
    h('section', null, h('h4', null, `History (${history.length})`), historyTimeline(history)),
    Object.keys(m.metadata || {}).length ? h('section', null, h('h4', null, 'Metadata'), jsonTree(m.metadata)) : null,
    h('section', null, h('details', { class: 'collapsible' }, h('summary', null, 'Raw JSON'), jsonTree(m, 1))),
    h('section', { class: 'row end' }, del),
  ];
}

function historyTimeline(history) {
  if (!history.length) return h('div', { class: 'muted small' }, 'No history recorded.');
  const sorted = [...history].sort((a, b) => String(a.created_at).localeCompare(String(b.created_at)));
  return h('ul', { class: 'timeline' }, sorted.map((ev) => h('li', null,
    h('div', { class: 'row small muted', style: { gap: '6px' } }, eventBadge(ev.action), dateEl(ev.created_at), ev.actor ? h('span', null, `by ${ev.actor}`) : null),
    ev.old_text && ev.old_text !== ev.new_text ? h('div', { class: 'diff-old' }, ev.old_text) : null,
    ev.new_text ? h('div', { class: ev.action === 'ADD' ? '' : 'diff-new', style: { whiteSpace: 'pre-wrap' } }, ev.new_text) : null)));
}

// ---------------------------------------------------------------------------
// Views
// ---------------------------------------------------------------------------

// ---- Overview --------------------------------------------------------------

function viewOverview(el) {
  mount(el, async () => {
    const { bank, stats } = await api('GET', bp());
    const statsBox = h('div');
    renderStats(statsBox, stats);

    // Edit form
    const name = h('input', { type: 'text', value: bank.name || '' });
    const bg = h('textarea', { rows: 5, value: bank.background || '', placeholder: 'Mission / persona / background used as context in reflect' });
    const disp = { ...{ skepticism: 3, literalism: 3, empathy: 3 }, ...(bank.disposition || {}) };
    const sliders = [
      ['skepticism', 'Skepticism', 'doubts uncorroborated claims'],
      ['literalism', 'Literalism', 'literal vs. reading intent'],
      ['empathy', 'Empathy', 'weighs feelings & perspective'],
    ].map(([key, label, hint]) => {
      const val = h('span', { class: 'val' }, disp[key]);
      const input = h('input', { type: 'range', min: 1, max: 5, step: 1, value: disp[key], 'aria-label': label });
      input.addEventListener('input', () => { val.textContent = input.value; });
      return { key, input, el: h('div', { class: 'slider' }, h('span', { class: 'lbl' }, label, h('small', null, hint)), input, val) };
    });
    const save = h('button', { type: 'button', class: 'primary' }, 'Save');
    save.addEventListener('click', () => busy(save, async () => {
      const body = { name: name.value.trim() || bank.id, background: bg.value, disposition: {} };
      for (const s of sliders) body.disposition[s.key] = Number(s.input.value);
      const updated = await api('PATCH', bp(), body);
      const i = state.banks.findIndex((b) => b.id === updated.id);
      if (i >= 0) state.banks[i] = updated;
      renderBankSelect();
      title.textContent = updated.name || updated.id;
      toast('Bank updated', 'ok');
    }));

    // Maintenance
    const reportBox = h('div');
    const consolidate = h('button', { type: 'button', class: 'primary' }, 'Run consolidation');
    consolidate.addEventListener('click', () => busy(consolidate, async () => {
      const r = await api('POST', bp('/consolidate'));
      reportBox.replaceChildren(h('h4', { style: { marginTop: '14px' } }, 'Consolidation report'),
        h('div', { class: 'stats' }, [['processed', r.processed], ['created', r.created], ['updated', r.updated], ['unchanged', r.unchanged]]
          .map(([k, v]) => h('div', { class: 'stat' }, h('div', { class: 'num' }, fmtNum(v)), h('div', { class: 'lbl' }, k)))));
      toast(`Consolidation done: ${r.processed} processed, ${r.created} created, ${r.updated} updated`, 'ok');
      const fresh = await api('GET', bp());
      renderStats(statsBox, fresh.stats);
    }));
    const tick = h('button', { type: 'button', title: 'One background worker tick over all banks' }, 'Run background tick');
    tick.addEventListener('click', () => busy(tick, async () => {
      const r = await api('POST', '/v1/background/run');
      reportBox.replaceChildren(h('h4', { style: { marginTop: '14px' } }, 'Background report'), jsonTree(r, 2));
      toast('Background tick done', 'ok');
      const fresh = await api('GET', bp());
      renderStats(statsBox, fresh.stats);
    }));
    const del = h('button', { type: 'button', class: 'danger' }, 'Delete bank…');
    del.addEventListener('click', async () => {
      const ok = await confirmDialog('Delete bank',
        `Delete bank "${bank.id}" and ALL of its memories, entities, documents and mental models? This cannot be undone.`, 'Delete bank');
      if (!ok) return;
      await busy(del, async () => {
        await api('DELETE', bp());
        toast(`Bank "${bank.id}" deleted`, 'ok');
        viewCache.clear();
        await loadBanks();
        render();
      });
    });

    const title = h('h2', null, bank.name || bank.id);
    return [
      h('div', { class: 'page-head' }, title, h('span', { class: 'mono muted' }, bank.id), h('span', { class: 'spacer' }),
        h('span', { class: 'small muted' }, 'created ', dateEl(bank.created_at), ' · updated ', dateEl(bank.updated_at))),
      h('div', { class: 'card' }, h('div', { class: 'card-head' }, h('h3', null, 'Statistics')), statsBox),
      h('div', { class: 'grid-2' },
        h('div', { class: 'card' }, h('h3', null, 'Profile'),
          field('Name', name), field('Background', bg),
          h('h4', { style: { marginTop: '6px' } }, 'Disposition'), sliders.map((s) => s.el),
          h('div', { class: 'row end' }, save)),
        h('div', { class: 'card' }, h('h3', null, 'Maintenance'),
          h('p', { class: 'muted small', style: { marginTop: 0 } }, 'Consolidation merges unconsolidated world/experience facts into observations with evidence.'),
          h('div', { class: 'row' }, consolidate, tick),
          reportBox,
          h('hr'),
          h('h4', null, 'Danger zone'),
          h('p', { class: 'muted small' }, 'Deleting a bank removes everything stored in it.'),
          del)),
    ];
  });
}

function renderStats(box, stats) {
  const byKind = stats.memories_by_kind || {};
  const total = stats.total_memories || 0;
  const cells = [
    ['Memories', stats.total_memories], ['Entities', stats.entities], ['Documents', stats.documents],
    ['Links', stats.links], ['Mental models', stats.mental_models], ['Unconsolidated', stats.unconsolidated],
  ];
  const kinds = [...new Set([...KINDS, ...Object.keys(byKind)])];
  box.replaceChildren(
    h('div', { class: 'stats' }, cells.map(([k, v]) => h('div', { class: 'stat' }, h('div', { class: 'num' }, fmtNum(v ?? 0)), h('div', { class: 'lbl' }, k)))),
    h('div', { class: 'kindbar', title: 'Memories by kind' },
      kinds.map((k) => (byKind[k] ? h('span', { class: `kc-${k}`, style: { width: `${(byKind[k] / Math.max(1, total)) * 100}%`, background: KINDS.includes(k) ? null : 'var(--faint)' }, title: `${k}: ${byKind[k]}` }) : null))),
    h('div', { class: 'legend' }, kinds.map((k) => h('span', null, h('i', { class: `kc-${k}` }), `${k} `, h('strong', null, fmtNum(byKind[k] || 0))))));
}

// ---- Retain ----------------------------------------------------------------

function viewRetain(el) {
  const content = h('textarea', { rows: 8, required: true, placeholder: 'Alice joined Acme as CTO last Monday. She prefers Rust.' });
  const context = h('input', { type: 'text', placeholder: 'e.g. onboarding call' });
  const ts = h('input', { type: 'datetime-local' });
  const doc = h('input', { type: 'text', placeholder: 'stable source id' });
  const user = h('input', { type: 'text', placeholder: 'u1' });
  const tags = h('input', { type: 'text', placeholder: 'comma, separated' });
  const infer = checkbox('Infer facts with the LLM', true);
  const kind = h('select', null, KINDS.map((k) => h('option', { value: k }, k)));
  const kindField = field('Kind (verbatim mode)', kind);
  kindField.classList.add('hidden');
  infer.input.addEventListener('change', () => kindField.classList.toggle('hidden', infer.input.checked));
  const redaction = h('select', null, h('option', { value: '' }, 'server default'), ['off', 'redact', 'block'].map((r) => h('option', { value: r }, r)));
  const submit = h('button', { type: 'submit', class: 'primary' }, 'Retain');
  const out = h('div', null, empty('Nothing retained yet', 'Submit content to see the extracted memories.'));

  const form = h('form', { class: 'card' },
    h('h3', null, 'Retain'),
    field('Content', content),
    h('div', { class: 'inline-fields' },
      field('Context', context), field('Timestamp', ts, 'local time → sent as UTC'),
      field('Document id', doc), field('User id', user)),
    field('Tags', tags),
    h('div', { class: 'row', style: { marginBottom: '10px' } }, infer.el),
    h('div', { class: 'inline-fields' }, kindField, field('Redaction', redaction)),
    h('div', { class: 'row end' }, submit));
  form.addEventListener('submit', (e) => {
    e.preventDefault();
    const text = content.value.trim();
    if (!text) { toast('Content is required', 'error'); return; }
    const body = { content: text, tags: splitList(tags.value), infer: infer.input.checked };
    if (context.value.trim()) body.context = context.value.trim();
    const t = localToRfc3339(ts.value);
    if (t) body.timestamp = t;
    if (doc.value.trim()) body.document_id = doc.value.trim();
    if (user.value.trim()) body.user_id = user.value.trim();
    if (!infer.input.checked) body.kind = kind.value;
    if (redaction.value) body.redaction = redaction.value;
    busy(submit, async () => {
      out.replaceChildren(spinnerBlock('Retaining…'));
      try {
        const r = await api('POST', bp('/retain'), body);
        out.replaceChildren(...retainResult(r).filter(Boolean));
        state.models.list = null;
        toast(`Retained: ${plural(r.memories?.length || 0, 'memory', 'memories')}`, 'ok');
      } catch (err) {
        out.replaceChildren(errorBlock(err));
        throw err;
      }
    });
  });
  content.addEventListener('keydown', (e) => { if (e.key === 'Enter' && (e.ctrlKey || e.metaKey)) form.requestSubmit(); });

  el.append(h('div', { class: 'grid-side' }, form, h('div', { class: 'card' }, h('h3', null, 'Result'), out)));
}

function retainResult(r) {
  const mems = r.memories || [];
  const counts = {};
  for (const m of mems) counts[m.event] = (counts[m.event] || 0) + 1;
  return [
    h('div', { class: 'row small muted', style: { marginBottom: '10px' } },
      h('span', null, 'bank ', h('strong', null, r.bank_id)),
      r.document_id ? h('span', null, '· document ', h('a', { href: `#/documents/${enc(r.document_id)}` }, r.document_id)) : null,
      Object.entries(counts).map(([ev, n]) => h('span', null, eventBadge(ev), ` ${n}`))),
    r.redactions?.length ? h('div', { style: { marginBottom: '10px' } }, h('h4', null, 'Redactions'),
      h('div', { class: 'chips' }, r.redactions.map((x) => h('span', { class: 'chip warn' }, `${x.kind} × ${x.count}`)))) : null,
    r.entities?.length ? h('div', { style: { marginBottom: '10px' } }, h('h4', null, 'Entities touched'), entityChips(r.entities)) : null,
    h('h4', null, `Memories (${mems.length})`),
    mems.length ? h('div', { class: 'mem-list' }, mems.map((m) => {
      const canOpen = m.event !== 'DELETE';
      return h('div', { class: `mem${canOpen ? ' clickable' : ''}`, onclick: canOpen ? () => openMemory(m.id, () => {}) : null },
        h('div', { class: 'mem-head' }, eventBadge(m.event), kindBadge(m.kind),
          m.occurred_start ? dateEl(m.occurred_start) : null,
          m.occurred_end && m.occurred_end !== m.occurred_start ? h('span', null, '→ ', dateEl(m.occurred_end)) : null,
          h('span', { class: 'mono faint' }, shortId(m.id))),
        m.previous_text ? h('div', { class: 'mem-prev' }, m.previous_text) : null,
        h('div', { class: 'mem-text' }, m.text),
        m.entities?.length ? h('div', { class: 'mem-foot' }, entityChips(m.entities)) : null);
    })) : empty('No memories extracted'),
  ];
}

// ---- Recall ----------------------------------------------------------------

function viewRecall(el) {
  const query = h('input', { type: 'search', placeholder: 'What did Alice do last week?', required: true });
  const topK = h('input', { type: 'number', min: 1, max: 1000, value: 10 });
  const maxTokens = h('input', { type: 'number', min: 1, placeholder: 'default' });
  const budget = h('select', null, h('option', { value: '' }, 'default'), ['low', 'mid', 'high'].map((b) => h('option', { value: b }, b)));
  const user = h('input', { type: 'text', placeholder: 'any' });
  const tags = h('input', { type: 'text', placeholder: 'any' });
  const refTime = h('input', { type: 'datetime-local' });
  const kinds = KINDS.map((k) => ({ k, ...checkbox(k, true) }));
  const strats = STRATEGIES.map((s) => ({ s, ...checkbox(s, true) }));
  const rerank = checkbox('Rerank', true);
  const incEnt = checkbox('Include entities', true);
  const trace = checkbox('Trace', false);
  const submit = h('button', { type: 'submit', class: 'primary' }, 'Recall');
  const out = h('div', null, empty('No query yet', 'Run a query to see fused results from all strategies.'));

  const form = h('form', { class: 'card' },
    h('h3', null, 'Recall'),
    field('Query', query),
    h('div', { class: 'inline-fields' },
      field('top_k', topK), field('max_tokens', maxTokens), field('Budget', budget),
      field('User id', user), field('Tags (any of)', tags), field('Reference time', refTime)),
    h('h4', null, 'Kinds'), h('div', { class: 'checks', style: { marginBottom: '10px' } }, kinds.map((x) => x.el)),
    h('h4', null, 'Strategies'), h('div', { class: 'checks', style: { marginBottom: '10px' } }, strats.map((x) => x.el)),
    h('h4', null, 'Options'), h('div', { class: 'checks', style: { marginBottom: '12px' } }, rerank.el, incEnt.el, trace.el),
    h('div', { class: 'row end' }, submit));

  form.addEventListener('submit', (e) => {
    e.preventDefault();
    const q = query.value.trim();
    if (!q) { toast('Query is required', 'error'); return; }
    const selKinds = kinds.filter((x) => x.input.checked).map((x) => x.k);
    const selStrats = strats.filter((x) => x.input.checked).map((x) => x.s);
    if (!selKinds.length) { toast('Select at least one kind', 'error'); return; }
    if (!selStrats.length) { toast('Select at least one strategy', 'error'); return; }
    const body = { query: q, rerank: rerank.input.checked, include_entities: incEnt.input.checked, trace: trace.input.checked, filter: {} };
    if (topK.value) body.top_k = Number(topK.value);
    if (maxTokens.value) body.max_tokens = Number(maxTokens.value);
    if (budget.value) body.budget = budget.value;
    if (selKinds.length < KINDS.length) body.kinds = selKinds;
    if (selStrats.length < STRATEGIES.length) body.strategies = selStrats;
    if (user.value.trim()) body.filter.user_id = user.value.trim();
    if (splitList(tags.value).length) body.filter.tags = splitList(tags.value);
    const rt = localToRfc3339(refTime.value);
    if (rt) body.reference_time = rt;
    busy(submit, async () => {
      out.replaceChildren(spinnerBlock('Recalling…'));
      const t0 = performance.now();
      try {
        const r = await api('POST', bp('/recall'), body);
        out.replaceChildren(...recallResult(r, performance.now() - t0).filter(Boolean));
      } catch (err) {
        out.replaceChildren(errorBlock(err));
        throw err;
      }
    });
  });

  el.append(h('div', { class: 'grid-side' }, form, h('div', { class: 'card' }, h('h3', null, 'Results'), out)));
}

function recallResult(r, ms) {
  const results = r.results || [];
  const maxScore = Math.max(1e-9, ...results.map((x) => Math.abs(x.score || 0)));
  const tr = r.time_range;
  return [
    h('div', { class: 'row small muted', style: { marginBottom: '10px' } },
      h('span', null, h('strong', null, plural(results.length, 'result'))),
      h('span', null, `· ${fmtNum(r.total_tokens)} tokens`),
      h('span', null, `· ${Math.round(ms)} ms`)),
    tr && (tr.start || tr.end || tr.expression) ? h('div', { class: 'row small', style: { marginBottom: '10px' } },
      h('span', { class: 'badge strategy' }, 'time range'),
      tr.expression ? h('strong', null, `“${tr.expression}”`) : null,
      h('span', { class: 'muted' }, tr.start ? dateEl(tr.start) : '−∞', ' → ', tr.end ? dateEl(tr.end) : '+∞')) : null,
    r.entities?.length ? h('div', { style: { marginBottom: '12px' } }, h('h4', null, 'Entities'),
      h('div', { class: 'chips' }, r.entities.map((e) => h('a', { class: 'chip', href: `#/entities/${enc(e.id)}` },
        h('span', { class: 'dot', style: { background: typeColor(e.entity_type) } }), e.name, h('span', { class: 'count' }, ` ${e.entity_type} · ${e.mention_count}`))))) : null,
    results.length ? h('div', { class: 'mem-list' }, results.map((hit, i) => memCard(hit.memory, {
      onChange: () => {},
      prefix: [h('span', { class: 'rank' }, `#${i + 1}`),
        h('span', { class: 'nowrap', title: `score ${hit.score}` }, h('span', { class: 'bar' }, h('span', { style: { width: `${(Math.abs(hit.score || 0) / maxScore) * 100}%` } })), ' ', h('span', { class: 'score' }, fmtScore(hit.score)))],
      extraFoot: (hit.sources || []).map((s) => h('span', { class: 'badge strategy', title: `raw score ${s.score}` }, `${s.strategy} #${s.rank}`)),
    }))) : empty('No results', 'Try a different query, more kinds or strategies, or a higher budget.'),
    r.trace != null ? h('details', { class: 'collapsible', style: { marginTop: '14px' } }, h('summary', null, 'Trace (raw JSON)'), jsonTree(r.trace, 2)) : null,
  ];
}

// ---- Reflect ---------------------------------------------------------------

function viewReflect(el) {
  const log = h('div', { class: 'chat-log' });
  const input = h('textarea', { placeholder: 'Ask something… (Enter to send, Shift+Enter for a newline)', rows: 1 });
  const context = h('input', { type: 'text', placeholder: 'Extra context for this question (optional)' });
  const budget = h('select', { title: 'Budget' }, h('option', { value: '' }, 'budget: default'), ['low', 'mid', 'high'].map((b) => h('option', { value: b }, `budget: ${b}`)));
  const user = h('input', { type: 'text', placeholder: 'user id filter', style: { width: '150px' } });
  const save = checkbox('Save opinions', true);
  const send = h('button', { type: 'submit', class: 'primary' }, 'Send');
  const clear = h('button', { type: 'button', class: 'ghost small', onclick: () => { log.replaceChildren(intro()); } }, 'Clear conversation');
  const intro = () => empty('Reflect', 'Ask a question; engram searches its memories, forms opinions and answers with citations.');
  log.append(intro());

  const form = h('form', { class: 'chat-input' }, input, send);
  input.addEventListener('keydown', (e) => {
    if (e.key === 'Enter' && !e.shiftKey && !e.isComposing) { e.preventDefault(); form.requestSubmit(); }
  });
  input.addEventListener('input', () => { input.style.height = 'auto'; input.style.height = `${Math.min(160, input.scrollHeight + 2)}px`; });
  form.addEventListener('submit', async (e) => {
    e.preventDefault();
    const q = input.value.trim();
    if (!q || send.disabled) return;
    if (log.querySelector('.empty')) log.replaceChildren();
    log.append(h('div', { class: 'msg user' }, h('div', { class: 'bubble' }, q)));
    const pending = h('div', { class: 'msg assistant' }, h('div', { class: 'bubble' }, h('div', { class: 'row muted' }, h('span', { class: 'spinner' }), 'Thinking…')));
    log.append(pending);
    log.scrollTop = log.scrollHeight;
    input.value = '';
    input.style.height = '';
    const body = { query: q, save_opinions: save.input.checked, filter: {} };
    if (context.value.trim()) body.context = context.value.trim();
    if (budget.value) body.budget = budget.value;
    if (user.value.trim()) body.filter.user_id = user.value.trim();
    await busy(send, async () => {
      try {
        const r = await api('POST', bp('/reflect'), body);
        pending.replaceWith(await reflectAnswer(r));
      } catch (err) {
        pending.replaceWith(h('div', { class: 'msg assistant error' }, h('div', { class: 'bubble' }, `Error: ${err.message}`)));
        throw err;
      }
    });
    log.scrollTop = log.scrollHeight;
    input.focus();
  });

  el.append(h('div', { class: 'card chat' },
    h('div', { class: 'card-head' }, h('h3', null, 'Reflect'), h('span', { class: 'spacer' }), clear),
    h('div', { class: 'chat-opts' }, context, user, budget, save.el),
    log, form));
}

async function reflectAnswer(r) {
  let modelNames = {};
  if (r.mental_models?.length) {
    try { for (const m of await getModels()) modelNames[m.id] = m.name; } catch { modelNames = {}; }
  }
  const sources = r.sources || [];
  const opinions = r.opinions || [];
  const meta = h('div', { class: 'msg-meta' },
    sources.length ? h('details', { class: 'collapsible' }, h('summary', null, `Sources (${sources.length})`), memList(sources, { onChange: () => {} })) : null,
    opinions.length ? h('details', { class: 'collapsible', open: true }, h('summary', null, `Opinions formed (${opinions.length})`),
      h('div', { class: 'mem-list' }, opinions.map((o) => h('div', { class: 'mem clickable', onclick: () => openMemory(o.id, () => {}) },
        h('div', { class: 'mem-head' }, kindBadge(o.kind || 'opinion'), confidenceBar(o.confidence, true)),
        h('div', { class: 'mem-text' }, o.text))))) : null,
    r.queries?.length ? h('div', { class: 'row small muted' }, 'Queries:', h('div', { class: 'chips' }, r.queries.map((q) => h('span', { class: 'chip' }, q)))) : null,
    r.mental_models?.length ? h('div', { class: 'row small muted' }, 'Mental models:', h('div', { class: 'chips' }, r.mental_models.map((id) =>
      h('a', { class: 'chip', href: `#/models/${enc(id)}` }, modelNames[id] || shortId(id))))) : null,
    r.structured != null ? h('details', { class: 'collapsible' }, h('summary', null, 'Structured output'), jsonTree(r.structured)) : null);
  return h('div', { class: 'msg assistant' }, h('div', { class: 'bubble' }, mdEl(r.answer || '(empty answer)')), meta);
}

// ---- Memories --------------------------------------------------------------

function viewMemories(el) {
  const f = state.memFilters;
  const kind = h('select', null, h('option', { value: '' }, 'all kinds'), KINDS.map((k) => h('option', { value: k, selected: f.kind === k }, k)));
  const user = h('input', { type: 'text', value: f.user_id, placeholder: 'any' });
  const tag = h('input', { type: 'text', value: f.tag, placeholder: 'any' });
  const doc = h('input', { type: 'text', value: f.document_id, placeholder: 'any' });
  const q = h('input', { type: 'search', value: f.q, placeholder: 'keyword search…' });
  const limit = h('select', null, [25, 50, 100, 200].map((n) => h('option', { value: n, selected: f.limit === n }, `${n} / page`)));
  const apply = h('button', { type: 'submit', class: 'primary' }, 'Apply');
  const reset = h('button', { type: 'button', class: 'ghost' }, 'Reset');
  const box = h('div');

  const read = () => Object.assign(f, {
    kind: kind.value, user_id: user.value.trim(), tag: tag.value.trim(), document_id: doc.value.trim(), q: q.value.trim(), limit: Number(limit.value), offset: 0,
  });
  const load = () => mount(box, async () => {
    const r = await api('GET', bp(`/memories${qs({ kind: f.kind, user_id: f.user_id, tag: f.tag, document_id: f.document_id, q: f.q, limit: f.limit, offset: f.offset })}`));
    const mems = r.memories || [];
    if (!mems.length) {
      return f.offset > 0
        ? [empty('No more memories'), pager({ ...f, total: r.total, count: 0, onPage: (o) => { f.offset = o; load(); } })]
        : empty('No memories found', 'Adjust the filters, or retain some content first.');
    }
    return [
      h('div', { class: 'table-wrap' }, h('table', { class: 'tbl' },
        h('thead', null, h('tr', null, ['Kind', 'Text', 'Entities', 'Tags', 'User', 'Date'].map((c) => h('th', null, c)))),
        h('tbody', null, mems.map((m) => h('tr', { class: 'clickable', onclick: () => openMemory(m.id, load) },
          h('td', null, kindBadge(m.kind)),
          h('td', { class: 'text' }, h('div', { class: 'clamp' }, m.text)),
          h('td', null, m.entities?.length ? h('div', { class: 'chips' }, m.entities.slice(0, 4).map((n) => h('span', { class: 'chip' }, n)), m.entities.length > 4 ? h('span', { class: 'faint small' }, `+${m.entities.length - 4}`) : null) : null),
          h('td', null, tagChips(m.tags)),
          h('td', { class: 'small' }, m.user_id || ''),
          h('td', { class: 'small nowrap' }, dateEl(m.occurred_start || m.mentioned_at, false))))))),
      pager({ offset: f.offset, limit: f.limit, total: r.total, count: mems.length, onPage: (o) => { f.offset = o; load(); } }),
    ];
  });

  const form = h('form', { class: 'filters' },
    field('Kind', kind), field('User id', user), field('Tag', tag), field('Document', doc),
    h('label', { class: 'field wide' }, h('span', { class: 'lbl' }, 'Search'), q),
    field('Page size', limit), h('div', { class: 'row', style: { flexWrap: 'nowrap' } }, apply, reset));
  form.addEventListener('submit', (e) => { e.preventDefault(); read(); load(); });
  kind.addEventListener('change', () => { read(); load(); });
  limit.addEventListener('change', () => { read(); load(); });
  reset.addEventListener('click', () => {
    state.memFilters = defaultMemFilters();
    el.replaceChildren();
    viewMemories(el);
  });

  el.append(h('div', { class: 'page-head' }, h('h2', null, 'Memories')), h('div', { class: 'card' }, form, box));
  load();
}

// ---- Entities --------------------------------------------------------------

const TYPE_COLORS = { person: '#6366f1', organization: '#0ea5e9', place: '#22c55e', product: '#f59e0b', event: '#ef4444', concept: '#a855f7', other: '#64748b' };
const EXTRA_COLORS = ['#14b8a6', '#ec4899', '#84cc16', '#f97316', '#06b6d4', '#8b5cf6'];
function typeColor(t) {
  t = String(t || 'other').toLowerCase();
  if (TYPE_COLORS[t]) return TYPE_COLORS[t];
  let x = 0;
  for (const c of t) x = (x * 31 + c.charCodeAt(0)) >>> 0;
  return EXTRA_COLORS[x % EXTRA_COLORS.length];
}
function typeBadge(t) {
  return h('span', { class: 'badge', style: { background: 'transparent', border: `1px solid ${typeColor(t)}`, color: typeColor(t) } }, t || 'other');
}

function entitySubtabs(active) {
  return h('div', { class: 'subtabs' },
    h('a', { href: '#/entities', class: active === 'list' ? 'active' : '' }, 'List'),
    h('a', { href: '#/entities/graph', class: active === 'graph' ? 'active' : '' }, 'Graph'));
}

function viewEntities(el, route) {
  const sub = route.args[0];
  if (sub === 'graph') return viewGraph(el);
  if (sub) return viewEntity(el, sub);

  const LIMIT = 50;
  let offset = 0;
  const q = h('input', { type: 'search', placeholder: 'Search entities…', value: route.query.get('q') || '' });
  const box = h('div');
  const load = () => mount(box, async () => {
    const r = await api('GET', bp(`/entities${qs({ q: q.value.trim(), limit: LIMIT, offset })}`));
    const ents = r.entities || [];
    if (!ents.length) return offset ? [empty('No more entities'), pager({ offset, limit: LIMIT, count: 0, onPage: (o) => { offset = o; load(); } })] : empty('No entities found', q.value ? 'Try another search.' : 'Entities are extracted when content is retained.');
    return [
      h('div', { class: 'table-wrap' }, h('table', { class: 'tbl' },
        h('thead', null, h('tr', null, ['Name', 'Type', 'Mentions', 'Aliases', 'First seen', 'Last seen'].map((c) => h('th', null, c)))),
        h('tbody', null, ents.map((e) => h('tr', { class: 'clickable', onclick: () => { location.hash = `#/entities/${enc(e.id)}`; } },
          h('td', null, h('strong', null, e.name)),
          h('td', null, typeBadge(e.entity_type)),
          h('td', { class: 'right' }, fmtNum(e.mention_count)),
          h('td', { class: 'small muted' }, (e.aliases || []).join(', ')),
          h('td', { class: 'small nowrap' }, dateEl(e.first_seen, false)),
          h('td', { class: 'small nowrap' }, dateEl(e.last_seen, false))))))),
      pager({ offset, limit: LIMIT, count: ents.length, onPage: (o) => { offset = o; load(); } }),
    ];
  });
  const search = debounce(() => { offset = 0; load(); }, 300);
  q.addEventListener('input', search);
  el.append(
    h('div', { class: 'page-head' }, h('h2', null, 'Entities'), entitySubtabs('list'), h('span', { class: 'spacer' }), h('div', { style: { width: '320px' } }, q)),
    h('div', { class: 'card' }, box));
  load();
  return undefined;
}

function viewEntity(el, id) {
  mount(el, async () => {
    const d = await api('GET', bp(`/entities/${enc(id)}`));
    const e = d.entity;
    const related = [...(d.related || [])].sort((a, b) => b.count - a.count);
    return [
      h('a', { class: 'back', href: '#/entities' }, '‹ All entities'),
      h('div', { class: 'page-head' }, h('h2', null, e.name), typeBadge(e.entity_type), h('span', { class: 'spacer' }),
        h('a', { href: '#/entities/graph' }, 'Open graph ›')),
      h('div', { class: 'grid-side' },
        h('div', null,
          h('div', { class: 'card' }, h('h3', null, 'Details'),
            h('dl', { class: 'kv' },
              h('dt', null, 'id'), h('dd', { class: 'mono small' }, e.id),
              h('dt', null, 'mentions'), h('dd', null, fmtNum(e.mention_count)),
              h('dt', null, 'aliases'), h('dd', null, e.aliases?.length ? e.aliases.join(', ') : h('span', { class: 'faint' }, 'none')),
              h('dt', null, 'first seen'), h('dd', null, dateEl(e.first_seen)),
              h('dt', null, 'last seen'), h('dd', null, dateEl(e.last_seen))),
            Object.keys(e.metadata || {}).length ? [h('h4', { style: { marginTop: '12px' } }, 'Metadata'), jsonTree(e.metadata)] : null),
          h('div', { class: 'card' }, h('h3', null, `Related entities (${related.length})`),
            related.length ? h('div', { class: 'chips' }, related.map((r) => h('a', { class: 'chip', href: `#/entities/${enc(r.entity.id)}`, title: `${r.count} shared memories` },
              h('span', { class: 'dot', style: { background: typeColor(r.entity.entity_type) } }), r.entity.name, h('span', { class: 'count' }, ` ×${r.count}`)))) : h('div', { class: 'muted small' }, 'No co-occurring entities.'))),
        h('div', { class: 'card' }, h('h3', null, `Memories (${(d.memories || []).length})`), memList(d.memories, { onChange: () => viewEntityRefresh(el, id) }))),
    ];
  });
}
function viewEntityRefresh(el, id) {
  if (el.isConnected) viewEntity(el, id);
}

function viewGraph(el) {
  const limit = h('select', null, [50, 100, 200, 500].map((n) => h('option', { value: n, selected: n === 100 }, `${n} nodes`)));
  const box = h('div');
  let graph = null;
  const resetBtn = h('button', { type: 'button', class: 'small', onclick: () => graph?.reset() }, 'Reset view');
  const load = () => mount(box, async () => {
    const g = await api('GET', bp(`/graph${qs({ limit: limit.value })}`));
    if (!g.nodes?.length) { graph = null; return empty('No entities yet', 'The co-occurrence graph appears once entities are extracted.'); }
    const types = [...new Set(g.nodes.map((n) => n.entity_type || 'other'))].sort();
    const wrap = h('div', { class: 'graph-wrap' });
    graph = forceGraph(wrap, g, (node) => { location.hash = `#/entities/${enc(node.id)}`; });
    return [
      h('div', { class: 'row', style: { marginBottom: '10px' } },
        h('div', { class: 'legend' }, types.map((t) => h('span', null, h('i', { style: { background: typeColor(t) } }), t))),
        h('span', { class: 'grow' }),
        h('span', { class: 'small muted' }, `${g.nodes.length} nodes · ${g.edges?.length || 0} edges · drag to move, scroll to zoom, click to open`)),
      wrap,
    ];
  });
  limit.addEventListener('change', load);
  el.append(
    h('div', { class: 'page-head' }, h('h2', null, 'Entity graph'), entitySubtabs('graph'), h('span', { class: 'spacer' }), limit, resetBtn),
    h('div', { class: 'card' }, box));
  load();
}

/** Small hand-written force-directed graph on <canvas>. */
function forceGraph(wrap, data, onPick) {
  const canvas = h('canvas', { 'aria-label': 'Entity co-occurrence graph', role: 'img' });
  const tip = h('div', { class: 'graph-tip hidden' });
  wrap.append(canvas, tip);
  const ctx = canvas.getContext('2d');
  const maxCount = Math.max(1, ...data.nodes.map((n) => n.count || 1));
  const nodes = data.nodes.map((n, i) => {
    const a = i * 2.399963; // golden angle spiral start
    const rr = 18 * Math.sqrt(i + 1);
    return { ...n, x: Math.cos(a) * rr, y: Math.sin(a) * rr, vx: 0, vy: 0, r: 5 + 16 * Math.sqrt((n.count || 1) / maxCount), fixed: false };
  });
  const N = nodes.length;
  const byId = new Map(nodes.map((n) => [n.id, n]));
  const edges = (data.edges || []).map((e) => ({ s: byId.get(e.source), t: byId.get(e.target), w: e.weight || 1 })).filter((e) => e.s && e.t && e.s !== e.t);
  const maxW = Math.max(1, ...edges.map((e) => e.w));
  const adj = new Map(nodes.map((n) => [n, new Set()]));
  for (const e of edges) { adj.get(e.s).add(e.t); adj.get(e.t).add(e.s); }
  const labelCut = [...nodes].sort((a, b) => b.r - a.r)[Math.min(N - 1, 24)]?.r ?? 0;

  let W = 0; let H = 0; let dpr = 1; let k = 1; let tx = 0; let ty = 0;
  let alpha = 1; let raf = 0; let hover = null; let drag = null;
  let colors = readColors();
  function readColors() {
    const cs = getComputedStyle(document.documentElement);
    const v = (n) => cs.getPropertyValue(n).trim();
    return { text: v('--text'), edge: v('--border-strong'), bg: v('--panel'), accent: v('--accent') };
  }
  const onScheme = () => { colors = readColors(); draw(); };
  window.addEventListener('engram:themechange', onScheme);

  function step() {
    for (let i = 0; i < N; i++) {
      const a = nodes[i];
      for (let j = i + 1; j < N; j++) {
        const b = nodes[j];
        let dx = b.x - a.x; let dy = b.y - a.y;
        let d2 = dx * dx + dy * dy;
        if (d2 < 0.01) { dx = Math.random() - 0.5; dy = Math.random() - 0.5; d2 = 0.5; }
        if (d2 > 250000) continue;
        const d = Math.sqrt(d2);
        const f = (3200 / d2) * alpha;
        const fx = (dx / d) * f; const fy = (dy / d) * f;
        a.vx -= fx; a.vy -= fy; b.vx += fx; b.vy += fy;
      }
    }
    for (const e of edges) {
      const dx = e.t.x - e.s.x; const dy = e.t.y - e.s.y;
      const d = Math.sqrt(dx * dx + dy * dy) || 0.01;
      const target = 70 + e.s.r + e.t.r;
      const f = (d - target) * 0.03 * alpha * (0.4 + 0.6 * (e.w / maxW));
      const fx = (dx / d) * f; const fy = (dy / d) * f;
      e.s.vx += fx; e.s.vy += fy; e.t.vx -= fx; e.t.vy -= fy;
    }
    for (const n of nodes) {
      n.vx -= n.x * 0.008 * alpha;
      n.vy -= n.y * 0.008 * alpha;
      n.vx *= 0.6; n.vy *= 0.6;
      const sp = Math.hypot(n.vx, n.vy);
      if (sp > 25) { n.vx *= 25 / sp; n.vy *= 25 / sp; }
      if (!n.fixed) { n.x += n.vx; n.y += n.vy; }
    }
    alpha *= 0.985;
  }

  function draw() {
    if (!W || !H) return;
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.clearRect(0, 0, W, H);
    ctx.setTransform(dpr * k, 0, 0, dpr * k, dpr * (W / 2 + tx), dpr * (H / 2 + ty));
    const focus = drag?.node || hover;
    const nb = focus ? adj.get(focus) : null;
    ctx.strokeStyle = colors.edge;
    for (const e of edges) {
      const on = focus && (e.s === focus || e.t === focus);
      ctx.globalAlpha = focus ? (on ? 0.95 : 0.1) : 0.6;
      ctx.strokeStyle = on ? colors.accent : colors.edge;
      ctx.lineWidth = 0.8 + 3 * (e.w / maxW);
      ctx.beginPath(); ctx.moveTo(e.s.x, e.s.y); ctx.lineTo(e.t.x, e.t.y); ctx.stroke();
    }
    for (const n of nodes) {
      const dim = focus && n !== focus && !nb.has(n);
      ctx.globalAlpha = dim ? 0.25 : 1;
      ctx.beginPath(); ctx.arc(n.x, n.y, n.r, 0, Math.PI * 2);
      ctx.fillStyle = typeColor(n.entity_type); ctx.fill();
      ctx.lineWidth = n === focus ? 3 : 1.5;
      ctx.strokeStyle = n === focus ? colors.text : colors.bg; ctx.stroke();
    }
    ctx.font = '11px system-ui, sans-serif';
    ctx.textAlign = 'center';
    ctx.textBaseline = 'top';
    for (const n of nodes) {
      const show = focus ? (n === focus || nb.has(n)) : (N <= 30 || n.r >= labelCut);
      if (!show) continue;
      ctx.globalAlpha = 1;
      ctx.lineWidth = 3; ctx.strokeStyle = colors.bg;
      ctx.strokeText(n.label, n.x, n.y + n.r + 3);
      ctx.fillStyle = colors.text;
      ctx.fillText(n.label, n.x, n.y + n.r + 3);
    }
    ctx.globalAlpha = 1;
  }

  function loop() {
    raf = 0;
    if (!canvas.isConnected) { ro.disconnect(); window.removeEventListener('engram:themechange', onScheme); return; }
    step(); draw();
    if (alpha > 0.01 || drag) raf = requestAnimationFrame(loop);
  }
  function kick(a) { alpha = Math.max(alpha, a); if (!raf) raf = requestAnimationFrame(loop); }
  let fitted = false;
  function fit() {
    if (!W || !H || !N) return;
    let x0 = Infinity; let y0 = Infinity; let x1 = -Infinity; let y1 = -Infinity;
    for (const n of nodes) {
      x0 = Math.min(x0, n.x - n.r); x1 = Math.max(x1, n.x + n.r);
      y0 = Math.min(y0, n.y - n.r); y1 = Math.max(y1, n.y + n.r + 16);
    }
    k = Math.max(0.2, Math.min(1.6, (W - 60) / Math.max(1, x1 - x0), (H - 60) / Math.max(1, y1 - y0)));
    tx = -((x0 + x1) / 2) * k; ty = -((y0 + y1) / 2) * k;
  }
  function resize() {
    const r = canvas.getBoundingClientRect();
    W = r.width; H = r.height; dpr = window.devicePixelRatio || 1;
    if (!fitted && W && H) { fitted = true; fit(); }
    canvas.width = Math.max(1, Math.round(W * dpr));
    canvas.height = Math.max(1, Math.round(H * dpr));
    draw();
  }
  const ro = new ResizeObserver(resize);
  ro.observe(canvas);
  for (let i = 0; i < 220; i++) step(); // settle before first paint
  alpha = Math.max(alpha, 0.3);
  kick(0.3);

  const pos = (e) => { const r = canvas.getBoundingClientRect(); return { x: e.clientX - r.left, y: e.clientY - r.top }; };
  const toWorld = (p) => ({ x: (p.x - W / 2 - tx) / k, y: (p.y - H / 2 - ty) / k });
  function pick(p) {
    const w = toWorld(p);
    for (let i = N - 1; i >= 0; i--) {
      const n = nodes[i];
      if (Math.hypot(n.x - w.x, n.y - w.y) <= n.r + 3 / k) return n;
    }
    return null;
  }
  function showTip(n, p) {
    if (!n) { tip.classList.add('hidden'); return; }
    tip.replaceChildren(h('strong', null, n.label), h('span', { class: 'muted' }, ` · ${n.entity_type} · ${n.count} mention${n.count === 1 ? '' : 's'}`));
    tip.classList.remove('hidden');
    tip.style.left = `${Math.min(p.x + 12, W - tip.offsetWidth - 4)}px`;
    tip.style.top = `${p.y + 14}px`;
  }
  canvas.addEventListener('pointerdown', (e) => {
    const p = pos(e);
    const n = pick(p);
    canvas.setPointerCapture(e.pointerId);
    drag = { node: n, sx: p.x, sy: p.y, tx0: tx, ty0: ty, moved: false };
    if (n) { n.fixed = true; kick(0.2); }
    canvas.classList.add('dragging');
  });
  canvas.addEventListener('pointermove', (e) => {
    const p = pos(e);
    if (drag) {
      if (Math.hypot(p.x - drag.sx, p.y - drag.sy) > 4) drag.moved = true;
      if (drag.node) {
        const w = toWorld(p);
        drag.node.x = w.x; drag.node.y = w.y; drag.node.vx = 0; drag.node.vy = 0;
        kick(0.25);
        showTip(drag.node, p);
      } else {
        tx = drag.tx0 + (p.x - drag.sx); ty = drag.ty0 + (p.y - drag.sy);
        draw();
      }
      return;
    }
    const n = pick(p);
    if (n !== hover) { hover = n; draw(); }
    canvas.classList.toggle('hovering', !!n);
    showTip(n, p);
  });
  const endDrag = () => {
    if (!drag) return;
    const d = drag;
    drag = null;
    canvas.classList.remove('dragging');
    if (d.node) {
      d.node.fixed = false;
      if (!d.moved) onPick(d.node);
    }
    draw();
  };
  canvas.addEventListener('pointerup', endDrag);
  canvas.addEventListener('pointercancel', endDrag);
  canvas.addEventListener('pointerleave', () => { if (!drag) { hover = null; showTip(null); canvas.classList.remove('hovering'); draw(); } });
  canvas.addEventListener('wheel', (e) => {
    e.preventDefault();
    const p = pos(e);
    const w = toWorld(p);
    const nk = Math.max(0.2, Math.min(4, k * Math.exp(-e.deltaY * 0.0015)));
    tx = p.x - W / 2 - w.x * nk; ty = p.y - H / 2 - w.y * nk; k = nk;
    draw();
  }, { passive: false });

  return {
    reset() { fit(); draw(); kick(0.2); },
  };
}

// ---- Documents -------------------------------------------------------------

function viewDocuments(el, route) {
  const id = route.args[0];
  if (id) return viewDocument(el, id);
  const LIMIT = 50;
  let offset = 0;
  const box = h('div');
  const load = () => mount(box, async () => {
    const r = await api('GET', bp(`/documents${qs({ limit: LIMIT, offset })}`));
    const docs = r.documents || [];
    if (!docs.length) return offset ? [empty('No more documents'), pager({ offset, limit: LIMIT, count: 0, onPage: (o) => { offset = o; load(); } })] : empty('No documents', 'Retain content with a document id to see it here.');
    return [
      h('div', { class: 'table-wrap' }, h('table', { class: 'tbl' },
        h('thead', null, h('tr', null, ['Id', 'Context', 'Content', 'Created', 'Updated'].map((c) => h('th', null, c)))),
        h('tbody', null, docs.map((d) => h('tr', { class: 'clickable', onclick: () => { location.hash = `#/documents/${enc(d.id)}`; } },
          h('td', { class: 'mono small nowrap' }, d.id),
          h('td', { class: 'small' }, d.context || ''),
          h('td', { class: 'text' }, h('div', { class: 'clamp' }, d.content)),
          h('td', { class: 'small nowrap' }, dateEl(d.created_at)),
          h('td', { class: 'small nowrap' }, dateEl(d.updated_at))))))),
      pager({ offset, limit: LIMIT, count: docs.length, onPage: (o) => { offset = o; load(); } }),
    ];
  });
  el.append(h('div', { class: 'page-head' }, h('h2', null, 'Documents')), h('div', { class: 'card' }, box));
  load();
  return undefined;
}

function viewDocument(el, id) {
  mount(el, async () => {
    const d = await api('GET', bp(`/documents/${enc(id)}`));
    const doc = d.document;
    const del = h('button', { type: 'button', class: 'danger' }, 'Delete document');
    del.addEventListener('click', async () => {
      if (!(await confirmDialog('Delete document', `Delete document "${doc.id}" and its ${plural((d.memories || []).length, 'derived memory', 'derived memories')}? This cannot be undone.`))) return;
      await busy(del, async () => {
        await api('DELETE', bp(`/documents/${enc(doc.id)}`));
        toast('Document deleted', 'ok');
        location.hash = '#/documents';
      });
    });
    const redo = h('button', { type: 'button', title: 'Run fact extraction again on this content with the current model and prompts' }, 'Re-process');
    redo.addEventListener('click', async () => {
      const n = (d.memories || []).length;
      if (!(await confirmDialog('Re-process document',
        `Extract facts from "${doc.id}" again with the current model and prompts? Its ${plural(n, 'derived memory', 'derived memories')} will be replaced, including any edits made to them.`,
        'Re-process'))) return;
      await busy(redo, async () => {
        const r = await api('POST', bp(`/documents/${enc(doc.id)}/reprocess`));
        toast(`Re-processed: ${plural((r.memories || []).length, 'memory', 'memories')}`, 'ok');
        if (el.isConnected) viewDocument(el, id);
      });
    });
    return [
      h('a', { class: 'back', href: '#/documents' }, '‹ All documents'),
      h('div', { class: 'page-head' }, h('h2', { class: 'mono' }, doc.id), h('span', { class: 'spacer' }), redo, del),
      h('div', { class: 'grid-2' },
        h('div', { class: 'card' }, h('h3', null, 'Content'),
          h('dl', { class: 'kv', style: { marginBottom: '12px' } },
            h('dt', null, 'context'), h('dd', null, doc.context || h('span', { class: 'faint' }, '—')),
            h('dt', null, 'created'), h('dd', null, dateEl(doc.created_at)),
            h('dt', null, 'updated'), h('dd', null, dateEl(doc.updated_at))),
          h('pre', { class: 'block' }, doc.content),
          Object.keys(doc.metadata || {}).length ? [h('h4', { style: { marginTop: '12px' } }, 'Metadata'), jsonTree(doc.metadata)] : null),
        h('div', { class: 'card' }, h('h3', null, `Derived memories (${(d.memories || []).length})`), memList(d.memories, { onChange: () => { if (el.isConnected) viewDocument(el, id); } }))),
    ];
  });
}

// ---- Mental models ---------------------------------------------------------

function staleBadge(m) {
  return m.stale ? h('span', { class: 'badge stale', title: 'New memories arrived since the last refresh' }, 'stale') : h('span', { class: 'badge fresh' }, 'fresh');
}

function viewModels(el, route) {
  const id = route.args[0];
  if (id) return viewModel(el, id);
  const box = h('div');
  const load = () => mount(box, async () => {
    const list = await getModels(true);
    if (!list.length) return h('div', { class: 'card' }, empty('No mental models', 'Mental models are standing questions whose answers are kept fresh.', h('div', { style: { marginTop: '10px' } }, h('button', { type: 'button', class: 'primary', onclick: createModel }, 'Create one'))));
    return h('div', { class: 'model-grid' }, list.map((m) => h('div', { class: 'card model-card', tabindex: 0, onclick: () => { location.hash = `#/models/${enc(m.id)}`; }, onkeydown: (e) => { if (e.key === 'Enter') location.hash = `#/models/${enc(m.id)}`; } },
      h('div', { class: 'row' }, h('strong', { class: 'grow' }, m.name), staleBadge(m), m.auto_refresh ? h('span', { class: 'badge', title: 'Refreshes automatically' }, 'auto') : null),
      h('div', { class: 'q' }, m.question),
      h('div', { class: 'preview' }, (m.content || '').replace(/[#*_`>[\]]/g, '').slice(0, 300) || '(no content yet)'),
      h('div', { class: 'small faint', style: { marginTop: '8px' } }, 'refreshed ', m.last_refreshed_at ? dateEl(m.last_refreshed_at) : 'never'))));
  });
  async function createModel() {
    const name = h('input', { type: 'text', required: true, placeholder: 'Food preferences' });
    const question = h('textarea', { rows: 3, required: true, placeholder: "What are the user's food preferences?" });
    const auto = checkbox('Refresh automatically when new memories arrive', true);
    const created = await openModal({
      title: 'New mental model',
      body: h('div', null, field('Name', name), field('Question', question), auto.el),
      buttons: [
        { label: 'Cancel', value: null },
        {
          label: 'Create', cls: 'primary', submit: true,
          onClick: () => {
            if (!name.value.trim() || !question.value.trim()) { toast('Name and question are required', 'error'); return false; }
            return api('POST', bp('/mental-models'), { name: name.value.trim(), question: question.value.trim(), auto_refresh: auto.input.checked });
          },
        },
      ],
    });
    if (created?.id) {
      toast('Mental model created', 'ok');
      state.models.list = null;
      location.hash = `#/models/${enc(created.id)}`;
    }
  }
  el.append(h('div', { class: 'page-head' }, h('h2', null, 'Mental models'), h('span', { class: 'spacer' }),
    h('button', { type: 'button', class: 'primary', onclick: createModel }, '+ New mental model')), box);
  load();
  return undefined;
}

function viewModel(el, id) {
  mount(el, async () => {
    const m = await api('GET', bp(`/mental-models/${enc(id)}`));
    const refresh = h('button', { type: 'button', class: 'primary' }, 'Refresh');
    refresh.addEventListener('click', () => busy(refresh, async () => {
      await api('POST', bp(`/mental-models/${enc(id)}/refresh`));
      toast('Mental model refreshed', 'ok');
      state.models.list = null;
      if (el.isConnected) viewModel(el, id);
    }));
    const del = h('button', { type: 'button', class: 'danger' }, 'Delete');
    del.addEventListener('click', async () => {
      if (!(await confirmDialog('Delete mental model', `Delete mental model "${m.name}"? This cannot be undone.`))) return;
      await busy(del, async () => {
        await api('DELETE', bp(`/mental-models/${enc(id)}`));
        toast('Mental model deleted', 'ok');
        state.models.list = null;
        location.hash = '#/models';
      });
    });
    const filterSet = m.filter && Object.keys(m.filter).length;
    const ids = m.source_ids || [];
    return [
      h('a', { class: 'back', href: '#/models' }, '‹ All mental models'),
      h('div', { class: 'page-head' }, h('h2', null, m.name), staleBadge(m), m.auto_refresh ? h('span', { class: 'badge' }, 'auto refresh') : null,
        h('span', { class: 'spacer' }), refresh, del),
      h('div', { class: 'grid-side' },
        h('div', null,
          h('div', { class: 'card' }, h('h3', null, 'Question'), h('p', { style: { marginTop: 0 } }, m.question),
            h('dl', { class: 'kv' },
              h('dt', null, 'auto refresh'), h('dd', null, m.auto_refresh ? 'yes' : 'no'),
              h('dt', null, 'stale'), h('dd', null, m.stale ? 'yes — new memories since last refresh' : 'no'),
              h('dt', null, 'last refreshed'), h('dd', null, m.last_refreshed_at ? dateEl(m.last_refreshed_at) : 'never'),
              h('dt', null, 'created'), h('dd', null, dateEl(m.created_at)),
              h('dt', null, 'id'), h('dd', { class: 'mono small' }, m.id)),
            filterSet ? [h('h4', { style: { marginTop: '12px' } }, 'Filter'), jsonTree(m.filter)] : null),
          h('div', { class: 'card' }, h('h3', null, `Sources (${ids.length})`),
            ids.length ? h('div', { class: 'chips' }, ids.map((sid) => h('button', { type: 'button', class: 'chip mono', title: sid, onclick: () => openMemory(sid, () => {}) }, shortId(sid))))
              : h('div', { class: 'muted small' }, 'No source memories.'))),
        h('div', { class: 'card' }, h('h3', null, 'Content'), m.content ? mdEl(m.content) : empty('No content yet', 'Refresh to generate an answer.'))),
    ];
  });
}

// ---------------------------------------------------------------------------
// Router
// ---------------------------------------------------------------------------

const ROUTES = {
  overview: viewOverview,
  retain: viewRetain,
  recall: viewRecall,
  reflect: viewReflect,
  memories: viewMemories,
  entities: viewEntities,
  documents: viewDocuments,
  models: viewModels,
};
const CACHED = new Set(['retain', 'recall', 'reflect']); // keep form state / conversation across tab switches
const viewCache = new Map();

function parseHash() {
  const raw = location.hash.replace(/^#\/?/, '');
  const [path, query] = raw.split('?');
  const parts = (path || '').split('/').filter(Boolean).map((p) => { try { return decodeURIComponent(p); } catch { return p; } });
  return { name: parts[0] || 'overview', args: parts.slice(1), query: new URLSearchParams(query || '') };
}

function render() {
  const route = parseHash();
  if (!ROUTES[route.name]) { location.replace('#/overview'); return; }
  for (const a of document.querySelectorAll('#tabs a')) a.classList.toggle('active', a.dataset.route === route.name);
  closeDrawer();
  const main = $('#view');
  if (!state.bank) {
    main.replaceChildren(h('div', { class: 'card' }, state.banksError
      ? empty('Could not load banks', state.banksError.message, h('div', { style: { marginTop: '10px' } }, h('button', { type: 'button', onclick: () => loadBanks().then(render, toastErr) }, 'Retry')))
      : empty('No banks yet', 'A bank is an isolated memory space. Create one to get started.',
        h('div', { style: { marginTop: '10px' } }, h('button', { type: 'button', class: 'primary', onclick: newBankDialog }, '+ Create bank')))));
    return;
  }
  if (CACHED.has(route.name)) {
    let c = viewCache.get(route.name);
    if (!c || c.bank !== state.bank) {
      const el = h('div');
      ROUTES[route.name](el, route);
      c = { bank: state.bank, el };
      viewCache.set(route.name, c);
    }
    main.replaceChildren(c.el);
    return;
  }
  const el = h('div');
  main.replaceChildren(el);
  ROUTES[route.name](el, route);
}

function refreshCurrent() {
  const r = parseHash();
  if (!CACHED.has(r.name)) render();
}

// ---------------------------------------------------------------------------
// Theme: System (follows the OS) / Light / Dark, saved per browser. index.html applies the saved
// choice before first paint; this keeps it in sync and announces changes (`engram:themechange`)
// so canvas views can repaint.
// ---------------------------------------------------------------------------

const THEMES = ['system', 'light', 'dark'];
const THEME_LABEL = { system: 'System', light: 'Light', dark: 'Dark' };
const darkQuery = matchMedia('(prefers-color-scheme: dark)');
const SVG_NS = 'http://www.w3.org/2000/svg';
const THEME_ICON = {
  system: ['M3 4h18v12H3z', 'M8 20h8', 'M12 16v4'],
  light: ['M12 8a4 4 0 1 0 0 8a4 4 0 1 0 0-8z', 'M12 2v2', 'M12 20v2', 'M4.9 4.9l1.4 1.4', 'M17.7 17.7l1.4 1.4', 'M2 12h2', 'M20 12h2', 'M4.9 19.1l1.4-1.4', 'M17.7 6.3l1.4-1.4'],
  dark: ['M20 14.5A8 8 0 0 1 9.5 4a8 8 0 1 0 10.5 10.5z'],
};

function themePref() {
  let t = null;
  try { t = localStorage.getItem(LS_THEME); } catch { /* storage disabled */ }
  return THEMES.includes(t) ? t : 'system';
}

function themeIcon(pref) {
  const svg = document.createElementNS(SVG_NS, 'svg');
  for (const [k, v] of Object.entries({ viewBox: '0 0 24 24', width: '16', height: '16', fill: 'none', stroke: 'currentColor', 'stroke-width': '2', 'stroke-linecap': 'round', 'stroke-linejoin': 'round', 'aria-hidden': 'true' })) svg.setAttribute(k, v);
  for (const d of THEME_ICON[pref]) {
    const p = document.createElementNS(SVG_NS, 'path');
    p.setAttribute('d', d);
    svg.append(p);
  }
  return svg;
}

function applyTheme() {
  const pref = themePref();
  const dark = pref === 'dark' || (pref === 'system' && darkQuery.matches);
  const theme = dark ? 'dark' : 'light';
  const changed = document.documentElement.dataset.theme !== theme;
  document.documentElement.dataset.theme = theme;
  const btn = $('#theme-btn');
  if (btn) {
    const next = THEMES[(THEMES.indexOf(pref) + 1) % THEMES.length];
    btn.replaceChildren(themeIcon(pref), h('span', null, THEME_LABEL[pref]));
    btn.title = `Theme: ${THEME_LABEL[pref]}${pref === 'system' ? ` (${theme})` : ''} — click for ${THEME_LABEL[next]}`;
    btn.setAttribute('aria-label', btn.title);
  }
  if (changed) window.dispatchEvent(new Event('engram:themechange'));
}

function cycleTheme() {
  const next = THEMES[(THEMES.indexOf(themePref()) + 1) % THEMES.length];
  try {
    if (next === 'system') localStorage.removeItem(LS_THEME); else localStorage.setItem(LS_THEME, next);
  } catch { /* storage disabled: applies for this page only */ }
  applyTheme();
}

darkQuery.addEventListener('change', () => { if (themePref() === 'system') applyTheme(); });

// ---------------------------------------------------------------------------
// Boot
// ---------------------------------------------------------------------------

function boot() {
  $('#bank-select').addEventListener('change', (e) => selectBank(e.target.value));
  $('#new-bank-btn').addEventListener('click', newBankDialog);
  $('#settings-btn').addEventListener('click', showSettings);
  $('#config-btn').addEventListener('click', () => showConfig().catch(toastErr));
  $('#theme-btn').addEventListener('click', cycleTheme);
  applyTheme();
  window.addEventListener('hashchange', render);
  checkHealth();
  setInterval(checkHealth, 15000);
  $('#view').replaceChildren(spinnerBlock('Connecting…'));
  loadBanks().catch(toastErr).finally(render);
}

boot();
