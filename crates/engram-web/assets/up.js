// 엔그램 새 화면의 그림과 파일 넣기(12/28 옛 화면 compose.js 에서 옮김). 빌드 없는 스크립트 하나, 올리는 칸이 있는 쪽만 읽는다.
// 본문 칸(공용 부품 body_area, data-up = POST /files)에 붙여넣기, 끌어다 놓기,
// 「파일 넣기」 단추로 고른 파일을 올리고 커서 자리에 서버가 준 마크다운을 넣는다. 올리는 동안은 「![올리는 중 n...]()」 자리 표시를 둔다.
// 글이 함께 든 붙여넣기(표 계산 앱 등)는 글로 둔다. 2MB 를 넘거나 받지 않는 종류의 그림은 브라우저가 읽을 수 있으면 줄여서 다시 담는다
// (2400px webp, 안 되면 1600px jpeg). 항목 화면의 파일 올리기 양식(data-shrink)도 같은 줄이기를 거쳐 보낸다.
(function () {
  "use strict";
  var IMG_MAX = 2097152, IMG_OK = ["image/png", "image/jpeg", "image/gif", "image/webp"], FILE_MAX = 10485760, upn = 0;
  function isPic(f) { return /^image\//.test(f.type) && f.type !== "image/svg+xml"; }
  function fit(f) {
    if (!isPic(f) || (f.size <= IMG_MAX && IMG_OK.indexOf(f.type) >= 0) || !window.createImageBitmap || !window.File) return Promise.resolve(f);
    return createImageBitmap(f).then(function (bmp) {
      var tries = [[2400, "image/webp", 0.85], [1600, "image/jpeg", 0.8]];
      function next(i) {
        if (i >= tries.length) return f;
        var t = tries[i], k = Math.min(1, t[0] / Math.max(bmp.width, bmp.height)), c = document.createElement("canvas"), g;
        c.width = Math.max(1, Math.round(bmp.width * k));
        c.height = Math.max(1, Math.round(bmp.height * k));
        g = c.getContext("2d");
        if (t[1] === "image/jpeg") { g.fillStyle = "#fff"; g.fillRect(0, 0, c.width, c.height); }
        g.drawImage(bmp, 0, 0, c.width, c.height);
        return new Promise(function (ok) { c.toBlob(ok, t[1], t[2]); }).then(function (b) {
          if (b && b.size <= IMG_MAX && IMG_OK.indexOf(b.type) >= 0) {
            return new File([b], (f.name || "image").replace(/\.[^.]*$/, "") + (b.type === "image/webp" ? ".webp" : ".jpg"), { type: b.type });
          }
          return next(i + 1);
        });
      }
      return next(0);
    }, function () { return f; });
  }
  function upbar(ta) { return ta.form ? ta.form.querySelector("[data-role=body-up]") : null; }
  function said(ta, msg) {
    var bar = upbar(ta), s = bar && bar.querySelector(".said");
    if (!s) return;
    s.textContent = msg || "";
    s.classList.toggle("warn", !!msg);
  }
  // 자리 표시를 글로 바꾼다(그사이 지웠으면 넣지 않는다). 커서가 자리 표시 뒤나 안에 있었으면 넣은 글 뒤로, 앞이면 그대로
  function swap(ta, mark, text) {
    var at = ta.value.indexOf(mark), end = at + mark.length, d = text.length - mark.length;
    if (at < 0) return;
    function move(p) { return p >= end ? p + d : p > at ? at + text.length : p; }
    var s = move(ta.selectionStart), e = move(ta.selectionEnd);
    ta.setRangeText(text, at, end);
    ta.setSelectionRange(s, e);
    ta.dispatchEvent(new Event("input", { bubbles: true }));
  }
  function send(ta, f) {
    var bar = upbar(ta), mark = (isPic(f) ? "![" : "[") + bar.getAttribute("data-busy") + " " + (++upn) + "...]()";
    ta.setRangeText(mark, ta.selectionStart, ta.selectionEnd, "end");
    return fit(f).then(function (g) {
      var fd = new FormData();
      if (g.size > FILE_MAX) throw new Error(bar.getAttribute("data-big"));
      fd.append("file", g, g.name || "file");
      return fetch(ta.getAttribute("data-up"), { method: "POST", body: fd, cache: "no-store", headers: { Accept: "application/json" } });
    }).then(function (r) {
      return r.json().then(function (j) {
        if (!r.ok || !j || !j.ok || typeof j.markdown !== "string") throw new Error((j && j.text) || bar.getAttribute("data-fail"));
        return j;
      });
    }).then(function (j) {
      swap(ta, mark, j.markdown);
      said(ta, "");
    }).catch(function (x) {
      swap(ta, mark, "");
      said(ta, x && x.message ? x.message : bar.getAttribute("data-fail"));
    });
  }
  function sendAll(ta, files) {
    var list = Array.prototype.slice.call(files || []), go = Promise.resolve();
    list.forEach(function (f) { go = go.then(function () { return send(ta, f); }); });
  }
  function upField(t) { return t && t.matches && t.matches("textarea[data-up]") ? t : null; }
  function uploads() {
    if (!window.fetch || !window.FormData || !window.Promise) return;
    Array.prototype.forEach.call(document.querySelectorAll("textarea[data-up]"), function (ta) {
      var bar = upbar(ta), pick = bar && bar.querySelector("input[type=file]"), btn = bar && bar.querySelector("button");
      if (!bar || !pick || !btn) return;
      btn.addEventListener("click", function () { pick.click(); });
      pick.addEventListener("change", function () { var fs = pick.files; ta.focus(); sendAll(ta, fs); pick.value = ""; });
    });
    document.addEventListener("paste", function (e) {
      var ta = upField(e.target), dt = e.clipboardData;
      if (!ta || !upbar(ta) || !dt || !dt.files || !dt.files.length || dt.getData("text/plain")) return;
      e.preventDefault();
      sendAll(ta, dt.files);
    });
    document.addEventListener("dragover", function (e) {
      var ta = upField(e.target), dt = e.dataTransfer;
      if (!ta || !dt || Array.prototype.indexOf.call(dt.types || [], "Files") < 0) return;
      e.preventDefault();
      ta.classList.add("drop");
    });
    document.addEventListener("dragleave", function (e) { var ta = upField(e.target); if (ta) ta.classList.remove("drop"); });
    document.addEventListener("drop", function (e) {
      var ta = upField(e.target), dt = e.dataTransfer;
      if (!ta) return;
      ta.classList.remove("drop");
      if (!dt || !dt.files || !dt.files.length) return;
      e.preventDefault();
      ta.focus();
      sendAll(ta, dt.files);
    });
    // 파일 올리기 양식: 큰 그림만 줄여서 같은 주소로 보내고, 서버가 보낸 곳(항목 화면)으로 간다. 줄일 것이 없으면 양식 그대로
    document.addEventListener("submit", function (e) {
      var f = e.target, input = f.matches && f.matches("form[data-shrink]") ? f.querySelector("input[type=file]") : null, file = input && input.files[0];
      if (e.defaultPrevented || !file || !isPic(file) || (file.size <= IMG_MAX && IMG_OK.indexOf(file.type) >= 0)) return;
      e.preventDefault();
      fit(file).then(function (g) {
        var fd = new FormData(f);
        fd.set("file", g, g.name || file.name);
        return fetch(f.action, { method: "POST", body: fd, cache: "no-store" });
      }).then(function (r) { location.href = r.url; }).catch(function () { f.submit(); });
    });
  }
  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", uploads);
  } else {
    uploads();
  }
})();
