// 엔그램 새 화면. 빌드 없는 스크립트 하나. 처음 열 때 지금 막대가 화면 위쪽 셋째 자리에 오게 내린다(그 위로 지난 것이 조금 보인다).
// 쓰고 돌아온 알림(toast)은 주소의 물음 칸을 지우고(새로 고쳐도 다시 뜨지 않게) 잠시 뒤 숨긴다. 그 밖의 갱신은 htmx 가 맡는다.
// 서버에 닿지 않으면(화면 31) 내용은 그대로 두고 아래에 알림 줄을 켠다. 그동안 양식은 한 번 물어보고 닿을 때만 보낸다.
// 넓은 화면(1200 이상) 세 칸: 줄을 눌러 옮겨도 칸이 보던 자리에 남고, 항목 화면의 곁은 1분마다 새로 받는다.
// 쪽을 열 때와 탭으로 돌아올 때 서버에 알린다(연 기록, 옛 화면과 같은 방식).
(function () {
  "use strict";
  var off, when, KEY = "engram-cap", POS = "engram-pos";
  var WIDE = window.matchMedia ? window.matchMedia("(min-width: 1200px)") : null;
  function wide() { return !!(WIDE && WIDE.matches); }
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
  // 처음 자리: 줄을 눌러 왔으면 보던 자리, 항목 화면이면 그 줄, 아니면 지금 막대
  function place() {
    var p = null, kind = tri(), side, sel;
    try {
      p = JSON.parse(sessionStorage.getItem(POS) || "null");
      sessionStorage.removeItem(POS);
    } catch (x) { p = null; }
    if (location.hash) return;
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
  function toNow() {
    if (location.hash) return;
    var bar = document.getElementById("now");
    if (bar) toY(bar);
  }
  function toast() {
    var t = document.querySelector("[data-role=toast]");
    if (location.search && window.history && history.replaceState) {
      history.replaceState(null, "", location.pathname + location.hash);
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
      t.hidden = true;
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
    window.addEventListener("offline", function () { mark("net"); });
    document.addEventListener("submit", function (e) {
      var f = e.target, by = e.submitter;
      if (!off || off.hidden) {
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
  function start() {
    opened("load");
    document.addEventListener("visibilitychange", function () { if (!document.hidden) opened("back"); });
    watch();
    place();
    toast();
    refresh();
    document.addEventListener("click", remember, true);
  }
  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", start);
  } else {
    start();
  }
})();
