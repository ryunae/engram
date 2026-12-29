// 엔그램 새 화면. 빌드 없는 스크립트 하나. 처음 열 때 지금 막대가 화면 위쪽 셋째 자리에 오게 내린다(그 위로 지난 것이 조금 보인다).
// 쓰고 돌아온 알림(toast)은 주소의 물음 칸을 지우고(새로 고쳐도 다시 뜨지 않게) 잠시 뒤 숨긴다. 그 밖의 갱신은 htmx 가 맡는다.
// 서버에 닿지 않으면(화면 31) 내용은 그대로 두고 아래에 알림 줄을 켠다. 그동안 양식은 한 번 물어보고 닿을 때만 보낸다.
// 넓은 화면(1200 이상) 세 칸: 줄을 눌러 옮겨도 칸이 보던 자리에 남고, 항목 화면의 곁은 1분마다 새로 받는다.
// 쪽을 열 때와 탭으로 돌아올 때 서버에 알린다(연 기록, 옛 화면과 같은 방식).
// 움직임(움직임 줄이기를 켠 기기는 없음, 값은 tokens.css): 쪽 사이 전환에서 눌러 연 줄의 제목이 항목 제목 자리로 이어지고(돌아올 때도),
// 같은 쪽으로 돌아오는 전환(쓰고 돌아옴)은 건너뛴다. 할 일을 끝내면 체크하고 잠깐 머문 뒤 줄을 접고 보내며, 다시 열린 쪽은 그 아래 줄을 같은 높이에 둔다.
// 다시 읽기 때 자리가 바뀐 줄은 옛 자리에서 미끄러지고 새 줄은 내려앉는다. pagereveal 을 놓치지 않게 이 글은 head 에서 바로 읽힌다(defer 아님).
(function () {
  "use strict";
  var off, when, last, going, before, KEY = "engram-cap", POS = "engram-pos", FROM = "engram-from", MARK = "engram-mark";
  var ITEM = /^\/items\/(\d+)$/, MOVE = "[data-role=row][data-id], h2[id], [data-role=group], #now";
  var WIDE = window.matchMedia ? window.matchMedia("(min-width: 1200px)") : null;
  var CALM = window.matchMedia ? window.matchMedia("(prefers-reduced-motion: reduce)") : null;
  function wide() { return !!(WIDE && WIDE.matches); }
  function moving() { return !!(CALM && !CALM.matches && document.documentElement.animate); }
  function tok(n) { return getComputedStyle(document.documentElement).getPropertyValue(n).trim(); }
  function ms(n) { return parseFloat(tok(n)) || 0; }
  function save(k, v) { try { sessionStorage.setItem(k, v); } catch (x) { /* 못 적으면 그냥 둔다 */ } }
  function take(k) {
    var v = null;
    try { v = sessionStorage.getItem(k); sessionStorage.removeItem(k); } catch (x) { v = null; }
    return v;
  }
  function inView(el) { var r = el.getBoundingClientRect(); return r.bottom > 0 && r.top < window.innerHeight; }
  // 떠나는 쪽: 어디서 떠났는지 적고, 항목으로 가는 줄을 눌렀으면 그 줄의 제목과 아이콘에 이름표(.vt)를 붙인다
  window.addEventListener("pageswap", function (e) {
    var r;
    save(FROM, location.pathname);
    if (!e.viewTransition || wide() || !last || !ITEM.test(last.pathname)) return;
    r = last.closest("[data-role=row]");
    if (r) r.classList.add("vt");
  });
  // 열리는 쪽: 같은 쪽이면 전환을 건너뛰고, 항목에서 돌아왔으면 그 항목의 줄(화면 안에 있을 때만)에 이름표를 붙인다
  window.addEventListener("pagereveal", function (e) {
    var t = e.viewTransition, from = take(FROM), m, r;
    if (!t) return;
    if (from === location.pathname) { t.skipTransition(); return; }
    m = from && ITEM.exec(from);
    r = m && !wide() && document.querySelector("#main [data-role=row][data-id='" + m[1] + "']");
    if (!r || !inView(r)) return;
    r.classList.add("vt");
    t.finished.then(function () { r.classList.remove("vt"); }, function () { r.classList.remove("vt"); });
  });
  // 뒤로 가기로 되살아난 쪽은 움직이던 줄을 처음 모양으로
  window.addEventListener("pageshow", function (e) {
    if (!e.persisted) return;
    going = false;
    [].forEach.call(document.querySelectorAll(".vt, .ticking, .leaving"), function (r) {
      r.classList.remove("vt", "ticking", "leaving");
      r.getAnimations().forEach(function (a) { a.cancel(); });
    });
  });
  function tri() {
    var m = document.getElementById("main");
    return m ? m.getAttribute("data-tri") : null;
  }
  function toY(el) {
    var top = el.getBoundingClientRect().top + window.scrollY;
    window.scrollTo(0, Math.max(0, Math.round(top - window.innerHeight * 0.3)));
  }
  function remember(e) {
    var a = e.target && e.target.closest ? e.target.closest("a[href]") : null;
    if (!a || !wide() || !tri() || a.origin !== location.origin) return;
    if (!/^\/(items|proposals)\/\d+$|^\/now$/.test(a.pathname)) return;
    var side = document.querySelector("main [data-col=side]");
    try {
      sessionStorage.setItem(POS, JSON.stringify({ y: window.scrollY, s: side ? side.scrollTop : 0 }));
    } catch (x) { /* 처음 자리로 */ }
  }
  // 처음 자리: 할 일을 끝내고 돌아왔으면 그 아래 줄이 보던 높이에, 줄을 눌러 왔으면 보던 자리, 항목 화면이면 그 줄, 아니면 지금 막대
  function place() {
    var p = null, kind = tri(), side, sel;
    try { p = JSON.parse(take(POS) || "null"); } catch (x) { p = null; }
    if (location.hash || pinned()) return;
    if (kind === "item" && !wide()) return;
    if (p && kind && wide()) {
      window.scrollTo(0, p.y || 0);
      side = document.querySelector("main [data-col=side]");
      if (side) side.scrollTop = p.s || 0;
      return;
    }
    sel = kind === "item" && document.querySelector("main [data-col=line] [aria-current=true]");
    if (sel) { toY(sel); return; }
    toNow();
  }
  // 항목 화면은 폴링이 없어 곁만 다시 받는다. 가운데와 손이 간 칸은 그대로
  function refresh() {
    if (tri() !== "item" || !window.fetch || !window.DOMParser) return;
    setInterval(function () {
      if (!wide() || document.hidden) return;
      fetch(location.pathname, { cache: "no-store", headers: { Accept: "text/html" } }).then(function (r) {
        if (!r.ok) throw new Error(r.status);
        return r.text();
      }).then(function (t) {
        var got = new DOMParser().parseFromString(t, "text/html");
        ["line", "side"].forEach(function (c) {
          var q = "main [data-col=" + c + "]", here = document.querySelector(q), there = got.querySelector(q), el;
          if (!here || !there || here.contains(document.activeElement)) return;
          el = document.importNode(there, true);
          here.replaceWith(el);
          if (window.htmx && window.htmx.process) window.htmx.process(el);
        });
      }).catch(function () { /* 다음 차례에 */ });
    }, 60000);
  }
  // 끝낸 할 일의 다음 줄(없으면 앞 줄)과 그 높이를 적어 둔다. 다시 열린 같은 쪽에서 그 줄을 같은 높이에 둔다(지난 것이 위에 한 줄 늘어도)
  function pin(row) {
    var n = row.nextElementSibling || row.previousElementSibling;
    if (!n || !n.getAttribute("data-id")) return;
    save(MARK, JSON.stringify({ p: location.pathname, k: n.getAttribute("data-kind"), id: n.getAttribute("data-id"), top: n.getBoundingClientRect().top, at: Date.now() }));
  }
  function pinned() {
    var m = null, n;
    try { m = JSON.parse(take(MARK) || "null"); } catch (x) { m = null; }
    if (!m || m.p !== location.pathname || Date.now() - m.at > 20000 || !window.CSS) return false;
    n = document.querySelector("#main [data-role=row][data-kind='" + CSS.escape(m.k) + "'][data-id='" + CSS.escape(m.id) + "']");
    if (!n) return false;
    window.scrollTo(0, Math.max(0, Math.round(n.getBoundingClientRect().top + window.scrollY - m.top)));
    return true;
  }
  // 할 일 끝내기: 체크하고 제목에 줄을 그은 채 잠깐 머문 뒤 줄을 접고 나서 보낸다. 보내는 것은 그대로 양식이다
  function tick(e, f, by) {
    var row = f.closest && f.closest("[data-role=row]");
    if (going || !by || by.getAttribute("data-action") !== "task_done" || !row || !moving()) return false;
    e.preventDefault();
    if (row.classList.contains("ticking")) return true;
    row.classList.add("ticking");
    setTimeout(function () {
      var h = row.getBoundingClientRect().height, sent = false, a;
      function send() {
        if (sent) return;
        sent = true;
        pin(row);
        going = true;
        try { f.requestSubmit(by); } finally { going = false; }
      }
      row.classList.add("leaving");
      a = row.animate([{ height: h + "px", opacity: 1 }, { height: "0px", opacity: 0, paddingTop: "0px", paddingBottom: "0px", borderBottomWidth: "0px" }],
        { duration: ms("--t-move"), easing: tok("--ease-exit"), fill: "forwards" });
      a.finished.then(send, send);
      setTimeout(send, ms("--t-move") + 200);
    }, ms("--t-linger"));
    return true;
  }
  // 다시 읽기 앞뒤의 자리. 같은 줄은 종류와 번호로(같은 줄이 둘이면 차례로) 맞춘다
  function spots(m) {
    var out = {}, n = {};
    [].forEach.call(m.querySelectorAll(MOVE), function (el) {
      var k = el.id || [el.getAttribute("data-role"), el.getAttribute("data-kind"), el.getAttribute("data-id") || el.textContent.trim()].join(":");
      n[k] = (n[k] || 0) + 1;
      out[k + "|" + n[k]] = { el: el, r: el.getBoundingClientRect() };
    });
    return out;
  }
  function slide(m, old) {
    var now = spots(m), n = 0, k, o, c, dx, dy, ease = tok("--ease");
    for (k in now) {
      c = now[k];
      o = old[k];
      if (!inView(c.el) || ++n > 60) continue;
      if (o) {
        dx = o.r.left - c.r.left;
        dy = o.r.top - c.r.top;
        if (Math.abs(dx) < 1 && Math.abs(dy) < 1) continue;
        c.el.animate([{ transform: "translate(" + dx + "px, " + dy + "px)" }, { transform: "none" }], { duration: ms("--t-move"), easing: ease });
      } else if (c.el.getAttribute("data-id")) {
        c.el.animate([{ opacity: 0, transform: "translateY(" + (-ms("--shift") / 2) + "px)" }, { opacity: 1, transform: "none" }],
          { duration: ms("--t-large"), easing: ease, delay: 60, fill: "backwards" });
      }
    }
  }
  function main(e) {
    var c = e.detail && e.detail.ctx;
    return c && c.sourceElement && c.sourceElement.id === "main" ? c.sourceElement : null;
  }
  function toNow() {
    if (location.hash) return;
    var bar = document.getElementById("now");
    if (bar) toY(bar);
  }
  function toast() {
    var t = document.querySelector("[data-role=toast]");
    // 한 번 쓰는 물음 칸은 지운다. data-keep-query 의 칸(달력의 보기와 고른 날)은 남긴다
    if (location.search && window.history && history.replaceState) {
      var k = document.querySelector("[data-keep-query]"), g = new URLSearchParams(location.search), o = new URLSearchParams();
      if (k) k.dataset.keepQuery.split(" ").forEach(function (n) { if (g.has(n)) o.set(n, g.get(n)); });
      var to = location.pathname + (String(o) ? "?" + o : "") + location.hash;
      if (to !== location.pathname + location.search + location.hash) history.replaceState(null, "", to);
    }
    keep(t);
    if (!t) return;
    var hold = false;
    t.addEventListener("focusin", function () { hold = true; });
    t.addEventListener("focusout", function () { hold = false; });
    // 경고는 읽을 때까지 두고, 알림은 8초 뒤 숨긴다(되돌리기 단추에 손이 가 있으면 기다린다)
    if (t.getAttribute("role") === "alert") return;
    function hide() {
      if (hold) { setTimeout(hide, 2000); return; }
      if (!moving()) { t.hidden = true; return; }
      t.classList.add("bye");
      setTimeout(function () { t.hidden = true; t.classList.remove("bye"); }, ms("--t-fast"));
    }
    setTimeout(hide, 8000);
  }
  // 입력 칸에 친 글: 보낼 때 이 탭에만 적어 두고, 거절(경고 알림)이나 거절 페이지 뒤 입력 칸으로 돌아오면 칸에 되돌린다.
  // 잘 적혔으면(알림) 지운다. 찾기(?)는 찾기 화면으로 가니 적어 두지 않는다
  function store(v) {
    try { if (v) sessionStorage.setItem(KEY, v); else sessionStorage.removeItem(KEY); } catch (e) { /* 못 적으면 그냥 둔다 */ }
  }
  function keep(t) {
    var cap = document.getElementById("cap"), v = null;
    try { v = sessionStorage.getItem(KEY); } catch (e) { return; }
    if (!v || document.querySelector("[data-role=fail]")) return;
    if (cap && !cap.value && (!t || t.getAttribute("role") === "alert")) cap.value = v;
    store("");
  }
  function two(n) { return (n < 10 ? "0" : "") + n; }
  function seen() {
    var d = new Date();
    if (when) when.textContent = two(d.getHours()) + ":" + two(d.getMinutes());
  }
  function mark(kind) {
    if (!off) return;
    if (kind) off.setAttribute("data-kind", kind); else off.removeAttribute("data-held");
    off.hidden = !kind;
  }
  function watch() {
    off = document.querySelector("[data-role=offline]");
    when = off && off.querySelector("[data-role=offline-when]");
    seen();
    // 다시 읽기(본문 #main)의 답만 본다. 실패한 답은 htmx 가 덮지 않는다(hx-status)
    document.addEventListener("htmx:after:request", function (e) {
      var c = e.detail && e.detail.ctx;
      if (!c || !c.response || !c.sourceElement || c.sourceElement.id !== "main") return;
      if (c.response.status >= 400) { mark("api"); return; }
      mark("");
      seen();
    });
    document.addEventListener("htmx:error", function (e) { if (e.detail && e.detail.ctx) mark("net"); });
    // 손이 본문에 가 있거나 탭이 가려져 있으면 움직이지 않는다
    document.addEventListener("htmx:before:swap", function (e) {
      var m = main(e);
      before = m && moving() && !document.hidden && !m.contains(document.activeElement) ? spots(m) : null;
    });
    document.addEventListener("htmx:after:swap", function (e) {
      var m = main(e), old = before;
      before = null;
      if (m && old) slide(m, old);
    });
    window.addEventListener("offline", function () { mark("net"); });
    document.addEventListener("submit", function (e) {
      var f = e.target, by = e.submitter;
      if (!off || off.hidden) {
        if (tick(e, f, by)) return;
        var v = f.getAttribute("data-role") === "capture" && f.elements.text ? f.elements.text.value : "";
        if (v.trim().charAt(0) !== "?") store(v);
        return;
      }
      e.preventDefault();
      fetch(location.pathname, { cache: "no-store", headers: { Accept: "application/json" } }).then(function (r) {
        if (!r.ok) throw new Error(r.status);
        mark("");
        if (by) f.requestSubmit(by); else f.requestSubmit();
      }).catch(function () { off.setAttribute("data-held", ""); });
    }, true);
  }
  function opened(how) {
    if (!window.fetch) return;
    fetch("/seen?p=" + encodeURIComponent(location.pathname), { headers: { "X-Engram-Seen": how }, cache: "no-store" }).catch(function () { /* 세지 못해도 그대로 */ });
  }
  // 복사 단추(data-copy = 글 칸 id). 클립보드를 못 쓰는 주소면 글을 골라 옛 방식으로
  function copy(e) {
    var b = e.target.closest && e.target.closest("[data-copy]"), t = b && document.getElementById(b.getAttribute("data-copy"));
    if (!t) return;
    var s = b.querySelector("span"), was = b.getAttribute("data-was") || s.textContent;
    b.setAttribute("data-was", was);
    function done() { s.textContent = b.getAttribute("data-done"); setTimeout(function () { s.textContent = was; }, 1600); }
    function pick() { var d = t.closest("details"); if (d) d.open = true; t.focus(); t.select(); try { if (document.execCommand("copy")) done(); } catch (x) { /* 골라 둔 채로 */ } }
    if (navigator.clipboard && window.isSecureContext) navigator.clipboard.writeText(t.value).then(done, pick); else pick();
  }
  function start() {
    var d = document.querySelector("[data-code=txns] > [data-section=ledger-add] details");
    opened("load");
    // 회계 내역 추가는 1200 위에서 펼침
    if (d && wide()) d.open = true;
    document.addEventListener("click", copy);
    document.addEventListener("visibilitychange", function () { if (!document.hidden) opened("back"); });
    watch();
    place();
    toast();
    refresh();
    document.addEventListener("click", remember, true);
    document.addEventListener("click", function (e) {
      var a = e.target && e.target.closest ? e.target.closest("a[href]") : null;
      last = e.button === 0 && !(e.metaKey || e.ctrlKey || e.shiftKey || e.altKey) ? a : null;
    }, true);
  }
  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", start);
  } else {
    start();
  }
})();
