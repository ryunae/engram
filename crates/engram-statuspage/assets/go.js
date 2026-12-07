// 빠른 열기(2026-11-27, 노트 제목 2026-12-07). ⌘K(맥)나 Ctrl+K, 폰·패드는 아래 탭의 「찾기」로 연다.
// 빈 칸이면 이 기기에서 최근 연 항목과 메뉴의 화면. 글을 치면 화면 이름, 최근 항목, 제목(서버 /go)을 좁히고,
// 그 아래는 그 말로 검색, 같은 제목이 없으면 맨 끝이 「새 노트」. 최근 항목은 이 기기의 localStorage 에만 둔다(서버로 보내지 않는다).
// 화면 목록은 따로 두지 않고 지금 페이지의 메뉴(nav 의 링크)를 읽는다. 다시 누르거나 Escape, 바깥을 누르면 닫힌다.
(()=>{let box=null,seq=0,timer=0,found=[];
const RK="engram:recent",RMAX=12,
store=()=>{try{return typeof localStorage==="object"&&localStorage||null}catch{return null}},
recent=()=>{try{const r=JSON.parse(store()?.getItem(RK)??"[]");return Array.isArray(r)?r.filter(x=>x&&typeof x.h==="string"&&typeof x.t==="string"):[]}catch{return[]}},
remember=()=>{const s=store(),m=/^\/(item|project)\/[0-9]{1,18}$/.test(location.pathname),t=m&&document.querySelector("main h1")?.textContent.trim();
if(!s||!t)return;const h=location.pathname,r=[{h,t:t.slice(0,200)},...recent().filter(x=>x.h!==h)].slice(0,RMAX);try{s.setItem(RK,JSON.stringify(r))}catch{}},
links=()=>{const seen=new Set(),out=[];for(const a of document.querySelectorAll("nav a[href]")){const h=a.getAttribute("href"),t=a.textContent.trim();
if(!t||seen.has(h))continue;seen.add(h);out.push([h,t])}return out},
shut=()=>{const b=box;box=null;clearTimeout(timer);if(b){if(b.open)b.close();b.remove()}},
row=(ul,h,t,note)=>{const li=document.createElement("li"),a=document.createElement("a");a.setAttribute("href",h);a.textContent=t;
if(note){const m=document.createElement("span");m.className="m";m.textContent=note;a.append(m)}li.append(a);ul.append(li)},
draw=keep=>{const q=box.querySelector("input").value.trim(),ul=box.querySelector("ul"),low=q.toLowerCase(),seen=new Set(),rows=[];ul.textContent="";
const add=(h,t,note)=>{if(seen.has(h))return;seen.add(h);rows.push([h,t,note])};
for(const r of recent())if(r.h!==location.pathname&&(!q||r.t.toLowerCase().includes(low)))add(r.h,r.t,"최근");
if(q)for(const f of found)add(f.href,f.title,f.kind==="note"?"":f.kind==="project"?"프로젝트":f.kind==="task"?"할 일":"일정");
for(const[h,t]of links())if(t.toLowerCase().includes(low))add(h,t,"화면");
if(q)add("/search?q="+encodeURIComponent(q),"'"+q+"' 검색","");
if(q&&![...recent(),...found.map(f=>({t:f.title}))].some(r=>r.t.toLowerCase()===low))add("/open?name="+encodeURIComponent(q),"새 노트 '"+q+"'","");
rows.forEach(([h,t,note])=>row(ul,h,t,note));const all=[...ul.querySelectorAll("a")],pick=keep&&all.find(a=>a.getAttribute("href")===keep)||all[0];if(pick)pick.className="on"},
ask=()=>{const q=box.querySelector("input").value.trim(),n=++seq;clearTimeout(timer);if(!q){found=[];return draw()}
draw();timer=setTimeout(()=>fetch("/go?q="+encodeURIComponent(q),{cache:"no-store"}).then(r=>r.ok?r.json():{items:[]}).then(d=>{if(!box||n!==seq)return;const f=Array.isArray(d.items)?d.items:[];if(!f.length&&!found.length)return;
const on=box.querySelector("a.on");found=f;draw(on&&on!==box.querySelector("a")?on.getAttribute("href"):"")}).catch(()=>{}),150)},
move=d=>{const all=[...box.querySelectorAll("a")],i=all.findIndex(a=>a.className==="on");if(!all.length)return;
const n=(i+d+all.length)%all.length;all.forEach((a,k)=>{a.className=k===n?"on":""});const li=all[n].parentNode,ul=li.parentNode,t=li.offsetTop-ul.offsetTop;
if(t<ul.scrollTop)ul.scrollTop=t;else if(t+li.offsetHeight>ul.scrollTop+ul.clientHeight)ul.scrollTop=t+li.offsetHeight-ul.clientHeight},
open=()=>{const was=box&&box.open;shut();if(was)return;found=[];box=document.createElement("dialog");box.className="go";box.setAttribute("aria-label","빠른 열기");
const i=document.createElement("input");i.setAttribute("type","search");i.setAttribute("placeholder","노트 제목, 화면 이름, 검색어");i.setAttribute("aria-label","빠른 열기");i.setAttribute("maxlength","200");
box.append(i,document.createElement("ul"));document.body.append(box);box.showModal();draw();i.addEventListener("input",ask);
box.addEventListener("keydown",e=>{if(e.isComposing)return;if(e.key==="ArrowDown"||e.key==="ArrowUp"){e.preventDefault();move(e.key==="ArrowDown"?1:-1)}
else if(e.key==="Enter"){e.preventDefault();const a=box.querySelector("a.on");if(a)location.assign(a.getAttribute("href"))}});
const d=box;d.addEventListener("close",()=>{if(box===d)shut()});d.addEventListener("click",e=>{if(e.target===d)shut()})};
remember();
// 없는 [[이름]] 을 눌러 온 새 노트 칸(/notes?new=이름): 첫 줄 제목을 채우고 그 아래에서 쓰기 시작한다. 이 기기에 쓰다 만 글이 있으면 그쪽이 먼저다(edit.js)
{const n=location.pathname==="/notes"&&new URLSearchParams(location.search).get("new"),x=n&&n.trim()&&document.querySelector("form.note textarea");
if(x&&!x.value.trim()){x.value="# "+n.trim().replace(/\s+/g," ").slice(0,200)+"\n\n";x.focus();x.setSelectionRange(x.value.length,x.value.length)}}
document.addEventListener("click",e=>{if(e.target.closest?.("button.gobtn")){e.preventDefault();open()}});
document.addEventListener("keydown",e=>{if((e.metaKey||e.ctrlKey)&&!e.altKey&&!e.shiftKey&&e.key.toLowerCase()==="k"){e.preventDefault();open()}})})();
