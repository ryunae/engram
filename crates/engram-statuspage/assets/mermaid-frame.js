// Mermaid 틀(/mermaid) 안에서만 돈다. 주소 # 뒤의 원문을 그려 넣고 높이를 바깥 화면(assets/mermaid.js)에 알린다. 못 그리면 0 을 알린다.
// 이 틀의 정책은 같은 출처의 스크립트와 인라인 스타일만 연다: 그림 속 글이 스크립트가 되지 못하고, 바깥으로 요청도 나가지 않는다.
// 글꼴은 받지 못하니(font-src 없음) 기기 글꼴로 재고 그린다. 밝기가 바뀌면 다시 그린다
(async()=>{const say=h=>parent.postMessage({mermaid:1,h},location.origin);
try{const dark=matchMedia("(prefers-color-scheme:dark)");dark.addEventListener("change",()=>location.reload());
mermaid.initialize({startOnLoad:false,securityLevel:"strict",theme:dark.matches?"dark":"default",fontFamily:'-apple-system,BlinkMacSystemFont,"Apple SD Gothic Neo",sans-serif'});
const{svg}=await mermaid.render("g",decodeURIComponent(location.hash.slice(1)));document.body.innerHTML=svg;
const s=document.body.firstElementChild,size=()=>{const h=Math.ceil(s.getBoundingClientRect().height);if(h>0)say(h)};
new ResizeObserver(size).observe(s);size()}catch{say(0)}})();
