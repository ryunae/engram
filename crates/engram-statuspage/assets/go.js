// 빠른 열기(2026-11-27, 노트 제목 2026-12-07). ⌘K(맥)나 Ctrl+K, 폰·패드는 아래 탭의 「찾기」로 연다.
// 빈 칸이면 이 기기에서 최근 연 항목과 메뉴의 화면. 글을 치면 화면 이름, 최근 항목, 제목(서버 /go)을 좁히고,
// 그 아래는 그 말로 검색, 같은 제목이 없으면 맨 끝이 「새 노트」. 최근 항목은 이 기기의 localStorage 에만 둔다(서버로 보내지 않는다).
// 화면 목록은 따로 두지 않고 지금 페이지의 메뉴(nav 의 링크)를 읽는다. 다시 누르거나 Escape, 바깥을 누르면 닫힌다.
// 줄(2026-12-20): 앞에 종류 아이콘, 제목 아래 본문 한 줄, 오른쪽에 사는 곳(프로젝트나 영역). 「#태그」 로 시작하면 그 태그의 노트만(뒤에 말을 더하면 그 안에서 찾는다),
// 「>」 로 시작하면 화면과 동작만 보인다. ⇧Enter 는 친 말을 제목으로 편집기(/notes/new)를 바로 연다(#태그 는 태그로 고른 채). ⌥N 은 어디서나 새 노트 편집기다.
(()=>{let box=null,seq=0,timer=0,found=[];
const RK="engram:recent",RMAX=12,
store=()=>{try{return typeof localStorage==="object"&&localStorage||null}catch{return null}},
recent=()=>{try{const r=JSON.parse(store()?.getItem(RK)??"[]");return Array.isArray(r)?r.filter(x=>x&&typeof x.h==="string"&&typeof x.t==="string"):[]}catch{return[]}},
remember=()=>{const s=store(),m=/^\/(item|project)\/[0-9]{1,18}$/.test(location.pathname),t=m&&document.querySelector("main h1")?.textContent.trim();
if(!s||!t)return;const h=location.pathname,r=[{h,t:t.slice(0,200)},...recent().filter(x=>x.h!==h)].slice(0,RMAX);try{s.setItem(RK,JSON.stringify(r))}catch{}},
links=()=>{const seen=new Set(),out=[];for(const a of document.querySelectorAll("nav a[href]")){const h=a.getAttribute("href"),t=a.textContent.trim();
if(!t||seen.has(h))continue;seen.add(h);out.push([h,t,a.querySelector("use")?.getAttribute("href")?.slice(3)])}return out},
shut=()=>{const b=box;box=null;clearTimeout(timer);if(b){if(b.open)b.close();b.remove()}},
NS="http://www.w3.org/2000/svg",ICON={note:"file-text",project:"folder",task:"list-todo",event:"calendar",tag:"tag"},
span=(c,t)=>{const x=document.createElement("span");x.className=c;x.textContent=t;return x},
row=(ul,h,t,note,ic,line)=>{const li=document.createElement("li"),a=document.createElement("a"),v=document.createElementNS(NS,"svg"),u=document.createElementNS(NS,"use"),b=span("t","");a.setAttribute("href",h);
v.setAttribute("class","i");v.setAttribute("aria-hidden","true");u.setAttribute("href","#i-"+ic);v.append(u);b.append(span("n",t));if(line)b.append(span("l",line));a.append(v,b);
if(note)a.append(span("m",note));li.append(a);ul.append(li)},
// 친 말을 가른다: 「>」 면 화면·동작만(cmd), 「#」 이면 # 낱말은 태그·나머지는 찾을 말(서버 /go 와 같은 규칙)
parse=q=>{const cmd=q[0]===">",tag=q[0]==="#",w=q.split(/\s+/).filter(Boolean);
return{cmd,tag,low:(cmd?q.slice(1).trim():q).toLowerCase(),tags:tag?w.filter(x=>x[0]==="#").map(x=>x.replace(/^#+/,"")).filter(Boolean):[],words:tag?w.filter(x=>x[0]!=="#").join(" "):cmd?"":q}},
// 새 노트 편집기 주소. 제목은 # 뒤에 실어 편집기가 첫 줄로 넣는다(compose.js 의 clip, 쓰던 글이 있으면 그 뒤에 잇는다)
fresh=q=>{const p=parse(q);return"/notes/new"+(p.tags.length?"?"+p.tags.map(x=>"tag="+encodeURIComponent(x)).join("&"):"")+(p.words?"#title="+encodeURIComponent(p.words):"")},
// 같은 화면에서 # 만 바뀌면 브라우저가 새로 읽지 않는다. 그때는 다시 읽어 편집기가 제목을 받게 한다
visit=h=>{const same=h.includes("#")&&h.split("#")[0]===location.pathname+location.search;location.assign(h);if(same)location.reload()},
draw=keep=>{const q=box.querySelector("input").value.trim(),ul=box.querySelector("ul"),{cmd,tag,low}=parse(q),seen=new Set(),rows=[];ul.textContent="";
const add=(h,t,note,ic,line)=>{if(seen.has(h))return;seen.add(h);rows.push([h,t,note,ic,line])};
if(!cmd&&!tag)for(const r of recent())if(r.h!==location.pathname&&(!q||r.t.toLowerCase().includes(low)))add(r.h,r.t,"최근",r.h[1]==="p"?"folder":"file-text");
if(q&&!cmd)for(const f of found)add(f.href,f.title,f.home||(f.kind==="project"?"프로젝트":f.kind==="task"?"할 일":f.kind==="event"?"일정":""),ICON[f.kind]||"file-text",f.line);
if(!tag)for(const[h,t,ic]of links())if(t.toLowerCase().includes(low))add(h,t,"화면",ic||"chevron-right");
if(cmd&&"새 노트".includes(low))add("/notes/new","새 노트","Option+N","plus");
if(q&&!cmd&&!tag)add("/search?q="+encodeURIComponent(q),"'"+q+"' 검색","","search");
if(q&&!cmd&&!tag&&![...recent(),...found.map(f=>({t:f.title}))].some(r=>r.t.toLowerCase()===low))add(fresh(q),"새 노트 '"+q+"'","Shift+Enter","plus");
rows.forEach(r=>row(ul,...r));const all=[...ul.querySelectorAll("a")],pick=keep&&all.find(a=>a.getAttribute("href")===keep)||all[0];if(pick)pick.className="on"},
ask=()=>{const q=box.querySelector("input").value.trim(),n=++seq;clearTimeout(timer);if(!q||q[0]===">"){found=[];return draw()}
draw();timer=setTimeout(()=>fetch("/go?q="+encodeURIComponent(q),{cache:"no-store"}).then(r=>r.ok?r.json():{items:[]}).then(d=>{if(!box||n!==seq)return;const f=Array.isArray(d.items)?d.items:[];if(!f.length&&!found.length)return;
const on=box.querySelector("a.on");found=f;draw(on&&on!==box.querySelector("a")?on.getAttribute("href"):"")}).catch(()=>{}),150)},
move=d=>{const all=[...box.querySelectorAll("a")],i=all.findIndex(a=>a.className==="on");if(!all.length)return;
const n=(i+d+all.length)%all.length;all.forEach((a,k)=>{a.className=k===n?"on":""});const li=all[n].parentNode,ul=li.parentNode,t=li.offsetTop-ul.offsetTop;
if(t<ul.scrollTop)ul.scrollTop=t;else if(t+li.offsetHeight>ul.scrollTop+ul.clientHeight)ul.scrollTop=t+li.offsetHeight-ul.clientHeight},
open=()=>{const was=box&&box.open;shut();if(was)return;found=[];box=document.createElement("dialog");box.className="go";box.setAttribute("aria-label","빠른 열기");
const i=document.createElement("input");i.setAttribute("type","search");i.setAttribute("placeholder","제목, #태그, >화면 | Shift+Enter 새 노트");i.setAttribute("aria-label","빠른 열기");i.setAttribute("maxlength","200");
box.append(i,document.createElement("ul"));document.body.append(box);box.showModal();draw();i.addEventListener("input",ask);
box.addEventListener("keydown",e=>{if(e.isComposing)return;if(e.key==="ArrowDown"||e.key==="ArrowUp"){e.preventDefault();move(e.key==="ArrowDown"?1:-1)}
else if(e.key==="Enter"){e.preventDefault();const a=box.querySelector("a.on"),v=box.querySelector("input").value.trim();if(e.shiftKey&&v[0]!==">")visit(fresh(v));else if(a)visit(a.getAttribute("href"))}});
const d=box;d.addEventListener("close",()=>{if(box===d)shut()});d.addEventListener("click",e=>{if(e.target===d)shut()})};
remember();
// 없는 [[이름]] 을 눌러 온 새 노트 칸(/notes?new=이름): 첫 줄 제목을 채우고 그 아래에서 쓰기 시작한다. 이 기기에 쓰다 만 글이 있으면 그쪽이 먼저다(edit.js)
{const n=location.pathname==="/notes"&&new URLSearchParams(location.search).get("new"),x=n&&n.trim()&&document.querySelector("form.note textarea");
if(x&&!x.value.trim()){x.value="# "+n.trim().replace(/\s+/g," ").slice(0,200)+"\n\n";x.focus();x.setSelectionRange(x.value.length,x.value.length)}}
document.addEventListener("click",e=>{if(e.target.closest?.("button.gobtn")){e.preventDefault();open()}});
document.addEventListener("keydown",e=>{if((e.metaKey||e.ctrlKey)&&!e.altKey&&!e.shiftKey&&e.key.toLowerCase()==="k"){e.preventDefault();open()}
// ⌥N: 새 노트 편집기. 맥에서는 ⌥N 이 글자(˜)를 만들어 key 가 달라지므로 자리(code)로 본다. 이미 편집기면 그대로 둔다
else if(e.altKey&&!e.metaKey&&!e.ctrlKey&&!e.shiftKey&&e.code==="KeyN"&&!e.isComposing){e.preventDefault();if(location.pathname!=="/notes/new")location.assign("/notes/new")}})})();
