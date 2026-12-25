// 엔그램 새 화면. 빌드 없는 스크립트 하나. 처음 열 때 지금 막대가 화면 위쪽 셋째 자리에 오게 내린다(그 위로 지난 것이 조금 보인다).
// 쓰고 돌아온 알림(toast)은 주소의 물음 칸을 지우고(새로 고쳐도 다시 뜨지 않게) 잠시 뒤 숨긴다. 그 밖의 갱신은 htmx 가 맡는다.
(function () {
  "use strict";
  function toNow() {
    if (location.hash) return;
    var bar = document.getElementById("now");
    if (!bar) return;
    var top = bar.getBoundingClientRect().top + window.scrollY;
    window.scrollTo(0, Math.max(0, Math.round(top - window.innerHeight * 0.3)));
  }
  function toast() {
    var t = document.querySelector("[data-role=toast]");
    if (location.search && window.history && history.replaceState) {
      history.replaceState(null, "", location.pathname + location.hash);
    }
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
  function start() {
    toNow();
    toast();
  }
  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", start);
  } else {
    start();
  }
})();
