// 보드 편집기 스크립트를 Chrome 빈 탭에서 돌리는 가짜 DOM 하네스.
// 시험(`board_editor_dom.rs`)이 이 글을 `(async (STDIN) => { … })(입력 JSON 글)` 로 감싸 `Runtime.evaluate` 로 돌린다.
// - 입력: 표준 입력 대신 `STDIN`.  출력: 표준 출력 대신 돌려준 약속이 그 JSON 글로 풀린다. 던지면 약속이 거절된다.
// - Chrome 의 `document`, `location` 은 window 에 덮어쓸 수 없다(location 은 쓰면 이동한다). 이 함수 안 이름으로 둔다.
//   그래서 시나리오도 `new Function`(전역 범위) 대신 직접 `eval` 로 이 함수 안에서 만든다. 화면 스크립트는 원본처럼 직접 `eval` 이다.
// - node 의 `setImmediate` 는 MessageChannel 로 같은 일(작업 하나 뒤로 미루기)을 한다.
const VOID = new Set(["input", "img", "meta", "link", "br", "hr"]);
const ENT = {amp: "&", lt: "<", gt: ">", quot: '"', "#x27": "'", "#39": "'"};
const decode = s => s.replace(/&(#x27|#39|amp|lt|gt|quot);/g, (_, k) => ENT[k]);
let focused = null;
const blurInside = el => { if (focused && el.contains(focused)) focused = null; };

class El {
  constructor(tag, attrs = {}) {
    this.tag = tag; this.attrs = attrs; this.kids = []; this.parentNode = null;
    this.value = attrs.value ?? ""; this.defaultValue = this.value; this.disabled = "disabled" in attrs;
    this.validity = {badInput: false};
    if (tag === "template") this.content = new El("#fragment");
  }
  get children() { return this.kids.filter(k => k instanceof El); }
  get firstElementChild() { return this.children[0] ?? null; }
  get hidden() { return "hidden" in this.attrs; }
  set hidden(on) { if (on) this.attrs.hidden = ""; else delete this.attrs.hidden; }
  get nextElementSibling() { const a = this.parentNode.children; return a[a.indexOf(this) + 1] ?? null; }
  get previousElementSibling() { const a = this.parentNode.children; return a[a.indexOf(this) - 1] ?? null; }
  select() {}
  get lastElementChild() { return this.children.at(-1) ?? null; }
  get textContent() { return this.kids.map(k => (k instanceof El ? k.textContent : k)).join(""); }
  set textContent(t) { for (const k of this.children) blurInside(k); this.kids = [String(t)]; }
  set innerHTML(h) { for (const k of this.children) blurInside(k); this.kids = []; parse(this, h); }
  get className() { return this.attrs.class ?? ""; }
  set className(v) { this.attrs.class = v; }
  get id() { return this.attrs.id ?? ""; }
  set href(v) { this.attrs.href = v; }
  get classList() {
    const has = c => this.className.split(/\s+/).includes(c);
    const add = c => { if (!has(c)) this.className = `${this.className} ${c}`.trim(); };
    const drop = c => { this.className = this.className.split(/\s+/).filter(x => x && x !== c).join(" "); };
    return {contains: has, add, remove: drop, toggle: (c, on = !has(c)) => { (on ? add : drop)(c); return on; }};
  }
  get dataset() {
    return new Proxy({}, {get: (_, k) => this.attrs[`data-${k}`], set: (_, k, v) => (this.attrs[`data-${k}`] = String(v), true)});
  }
  get isConnected() { let e = this; while (e.parentNode) e = e.parentNode; return e === document; }
  get name() { return this.attrs.name ?? ""; }
  getAttribute(n) { return this.attrs[n] ?? null; }
  setAttribute(n, v) { this.attrs[n] = String(v); }
  append(...nodes) { for (const n of nodes) { if (n instanceof El) { n.remove(); n.parentNode = this; } this.kids.push(n); } }
  contains(n) { for (let e = n; e; e = e.parentNode) if (e === this) return true; return false; }
  remove() { const p = this.parentNode; if (p) { blurInside(this); p.kids.splice(p.kids.indexOf(this), 1); this.parentNode = null; } }
  get nextSibling() { const p = this.parentNode; return p ? p.kids[p.kids.indexOf(this) + 1] ?? null : null; }
  insertBefore(n, ref) { n.remove(); this.kids.splice(ref ? this.kids.indexOf(ref) : this.kids.length, 0, n); n.parentNode = this; }
  after(n) { n.remove(); const p = this.parentNode; p.kids.splice(p.kids.indexOf(this) + 1, 0, n); n.parentNode = p; }
  replaceWith(n) {
    n.remove(); blurInside(this); const p = this.parentNode; p.kids[p.kids.indexOf(this)] = n; n.parentNode = p; this.parentNode = null;
  }
  cloneNode() { const c = new El(this.tag, {...this.attrs}); c.append(...this.kids.map(k => (k instanceof El ? k.cloneNode() : k))); return c; }
  matches(sel) { return sel.split(",").some(s => one(this, s.trim())); }
  closest(sel) { for (let e = this; e instanceof El; e = e.parentNode) if (e.matches(sel)) return e; return null; }
  querySelectorAll(sel) { const out = []; const walk = e => e.children.forEach(k => { if (k.matches(sel)) out.push(k); walk(k); }); walk(this); return out; }
  querySelector(sel) { return this.querySelectorAll(sel)[0] ?? null; }
  focus() { if (this.isConnected) focused = this; }
  blur() { if (focused === this) focused = null; }
  // 가짜 노드에서 보낸 입력 이벤트를 페이지가 document 에 단 리스너까지 전달한다.
  // 브라우저 Event 의 target 은 읽기 전용이라, 못 심으면 같은 모양의 이벤트를 만든다.
  dispatchEvent(ev) {
    let sent = ev;
    if (!ev.target) {
      try { ev.target = this; }
      catch { sent = {type: ev.type, target: this, bubbles: !!ev.bubbles, defaultPrevented: false, preventDefault() { this.defaultPrevented = true; }}; }
    }
    for (const f of [...(on.window[sent.type] ?? []), ...(on.document[sent.type] ?? [])]) f(sent);
    return true;
  }
}

function one(el, sel) {
  const m = /^([a-z][\w-]*)?(.*)$/i.exec(sel);
  if (m[1] && m[1].toLowerCase() !== el.tag) return false;
  const parts = [...m[2].matchAll(/\.([\w-]+)|#([\w-]+)|\[([\w-]+)(?:="?([^"\]]*)"?)?\]|:(focus-within|focus)\b|(.)/g)];
  if (parts.some(p => p[6] !== undefined)) throw new Error(`이 DOM 이 모르는 선택자 ${sel}`);
  return parts.every(([, cls, id, attr, val, state]) =>
    cls ? el.classList.contains(cls) : id ? el.id === id : state ? (state === "focus" ? focused === el : el.contains(focused))
      : attr in el.attrs && (val === undefined || el.attrs[attr] === val));
}

function parse(root, html) {
  const stack = [[root, null]];
  const tags = /<!--[\s\S]*?-->|<(\/?)([a-zA-Z][\w-]*)((?:\s+[\w-]+(?:="[^"]*")?)*)\s*\/?>|([^<]+)/g;
  for (const [, close, name, rawAttrs, text] of html.matchAll(tags)) {
    const [top] = stack.at(-1);
    if (text !== undefined) { top.kids.push(decode(text)); continue; }
    if (!name) continue;
    const tag = name.toLowerCase();
    if (close) { const at = stack.findLastIndex(([, t]) => t === tag); if (at > 0) stack.length = at; continue; }
    const attrs = Object.fromEntries([...(rawAttrs || "").matchAll(/([\w-]+)(?:="([^"]*)")?/g)].map(([, k, v]) => [k, decode(v ?? "")]));
    const el = new El(tag, attrs);
    top.append(el);
    if (!VOID.has(tag)) stack.push([el.content ?? el, tag]);
  }
  return root;
}

const pick = (html, re) => (re.exec(html) ?? [, ""])[1];
const docOf = html => {
  const d = new El("#document"), body = new El("body");
  d.append(body);
  body.append(parse(new El("main"), pick(html, /<main id="main">([\s\S]*)<\/main>/)));
  const tpl = /<template id="editor">([\s\S]*?)<\/template>/.exec(html);
  if (tpl) { const t = new El("template", {id: "editor"}); parse(t.content, tpl[1]); body.append(t); }
  // 브라우저처럼 <select> 의 값은 selected 단 option(없으면 첫 option)의 값, <textarea> 의 값은 안 글이다(여는 태그 바로 뒤 줄바꿈 하나는 버린다)
  for (const s of d.querySelectorAll("select")) {
    const opts = s.querySelectorAll("option");
    for (const o of opts) { o.value = o.attrs.value ?? o.textContent; o.defaultSelected = "selected" in o.attrs; }
    const chosen = opts.find(o => o.defaultSelected) ?? opts[0];
    s.value = s.defaultValue = chosen ? chosen.value : "";
  }
  for (const t of d.querySelectorAll("textarea")) {
    t.value = t.defaultValue = t.textContent.replace(/^\n/, "");
    t.setSelectionRange = function (a, b) {
      const n = this.value.length, s = Math.max(0, Math.min(a ?? 0, n)), e = Math.max(s, Math.min(b ?? s, n));
      this.selectionStart = s; this.selectionEnd = e;
    };
    t.setRangeText = function (text, start, end) {
      this.value = this.value.slice(0, start) + text + this.value.slice(end);
      this.selectionStart = this.selectionEnd = start + String(text).length;
    };
    t.setCustomValidity = function () {};
    t.reportValidity = function () { return true; };
  }
  return d;
};

const input = JSON.parse(STDIN);
const document = docOf(input.page);
document.documentElement = new El("html");
const on = {document: {}, window: {}};
Object.defineProperty(document, "activeElement", {get: () => focused ?? document.querySelector("body")});
Object.assign(document, {
  hidden: false,
  addEventListener: (t, f) => (on.document[t] ||= []).push(f),
  createElement: tag => new El(tag),
});
let now = 1e9, tick = null;
const calls = [], timers = [];   // setTimeout 은 걸어 두기만 한다. 시험이 timers 를 불러 돌린다(node 가 몇 초씩 기다리지 않게)
let answer = () => [input.boot ?? 404, {}];   // 스크립트가 처음 뜰 때 부르는 답
var location = {href: "/here", pathname: "/here"};
Object.assign(globalThis, {
  addEventListener: (t, f) => (on.window[t] ||= []).push(f),
  getSelection: () => "",
  matchMedia: () => ({matches: false}),
  setInterval: (f, ms) => { if (ms === 60000) tick = f; },
  setTimeout: f => timers.push(f),
  clearTimeout: () => {},
  Option: function (text, value) { const o = new El("option", {value: String(value)}); o.textContent = text; return o; },
  // 본문 페이지는 <main id="main"> 만 남긴다. 조각 HTML(붙여넣기)은 브라우저처럼 body 안에 담는다.
  DOMParser: class { parseFromString(text) {
    if (text.includes('<main id="main">')) return docOf(text);
    const d = new El("#document"), body = new El("body");
    d.body = body; d.append(body); parse(body, text); return d;
  } },
  fetch: async (url, o = {}) => {
    const call = {method: o.method ?? "GET", url, headers: o.headers ?? {}, body: o.body === undefined ? undefined : JSON.parse(o.body)};
    if (!url.startsWith("/seen")) calls.push(call);
    const [status, body] = await answer(call);
    if (status === 0) throw new TypeError("fetch failed");
    return {ok: status >= 200 && status < 300, status,
            json: async () => (typeof body === "string" ? JSON.parse(body) : body), text: async () => body};
  },
});
Date.now = () => now;

const fire = (type, target, extra = {}) => {
  const ev = {type, target, defaultPrevented: false, preventDefault() { this.defaultPrevented = true; }, stopPropagation() {}, ...extra};
  for (const f of [...(on.window[type] ?? []), ...(on.document[type] ?? [])]) f(ev);
  return ev;
};
const nextTask = new MessageChannel(), waiting = [];
nextTask.port1.onmessage = () => waiting.shift()();
const setImmediate = f => { waiting.push(f); nextTask.port2.postMessage(0); };
const settle = async () => { for (let i = 0; i < 20; i++) await new Promise(r => setImmediate(r)); };
const helpers = {
  calls, timers, El, fire, settle,
  answer: f => { answer = f; },
  later: ms => { now += ms; },
  tick: async () => { await tick(); await settle(); },
  row: id => document.querySelector(`li[data-id="${id}"]`),
  editor: () => document.querySelector("form.editor"),
  field: (f, name) => f.querySelector(`[name=${name}]`),
  said: f => f.querySelector(".said").textContent,
  click: async el => { fire("click", el); await settle(); },
  type: async (el, text) => { fire("keydown", el, {key: text.at(-1)}); el.value = text; fire("input", el); await settle(); },
  submit: async f => { const ev = fire("submit", f); await settle(); return ev.defaultPrevented; },
  press: async (el, key) => { fire("keydown", el, {key}); await settle(); },
};

// 머리의 움직임 글과 첫 <script> 만(노트 화면은 리베레토 칸 글이 뒤에 하나 더 있다). 이름을 함께 쓰므로 한 번에 돌린다
eval(pick(input.page, /<script data-motion>([\s\S]*?)<\/script>/) + "\n" + pick(input.page, /<script>([\s\S]*?)<\/script>/));
const run = eval(`(function (${Object.keys(helpers)}) { return (async () => {${input.scenario}})(); })`);
return run(...Object.values(helpers)).then(out => JSON.stringify(out));
