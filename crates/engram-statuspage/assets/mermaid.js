// Mermaid 그림(2026-12-19). 본문의 ```mermaid 블록(pre.mermaid)마다 뒤에 틀(iframe /mermaid)을 놓고 원문을 주소 # 뒤에 실어 보낸다.
// 그리는 스크립트(2.7MB)는 틀 안에서만 받으니 mermaid 블록이 없는 화면은 받지 않는다. 틀은 인라인 스타일을 여는 제 정책을 따로 갖고(http.rs),
// 다 그리면 높이를 알려 온다. 그때 틀을 펴고 원문을 숨긴다. 못 그리면(높이 0) 틀을 지우고, 답이 없으면 틀이 높이 0 인 채라 원문이 그대로 보인다.
// 화면이 다시 그려지면(1분 새로 고침, 미리보기) 새 블록을 다시 틀에 넣는다. 그렸던 원문은 높이를 기억해 자리가 출렁이지 않게 한다
(()=>{try{const high=new Map,seen=new WeakSet,
draw=()=>{for(const p of document.querySelectorAll(".md pre.mermaid")){if(seen.has(p))continue;seen.add(p);
const src=p.textContent,f=document.createElement("iframe");f.className="mmd";f.title="Mermaid 그림";f.src="/mermaid#"+encodeURIComponent(src);p.after(f);
const h=high.get(src);if(h){f.style.height=h+"px";p.hidden=true}}};
addEventListener("message",e=>{if(e.origin!==location.origin||e.data?.mermaid!==1)return;
const f=[...document.querySelectorAll("iframe.mmd")].find(x=>x.contentWindow===e.source),p=f?.previousElementSibling;if(!p?.matches("pre.mermaid"))return;
const h=Number(e.data.h)||0;if(h>0){high.set(p.textContent,h);f.style.height=h+"px";p.hidden=true}else{high.delete(p.textContent);p.hidden=false;f.remove()}});
new MutationObserver(draw).observe(document.body,{childList:true,subtree:true});draw()}catch{}})();
