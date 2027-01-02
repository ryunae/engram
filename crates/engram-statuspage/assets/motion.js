// 움직임과 자리 잡기 공용(2027-01-02). 모든 화면의 머리에 따로 실린다(shell.rs 의 doc). 값은 tokens.css, 모양은 page.css. 움직임 줄이기거나 시험용 DOM 이면 모두 바로 바뀐다.
let turns=0;
// still: 움직임 줄이기거나 시험용 DOM 이면 참이고 그때는 모두 바로 바뀐다. ms, ease: tokens.css 의 시간과 빠르기
const still=()=>typeof matchMedia!=="function"||typeof getComputedStyle!=="function"||matchMedia("(prefers-reduced-motion:reduce)").matches,
token=k=>getComputedStyle(document.documentElement).getPropertyValue(k).trim(),ms=k=>parseFloat(token(k))||0,
// 나무와 목록이 쓰고 남은 폭에 읽는 폭(680px)의 글과 정보 칸(--side-w)이 나란히 설 자리가 있는지. 창 폭에 경계를 두지 않고 남은 폭을 잰다
roomy=()=>{const edge=[...document.querySelectorAll("main>details.ntree,main>aside.nlist")].reduce((x,e)=>Math.max(x,e.getBoundingClientRect().right),0);
return innerWidth-edge>=680+(parseFloat(token("--side-w"))||0)+3*(parseFloat(token("--sp-6"))||0)},
// 끌어 옮기기(2026-11-27): 자리가 바뀐 이웃들이 뚝 옮겨지지 않고 --t-normal 동안 미끄러져 비켜 준다(FLIP). go 가 DOM 을 바꾸고,
// 그 앞뒤 자리 차이만큼 옮겼다가 제자리로 돌린다. 돌려주는 값은 움직인 시간(ms)이고 움직임 줄이기거나 안 움직였으면 0 이다.
// 부르는 쪽은 그동안 다음 자리 바꾸기를 쉰다(움직이는 중인 자리를 읽고 도로 바꾸며 떨지 않게)
flip=(els,go)=>{let a=null,d=0;try{if(!still()){d=ms("--t-normal");if(d)a=els.map(e=>e.getBoundingClientRect())}}catch{a=null}
go();if(!a)return 0;let moved=0;els.forEach((e,i)=>{if(!e.isConnected||typeof e.animate!=="function")return;const b=e.getBoundingClientRect(),x=a[i].left-b.left,y=a[i].top-b.top;
if(!x&&!y)return;moved=1;e.animate([{transform:`translate(${x}px,${y}px)`},{transform:"none"}],{duration:d,easing:token("--ease")||"ease"})});return moved?d:0},
// 칸이 펴지거나 접힐 때 아래 줄이 한 번에 밀리지 않게 높이를 잇는다(2027-01-02).
// stretch: go 가 box 안을 바꾸는 앞뒤 높이를 잇는다. unfold: 방금 넣은 칸 el 을 높이 0 에서 편다. fold: el 을 접은 뒤 then(빼거나 숨기기)을 부른다.
// stay 를 주면 then 뒤에도 접힌 채로 둔다(곧 쪽을 다시 읽을 때). 접는 중에 다시 펴면 then 은 부르지 않는다
fit=(e,a,b,d,how,more)=>{const x=e.animate([{...a,overflow:"clip"},{...b,overflow:"clip"}],{duration:d,easing:token(how)||"ease",...more});x.id="fit";return x},
unfit=e=>e.getAnimations?.().forEach(x=>{if(x.id==="fit")x.cancel()}),moves=e=>!!e&&!still()&&typeof e.animate==="function"&&!/fixed|absolute/.test(getComputedStyle(e).position),
stretch=(box,go)=>{if(!moves(box))return go();const a=box.getBoundingClientRect().height,r=go();unfit(box);const b=box.getBoundingClientRect().height;
if(Math.abs(a-b)>=1)fit(box,{height:a+"px",minHeight:0},{height:b+"px",minHeight:0},ms(b>a?"--t-slow":"--t-normal"),"--ease");return r},
// 높이 0 일 때의 모양. 부모의 줄 사이(gap)와 겹친 여백까지 재서, 넣거나 뺀 순간에 그만큼 튀지 않게 한다
flat=e=>{const p=e.parentElement,h=e.getBoundingClientRect().height,a=p.getBoundingClientRect().height,d=e.style.display;e.style.display="none";const rest=a-p.getBoundingClientRect().height-h;e.style.display=d;
return[{height:h+"px"},{height:0,minHeight:0,paddingBlock:0,borderBlockWidth:0,marginBlock:`0 ${h?-Math.max(0,rest-(parseFloat(getComputedStyle(e).marginTop)||0)-(parseFloat(getComputedStyle(e).marginBottom)||0)):0}px`}]},
unfold=e=>{if(!moves(e))return;unfit(e);const[on,off]=flat(e);fit(e,{...off,opacity:0},{...on,opacity:1},ms("--t-slow"),"--ease")},
fold=(e,then,stay)=>{if(!moves(e))return then();if(e.inert)return;unfit(e);e.inert=true;const[on,off]=flat(e),x=fit(e,{...on,opacity:1},{...off,opacity:0},ms("--t-normal"),"--ease-exit",{fill:"forwards"});
x.finished.then(()=>{then();if(!stay){unfit(e);e.inert=false}},()=>{e.inert=false})},
// 끝내기(움직임 「나」)를 할 일이 아닌 줄에도 쓴다: 누른 단추가 톡 차고, 버리는 것(drop)은 제목에 줄이 그어진다(page.css 의 data-ended). --t-linger 만큼 머문 뒤 돌아온다
ended=(row,b,drop)=>{row.dataset.ended=drop?"drop":"keep";b?.classList.add("hit");return still()?Promise.resolve():new Promise(r=>setTimeout(r,ms("--t-linger")))},
// 쪽을 옮기지 않고 글만 바꿔 끼우는 넓은 화면(노트 목록의 미리 읽기 칸, 목록 곁의 노트 한 장)의 「가」: 목록과 나무는 그대로 있고 글 칸만 옅어졌다가 올라오며 나타난다(page.css 의 .turn)
turn=go=>{if(still()||!document.startViewTransition)return go();const h=document.documentElement,n=++turns,off=()=>{if(n===turns)h.classList.remove("turn")};h.classList.add("turn");
const t=document.startViewTransition(go);t.ready.catch(()=>{});t.finished.then(off,off);return t.updateCallbackDone};
// 쪽 사이(2026-12-29, 새 화면 움직임 「가」를 옮김. 2027-01-02 에 모든 목록으로 넓힘): 목록 줄에서 한 건 화면(항목, 프로젝트와 사람, 회계 내역, 봇 묶음, 원고)으로 가면
// 누른 줄의 이름이 그 화면의 제목 자리로 이어지고 나머지는 올라오며 나타난다(.ga, --t-large). 돌아오면 거꾸로 간다. 메뉴로 옮길 때는 여기 걸리지 않아 0.15초 그대로다.
// 이름은 두 쪽 다 .vt 를 붙여 준다(page.css 의 vt-title). 이름이 둘이면 브라우저가 전환을 통째로 건너뛰므로 쪽마다 하나(누른 줄, 없으면 제목)만 붙인다.
// 노트 곁 목록(.nlist)은 두 쪽에 다 있어 제자리에 두고 줄로 치지 않는다.
// 일정 화면(2027-01-02)의 날짜나 일정, 목록의 일정을 누르면 같은 달력이 다시 온다. 누른 일정의 이름이 펼친 일정의 이름 자리로 이어지고, 목록이 달력 옆에 선 화면에서는
// 달력이 그대로 있고(보던 높이도) 목록만 바뀐다(.turn). 목록이 짧은 날이라 쪽이 짧아지면 모자란 만큼만 아래를 비워 보던 높이를 지킨다(keep. 쪽이 창보다 짧으면 첫 번에는 창을 채우는 데 쓰여 한 번 더 잰다). 달이나 주를 넘기는 단추는 여기 걸리지 않는다
{const ONE=/^\/(?:item|project|ledger\/txn|sets|write)\/\d+$/,FROM="engram-from",TO="engram-to",CAL="engram-cal",root=document.documentElement,
head=()=>ONE.test(location.pathname)?document.querySelector(location.pathname.startsWith("/ledger/")?"main .ltxn>.card>h2":"main h1"):null,
row=a=>{try{const u=new URL(a.href);return u.origin===location.origin&&ONE.test(u.pathname)&&a.closest("main li")&&!a.closest(".nlist")?u.pathname:""}catch{return""}},
text=a=>a.querySelector(".lt,.lw>b")||a,mark=x=>x.classList.add("vt"),take=k=>{try{const v=sessionStorage.getItem(k);sessionStorage.removeItem(k);return v}catch{return null}},
cal=a=>{try{return location.pathname==="/events"&&!!a?.closest("main .calv>:is(.cal,.evdays)")&&new URL(a.href).pathname==="/events"}catch{return false}},
beside=()=>{const[c,l]=["cal","evdays"].map(x=>document.querySelector("main .calv>."+x)?.getBoundingClientRect());return!!c&&!!l&&l.left>=c.right},
keep=y=>{scrollTo(0,y);const c=document.querySelector("main .calv");for(let i=0;i<2&&scrollY<y;i++){c.style.paddingBottom=parseFloat(getComputedStyle(c).paddingBottom)+y-scrollY+"px";scrollTo(0,y)}},
wipe=()=>{root.classList.remove("ga","turn");document.querySelectorAll(".vt").forEach(x=>x.classList.remove("vt"))};
let hit=null;addEventListener("click",e=>{hit=e.target?.closest?.("a[href]")||null},{capture:true});
addEventListener("pageswap",e=>{if(cal(hit)){const ev=hit.matches(".ev")?hit:hit.matches(".evt")?hit.lastElementChild:null;try{sessionStorage.setItem(CAL,(ev?"1 ":"0 ")+scrollY)}catch{}
if(e.viewTransition){root.classList.add("ga");if(beside())root.classList.add("turn");if(ev)mark(ev)}return}
const to=hit?row(hit):"",h=to?text(hit):head();try{sessionStorage.setItem(FROM,location.pathname);to?sessionStorage.setItem(TO,to):sessionStorage.removeItem(TO)}catch{}if(e.viewTransition&&h){mark(h);root.classList.add("ga")}});
addEventListener("pagereveal",e=>{const day=location.pathname==="/events"?take(CAL):null;if(day){const[ev,y]=day.split(" "),side=beside(),on=ev==="1"&&document.querySelector("main .evl>li.on>.evt")?.lastElementChild;if(side)keep(+y);
if(e.viewTransition){root.classList.add("ga");if(side)root.classList.add("turn");if(on)mark(on);e.viewTransition.finished.then(wipe,wipe)}return}
const from=take(FROM),on=take(TO)===location.pathname,t=e.viewTransition;if(!t)return;
const a=!on&&ONE.test(from||"")&&[...document.querySelectorAll("main li a[href]")].find(x=>{const r=x.getBoundingClientRect();return r.width>0&&r.bottom>0&&r.top<innerHeight&&row(x)===from}),h=a?text(a):head();
if(h)mark(h);if(on||a)root.classList.add("ga");t.finished.then(wipe,wipe)});
addEventListener("pageshow",e=>{if(e.persisted)wipe()})}
// 본문 그림의 자리(2027-01-02): 서버가 적어 준 가로세로(data-w, data-h, src/pics.rs)로 그림이 오기 전에 같은 비율과 높이를 비워 둔다. 글이 나중에 들어오는 칸(미리 읽기, 노트 바꿔 끼우기)도 그려지기 전에 잡힌다.
// 폭은 그림이 온 뒤와 같다: 적은 너비(없으면 제 너비), 칸 폭, 화면 높이의 80%(compose.css 의 max-height) 가운데 작은 것. 칸 모양이 정해진 묶음과 커버, 갤러리는 뺀다
if(document.nodeType===9)new MutationObserver(()=>{for(const i of document.querySelectorAll(".md img[data-w]:not([style])")){if(i.closest("p.pics:not(.n1),p.cover,.bx-gallery")){i.removeAttribute("data-w");continue}
const k=i.dataset.w/i.dataset.h,w=i.getAttribute("width")||i.dataset.w;i.style.aspectRatio=k;i.style.width=`min(${/%$/.test(w)?w:w+"px"},100%,${80*k}vh)`}}).observe(document,{childList:true,subtree:true});
