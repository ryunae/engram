let key=0,glides=0;for(const t of["keydown","pointerdown","scroll"])addEventListener(t,()=>key=Date.now(),{capture:true,passive:true});
const q=(r,s)=>r.querySelector(s),all=s=>[...document.querySelectorAll(s)],
dv=x=>{if(!x.matches("select"))return x.defaultValue??"";const o=[...x.querySelectorAll("option")];return(o.find(y=>y.defaultSelected)??o[0])?.value??""},
// 쓰는 중: 열린 편집기·고르는 중·바꾼 칸이 있다. 1분 새로 고침(busy)과 당겨서 새로고침(pull.js)이 함께 본다
dirty=()=>q(document,"form.editor,form.routine.dirty,.card.picking,.areas.open,.wipe.asking,.val[hidden],.dragging,.comparing,form.wsrenf,dialog[open],.sheet.more")||
all("input,textarea").some(x=>x.type!=="checkbox"&&x.value!==""&&x.value!==x.defaultValue)||all("form.iedit,form.pedit").some(f=>[...f.querySelectorAll("select")].some(x=>x.value!==dv(x))),
busy=()=>document.hidden||Date.now()-key<5000||q(document,"form.add:focus-within,form.fill:focus-within")||dirty()||String(getSelection())!=="",
page=async()=>{const r=await fetch(location.href,{cache:"no-store"});return r.ok?new DOMParser().parseFromString(await r.text(),"text/html"):null},
keep=(o,n,k,b=[...n.children])=>k.includes(o)||(k.some(x=>o.contains(x))&&o.children.length===b.length?
[...o.children].forEach((x,i)=>keep(x,b[i],k)):o.replaceWith(n)),
name=()=>{const seen=new Set;all("main li[data-id]").forEach(x=>{const n="row-"+x.dataset.id;if(!seen.has(n)){seen.add(n);x.style.viewTransitionName=n}})},
// 놓은 것은 살짝 컸다가 제자리에 앉는다(page.css 의 .settled)
landed=e=>{e.classList.add("settled");setTimeout(()=>e.classList.remove("settled"),400)},
// 1분 새로 고침(2026-12-29, 새 화면 움직임 「다」를 옮김): 자리가 바뀐 줄은 옛 자리에서 미끄러지고 새로 생긴 줄은 내려앉는다. 화면 안의 줄만, 60개까지.
// 줄은 li[data-id] 와 data-move 가 있는 줄(론도 작업 줄처럼 고치는 칸이 없는 줄)이다. 같은 열쇠가 둘이면 차례로 맞춘다. 움직임 줄이기면 그냥 바꾼다
slip=go=>{if(still()||typeof Element.prototype.animate!=="function")return go();
const at=()=>{const o=new Map,n={};all("main li[data-id],main [data-move]").forEach(e=>{const k=e.dataset.move||"id:"+e.dataset.id;n[k]=(n[k]||0)+1;o.set(k+"|"+n[k],{e,r:e.getBoundingClientRect()})});return o},
a=at();go();let n=0;const ease=token("--ease")||"ease";
for(const[k,{e,r}]of at()){if(r.bottom<=0||r.top>=innerHeight||r.height===0||++n>60)continue;const o=a.get(k);
if(o){const x=o.r.left-r.left,y=o.r.top-r.top;if(Math.abs(x)>=1||Math.abs(y)>=1)e.animate([{transform:`translate(${x}px,${y}px)`},{transform:"none"}],{duration:ms("--t-slow"),easing:ease})}
else e.animate([{opacity:0,transform:`translateY(${-ms("--shift")/2}px)`},{opacity:1,transform:"none"}],{duration:ms("--t-large"),easing:ease,delay:60,fill:"backwards"})}},
glide=(go,auto,plain)=>{if(auto)return slip(go);if(plain||!document.startViewTransition||matchMedia("(prefers-reduced-motion:reduce)").matches)return go();
// 앞 전환이 끝나기 전에 새 전환이 오면 브라우저가 앞 것을 건너뛰며 ready 를 AbortError 로 거절한다. 받아 주지 않으면 처리 안 된 오류로 남는다.
// glide 표시는 마지막 전환이 끝날 때만 뗀다(건너뛴 앞 전환의 finished 가 뒤 전환 도중에 떼지 않게)
const h=document.documentElement,n=++glides,off=()=>{if(n===glides)h.classList.remove("glide")};h.classList.add("glide");name();const t=document.startViewTransition(()=>{go();name()});t.ready.catch(()=>{});t.finished.then(off,off);return t.updateCallbackDone},
// 1분 새로 고침이 받은 페이지의 판(<meta name="engram-build">)이 다르면 새 배포·되돌리기다. 바뀐 CSS·스크립트를 받도록 통째로 다시 연다
built=x=>q(x,'meta[name="engram-build"]')?.content,
reload=async(auto,drop,doc)=>{try{const d=doc||await page(),next=d?.querySelector("main"),now=q(document,"main");if(!next||auto&&busy())return;if(auto&&built(d)!==built(document))return location.reload();await glide(()=>{drop?.();
const open=new Map([...now.querySelectorAll("details[id]")].map(x=>[x.id,x.open]));
next.querySelectorAll("details[id]").forEach(x=>{if(open.has(x.id))x.open=open.get(x.id)});
keep(now,next,all("form.add,form.fill,form.evadd,form.many,form.log,form.note,form.pnew,form.pedit,form.iedit,form.wadd,form.wprop,form.nfilf").filter(f=>(f.matches("form.iedit,form.pedit")?q(f,".val[hidden]"):f.matches(":focus-within"))||[...f.querySelectorAll("[name]")].some(x=>x.value!==dv(x))))},auto,!!doc);document.dispatchEvent?.(new Event("engram:reloaded"))}catch{}};
