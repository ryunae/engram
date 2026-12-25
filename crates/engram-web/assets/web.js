// 엔그램 새 화면. 빌드 없는 스크립트 하나. 처음 열 때 지금 막대가 화면 위쪽 셋째 자리에 오게 내린다(그 위로 지난 것이 조금 보인다).
// 그 밖의 갱신은 htmx 가 맡는다.
(function () {
  "use strict";
  function toNow() {
    if (location.hash) return;
    var bar = document.getElementById("now");
    if (!bar) return;
    var top = bar.getBoundingClientRect().top + window.scrollY;
    window.scrollTo(0, Math.max(0, Math.round(top - window.innerHeight * 0.3)));
  }
  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", toNow);
  } else {
    toNow();
  }
})();
