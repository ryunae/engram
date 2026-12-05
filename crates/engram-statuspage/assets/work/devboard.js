// 개발 보드: 저장소 하나의 작업판을 artiboard 배치로 그린다(막대 → 지금 → 최근 활동, 칸반, 선후 그래프). 읽기만 한다.
// 자료는 페이지의 dbdata 이고 1분마다 /dev.json 으로 다시 받는다. 일을 바꾸는 요청은 보내지 않는다.
(()=>{
const root=document.getElementById("db");if(!root)return;
const $=s=>document.querySelector(s);
const esc=s=>String(s==null?"":s).replace(/[&<>"]/g,m=>({"&":"&amp;","<":"&lt;",">":"&gt;",'"':"&quot;"}[m]));
const store={get:k=>{try{return localStorage.getItem(k)}catch{return null}},set:(k,v)=>{try{localStorage.setItem(k,v)}catch{}}};
let D=JSON.parse($("#dbdata").textContent),VIEW="doc",SEL=null,FIND="",NEWONLY=false,SHOWN=20;
const REPO=D.repo;
const SEEN=+store.get("db-seen:"+REPO)||0;
const leave=()=>{if(REPO)store.set("db-seen:"+REPO,String(Date.now()))};
addEventListener("pagehide",leave);document.addEventListener("visibilitychange",()=>{if(document.hidden)leave()});

// 작업판 단계 -> 보드 칸. 할 일 = ready, waiting, 진행 = doing, expired, 검토, 막힘, 끝남
const stageOf=t=>t.stage==="ready"||t.stage==="waiting"?"todo":t.stage==="doing"||t.stage==="expired"?"doing":t.stage;
const STAGE_NAME={todo:"할 일",doing:"진행",review:"검토",blocked:"막힘",done:"끝남"};
const WORD={ready:"할 수 있음",waiting:"대기",doing:"진행",expired:"만료",review:"검토",blocked:"막힘",done:"끝남",cancelled:"취소"};
const BAR=["done","review","doing","blocked","todo"];
const TODAY=(()=>{const d=new Date(),z=n=>String(n).padStart(2,"0");return`${d.getFullYear()}-${z(d.getMonth()+1)}-${z(d.getDate())}`})();
const open=t=>t.status!=="done"&&t.status!=="cancelled";
const isLate=t=>open(t)&&!!t.day&&t.day<TODAY;
const items=()=>(D.board&&D.board.items)||[];
const byId=id=>items().find(t=>t.id===id);
const logOf=id=>((D.board&&D.board.logs)||[]).find(l=>l.task===id);
// 새 것: 마지막으로 본 때보다 뒤에 작업일지가 붙었거나 일이 바뀐 것
const changedAt=id=>{const l=logOf(id),c=((D.board&&D.board.changed)||{})[id];return Math.max(l?Date.parse(l.at):0,c?Date.parse(c):0)};
const isNew=id=>!!SEEN&&changedAt(id)>SEEN;
const ago=ms=>{const m=Math.max(0,Math.round((Date.now()-ms)/60000));return m<1?"방금":m<60?m+"분 전":m<1440?Math.floor(m/60)+"시간 전":Math.floor(m/1440)+"일 전"};
const dayWord=d=>d===TODAY?"오늘":d.slice(5).replace("-","/").replace(/^0/,"");
const prOf=t=>/^https?:\/\//.test((t.props||{}).pr||"")?t.props.pr:"";
const who=t=>t.assignee||(t.props||{}).for||"";
// 막힌 일의 종류(작업 칸 kind): hold 는 보류, decision 은 결정 대기, 없거나 모르는 값은 그냥 막힘
const KIND={hold:["보류","hold","미룬 이유"],decision:["결정 대기","decision","정할 것"]};
const blockOf=t=>(t.stage==="blocked"&&KIND[(t.props||{}).kind])||["막힘","blocked","막힌 이유"];
const unlocks=t=>items().filter(x=>open(x)&&x.deps.includes(t.id)).map(x=>x.id);

function bar(){
 const c=(D.board&&D.board.counts)||{todo:0,doing:0,review:0,blocked:0,done:0},all=BAR.reduce((n,k)=>n+(c[k]||0),0);
 // 칸 너비는 style 속성으로 못 준다(페이지 보안 정책). render 가 그린 뒤 data-n 으로 맞춘다
 const segs=BAR.map(k=>`<i class="seg s-${k}" data-n="${c[k]||0}"></i>`).join("");
 const legend=BAR.map(k=>`<span data-stage="${k}"><i class="dot s-${k}"></i>${STAGE_NAME[k]} ${c[k]||0}</span>`).join("");
 // 마지막 변경: 가장 새 작업일지, 없으면 가장 새로 머지된 날
 const logs=(D.board&&D.board.logs)||[],lastAt=logs.length?Date.parse(logs[0].at):(D.merged||[]).length?(m=>m.t?m.t*1000:Date.parse(m.day+"T00:00:00+09:00"))(D.merged[D.merged.length-1]):0;
 const head=`<p id="dbhead" class="m">일 ${all}개 | 끝남 ${c.done||0}${lastAt?" | 마지막 변경 "+ago(lastAt):""}</p>`;
 return`${head}<div id="dbbar"><div class="segs">${all?segs:'<i class="seg"></i>'}</div><div class="legend">${legend}</div></div>`;
}
function tools(){
 const tab=(k,n,key)=>`<button type="button" data-view="${k}"${VIEW===k?' aria-current="page"':""}>${n}<kbd>${key}</kbd></button>`;
 return`<div class="dbtools"><div class="dbtabs">${tab("doc","문서",1)}${tab("kanban","칸반",2)}${tab("graph","선후 그래프",3)}</div>
 <input id="dbfind" type="search" placeholder="#번호, 제목, 담당 찾기" aria-label="찾기" value="${esc(FIND)}">
 <button type="button" id="dbnewonly" aria-pressed="${NEWONLY}">${SEEN?"새로 생긴 것만":"새로 생긴 것 없음"}</button></div>`;
}
// 한 줄: 딱지 | #번호 | 제목 | 오른쪽 덧말
function line(t,badge,cls,right){
 return`<li data-id="${t.id}" class="${cls}${isLate(t)?" late":""}${isNew(t.id)?" new":""}" tabindex="0">${badge?`<span class="badge ${cls}">${esc(badge)}</span>`:""}<span class="key">#${t.id}</span><b>${esc(t.title)}</b><span class="right">${right}</span></li>`;
}
function now(){
 const all=items().filter(open),late=all.filter(isLate);
 const n=k=>all.filter(t=>stageOf(t)===k).length;
 const head=[`진행 ${n("doing")}`,`검토 ${n("review")}`,`막힘 ${n("blocked")}`,late.length&&`기한 지남 ${late.length}`].filter(Boolean).join(" | ");
 const people=new Map();
 for(const t of all){const w=who(t);if(stageOf(t)==="todo"||!w)continue;const p=people.get(w)||{doing:0,blocked:0,review:0};const s=stageOf(t);if(s in p)p[s]++;people.set(w,p)}
 const free=all.filter(t=>stageOf(t)==="todo"&&!who(t)).length;
 const chips=[...people].map(([k,p])=>`<span class="dbchip"><b>${esc(k)}</b> ${[p.doing&&"진행 "+p.doing,p.review&&"검토 "+p.review,p.blocked&&"막힘 "+p.blocked].filter(Boolean).join(" | ")}</span>`).join("")+(free?`<span class="dbchip"><b>담당 없음</b> ${free}</span>`:"");
 const pr=t=>prOf(t)?`<a class="pr" href="${esc(prOf(t))}" target="_blank" rel="noopener">PR</a>`:"";
 const attn=[
  ...all.filter(t=>t.stage==="blocked").map(t=>line(t,blockOf(t)[0],blockOf(t)[1],esc((t.props||{}).blocked_on||"")+(who(t)?" | "+esc(who(t)):""))),
  ...late.filter(t=>t.stage!=="blocked").map(t=>line(t,"기한 지남","late",`기한 ${esc(dayWord(t.day))}`)),
  ...all.filter(t=>t.stage==="expired").map(t=>line(t,"만료","expired",`${esc(who(t))} | 잡기 시간이 끝났어요`)),
  ...all.filter(t=>t.stage==="review").map(t=>line(t,"검토","review",`${esc(who(t))} ${pr(t)}`))
 ];
 const ready=all.filter(t=>t.stage==="ready"&&!t.assignee).map(t=>{const u=unlocks(t);return line(t,"","ready",[u.length&&`끝나면 ${u.map(i=>"#"+i).join(", ")} 이 풀려요`,(t.props||{}).for&&"맡길 봇 "+esc(t.props.for)].filter(Boolean).join(" | "))});
 return`<section id="dbnow"><h2>지금 <small>${head}</small></h2><div class="chips">${chips}</div>
 <h3>손봐야 할 것 <small>${attn.length}</small></h3>${attn.length?"":'<p class="m">손봐야 할 것이 없어요</p>'}<ul id="dbattn" class="rows">${attn.join("")}</ul>
 <h3>바로 잡을 수 있는 것 <small>${ready.length}</small></h3>${ready.length?"":'<p class="m">바로 잡을 수 있는 일이 없어요</p>'}<ul id="dbready" class="rows">${ready.join("")}</ul></section>`;
}
// 최근 활동: 일마다 마지막 작업일지와 머지된 PR 을 시간 차례로. 머지는 머지 시각(t)으로 친다
function activity(){
 const logs=((D.board&&D.board.logs)||[]).map(l=>({at:Date.parse(l.at),l})),merged=(D.merged||[]).map(m=>({at:m.t?m.t*1000:Date.parse(m.day+"T00:00:00+09:00"),m}));
 const rows=[...logs,...merged].sort((a,b)=>b.at-a.at);
 const html=rows.slice(0,SHOWN).map(r=>{
  if(r.m)return`<li class="merge${SEEN&&r.at>SEEN?" new":""}"><span class="when">${esc(dayWord(r.m.day))}</span><span class="badge merge">머지</span><b>${esc(r.m.title)}</b></li>`;
  const t=byId(r.l.task)||{id:r.l.task,title:r.l.title||"",stage:""};   // 보드는 300개까지라 그 밖 일은 글에 실린 제목을 쓴다
  return`<li data-id="${t.id}" class="${SEEN&&r.at>SEEN?"new":""}" tabindex="0"><span class="when">${esc(ago(r.at))}</span><span class="key">#${t.id}</span><b>${esc(t.title)}</b><span class="tag">${esc(WORD[t.stage]||"")}</span><span class="tag">${esc(r.l.by)}</span><p>${esc(r.l.text)}</p></li>`;
 }).join("");
 const more=rows.length>SHOWN?`<button type="button" id="dbmore">더 보기 ${rows.length-SHOWN}</button>`:"";
 return`<section><h2>최근 활동 <small>${rows.length}</small></h2>${html?"":'<p class="m">최근 활동이 없어요</p>'}<ul id="dbact" class="rows act">${html}</ul>${more}</section>`;
}
// 칸반: 칸마다 머리에 막대와 같은 수. 끝남은 최근 것만 보이고 나머지는 '외 N'
const KANBAN=["todo","doing","review","blocked","done"],DONE_CARDS=12;
function kanban(){
 const c=D.board.counts||{};
 const cols=KANBAN.map(k=>{
  let mine=items().filter(t=>t.status!=="cancelled"&&stageOf(t)===k);
  if(k==="done")mine=mine.slice(0,DONE_CARDS);
  const more=Math.max(0,(c[k]||0)-mine.length);   // 보드는 300개까지라 어느 칸이든 수가 넘칠 수 있다
  const cards=mine.map(t=>{
   const waits=(t.waiting||[]).length?`#${t.waiting[0]} 기다림${t.waiting.length>1?" +"+(t.waiting.length-1):""}`:"";
   const right=t.stage==="blocked"?(t.props||{}).blocked_on||who(t):who(t)||waits||(prOf(t)?"PR":"");
   const kind=t.stage==="blocked"&&KIND[(t.props||{}).kind];
   return`<li data-id="${t.id}" class="${isLate(t)?"late":""}${isNew(t.id)?" new":""}" tabindex="0"><span class="key">#${t.id}${t.stage==="expired"?" | 만료":""}${kind?" | "+kind[0]:""}</span><span class="right">${esc(right)}${isLate(t)?" | 기한 지남":""}</span><b>${esc(t.title)}</b></li>`;
  }).join("");
  return`<div class="kcol" data-col="${k}"><h3><i class="dot s-${k}"></i>${STAGE_NAME[k]} ${c[k]||0}</h3><ul class="kcards">${cards}</ul>${more?`<p class="m">외 ${more}</p>`:""}</div>`;
 }).join("");
 return`<div id="dbkanban">${cols}</div>`;
}
// 선후 그래프: 선행이 없는 일이 1단계, 그 뒤는 가장 깊은 선행의 다음 단계. 선은 선행만, 앞 일 -> 뒤 일.
// 선후가 하나도 없는 남은 일은 단계에 섞지 않고 '선후 없는 일'로 접는다. 판 밖의 열린 선행은 흐린 카드로 1단계에 선다.
// 단계 계산은 여기 하나다(캔버스의 흐름 보기는 걷었다).
let GRAPH=null;
function graph(){
 const ghosts=((D.board.outside)||[]).filter(open).map(o=>({...o,deps:[],ghost:true,stage:"outside"}));
 const nodes=[...items().filter(t=>t.status!=="cancelled"),...ghosts],by=new Map(nodes.map(t=>[t.id,t]));
 const tied=new Set();for(const t of nodes)for(const d of t.deps)if(by.has(d)){tied.add(t.id);tied.add(d)}
 const placed=nodes.filter(t=>tied.has(t.id)),loose=nodes.filter(t=>!tied.has(t.id)&&open(t)&&!t.ghost);
 const depth=new Map(),walking=new Set();
 const dep=t=>{if(depth.has(t.id))return depth.get(t.id);walking.add(t.id);let k=1;for(const d of t.deps){const p=by.get(d);if(p&&!walking.has(d))k=Math.max(k,dep(p)+1)}walking.delete(t.id);depth.set(t.id,k);return k};
 placed.forEach(dep);
 // 남은 사슬: 끝낸 일은 0, 남은 일은 1 + 앞 일 값의 최대. 값이 가장 큰 일(같으면 번호가 작은 일)에서 거슬러 올라간다
 const left=new Map();
 for(const t of[...placed].sort((a,b)=>depth.get(a.id)-depth.get(b.id)))left.set(t.id,open(t)?1+Math.max(0,...t.deps.filter(d=>left.has(d)).map(d=>left.get(d))):0);
 let t=[...placed].sort((a,b)=>left.get(b.id)-left.get(a.id)||a.id-b.id)[0];const chain=[];
 while(t&&left.get(t.id)){chain.unshift(t.id);const v=left.get(t.id)-1;t=v?by.get(t.deps.filter(d=>left.get(d)===v).sort((a,b)=>a-b)[0]):null}
 GRAPH={placed,by};
 const top=Math.max(0,...placed.map(t=>depth.get(t.id)));
 let steps="";
 for(let k=1;k<=top;k++){
  const mine=placed.filter(t=>depth.get(t.id)===k).sort((a,b)=>a.id-b.id),real=mine.filter(t=>!t.ghost);
  const cards=mine.map(t=>`<li data-id="${t.id}" class="${t.ghost?"ghost":stageOf(t)==="done"?"done":""}${chain.includes(t.id)?" chain":""}" tabindex="0"><span class="key">#${t.id} | ${esc(t.ghost?"밖의 선행":WORD[t.stage]||"")}</span><b>${esc(t.title)}</b><span class="right">${esc(who(t))}</span></li>`).join("");
  steps+=`<div class="gstep" data-step="${k}"><h3>${k}단계 <small>${real.filter(t=>stageOf(t)==="done").length}/${real.length} 끝남</small></h3><ul>${cards}</ul></div>`;
 }
 const sentence=chain.length>1?`남은 최장 사슬 ${chain.length}단계: ${chain.map(i=>"#"+i).join(" -> ")}`:placed.length?"":"아직 선후로 이어진 일이 없어요. 일을 만들 때 --after 로 앞 일을 남기면 여기 선다.";
 const box=loose.length?`<details class="loose"><summary>선후 없는 일 ${loose.length}</summary><ul class="rows">${loose.map(t=>line(t,"","",esc(who(t)))).join("")}</ul></details>`:"";
 return`<div id="dbgraph"><p id="dbchain">${esc(sentence)}</p><div class="gwrap"><svg class="glines" aria-hidden="true"></svg><div class="gsteps">${steps}</div></div>${box}</div>`;
}
// 그린 뒤 카드 자리를 재서 선을 긋는다. 카드 오른쪽 가운데에서 다음 카드 왼쪽 가운데로
function drawGraph(){
 const wrap=root.querySelector("#dbgraph .gwrap");if(!wrap||!GRAPH)return;
 const svg=wrap.querySelector("svg"),o=wrap.getBoundingClientRect(),box=id=>{const n=wrap.querySelector(`li[data-id="${id}"]`);return n&&n.getBoundingClientRect()};
 svg.setAttribute("width",wrap.scrollWidth);svg.setAttribute("height",wrap.scrollHeight);
 let h="";
 for(const t of GRAPH.placed)for(const d of t.deps){
  const a=box(d),b=box(t.id);if(!a||!b)continue;
  const x1=a.right-o.left,y1=a.top+a.height/2-o.top,x2=b.left-o.left-2,y2=b.top+b.height/2-o.top,mx=(x1+x2)/2;
  h+=`<path class="a" data-ends="${d} ${t.id}" d="M${x1} ${y1}C${mx} ${y1},${mx} ${y2},${x2} ${y2}"/>`;
 }
 svg.innerHTML=h;
}
// 카드에 올리면 그 일의 앞뒤만 남기고 흐리게 한다
function focusGraph(id){
 if(!GRAPH)return;
 let keep=null;
 if(id!=null){
  keep=new Set([id]);
  const up=[id];while(up.length){const t=GRAPH.by.get(up.pop());for(const d of t?t.deps:[])if(!keep.has(d)){keep.add(d);up.push(d)}}
  const down=[id];while(down.length){const v=down.pop();for(const t of GRAPH.placed)if(t.deps.includes(v)&&!keep.has(t.id)){keep.add(t.id);down.push(t.id)}}
 }
 for(const n of root.querySelectorAll("#dbgraph [data-step] li"))n.classList.toggle("dim",!!keep&&!keep.has(+n.dataset.id));
 for(const p of root.querySelectorAll("#dbgraph path.a")){const[a,b]=p.dataset.ends.split(" ").map(Number);p.classList.toggle("dim",!!keep&&!(keep.has(a)&&keep.has(b)))}
}
function side(){
 const box=$("#dbside");if(!box)return;
 const t=SEL&&byId(SEL);
 if(!t){box.hidden=true;return}
 const l=logOf(t.id),u=unlocks(t),pr=prOf(t);
 box.innerHTML=`<button type="button" class="close" aria-label="닫기"><svg class="i" aria-hidden="true"><use href="#i-x"/></svg></button><p class="m">#${t.id} | ${esc(t.stage==="blocked"?blockOf(t)[0]:WORD[t.stage]||t.stage)}${who(t)?" | "+esc(who(t)):""}</p><h3>${esc(t.title)}</h3>
 ${(t.props||{}).blocked_on?`<p class="why${t.stage==="blocked"&&t.props.kind==="hold"?" hold":""}">${blockOf(t)[2]}: ${esc(t.props.blocked_on)}</p>`:""}${pr?`<p><a class="pr" href="${esc(pr)}" target="_blank" rel="noopener">PR 열기</a></p>`:""}
 ${t.deps.length?`<p class="m">앞 일 ${t.deps.map(i=>"#"+i).join(", ")}</p>`:""}${u.length?`<p class="m">뒤 일 ${u.map(i=>"#"+i).join(", ")}</p>`:""}
 <h4>마지막 작업일지</h4>${l?`<p class="log"><span class="m">${esc(ago(Date.parse(l.at)))} | ${esc(l.by)}</span><br>${esc(l.text)}</p>`:t.last_note?`<p class="log">${esc(t.last_note)}</p>`:'<p class="m">아직 없어요</p>'}
 <a class="open" href="/item/${t.id}">항목 페이지 열기 ></a>`;
 box.hidden=false;
}
function filter(){
 const q=FIND.trim().toLowerCase();
 for(const n of root.querySelectorAll("#dbview li[data-id]")){
  const t=byId(+n.dataset.id),hay=t?`#${t.id} ${t.title} ${who(t)}`.toLowerCase():`#${n.dataset.id}`;
  n.hidden=(!!q&&!hay.includes(q))||(NEWONLY&&!n.classList.contains("new"));
 }
 for(const n of root.querySelectorAll("#dbact li.merge"))n.hidden=!!q||(NEWONLY&&!n.classList.contains("new"));
}
function views(){
 if(!D.board)return'<p class="m">작업판을 불러오지 못했어요. 잠시 뒤 다시 불러와요.</p>'+activity();
 const c=D.board.counts||{};
 if(!items().length&&!Object.values(c).some(Boolean))return'<p class="m">아직 작업판 일이 없어요. git 활동만 보여요.</p>'+activity();
 if(VIEW==="kanban")return kanban();
 if(VIEW==="graph")return graph();
 return now()+activity();
}
// 다시 그려도 사람이 보던 자리는 그대로: 찾기 칸, 포커스한 줄, 펼친 상자, 칸반 가로 스크롤
function render(){
 const active=document.activeElement,focus=active&&active.id==="dbfind",row=active&&active.dataset&&active.dataset.id&&root.contains(active)?active.dataset.id:null;
 const opened=[...root.querySelectorAll("details[open]")].map(d=>d.className),kx=($("#dbkanban")||{}).scrollLeft||0;
 root.innerHTML=bar()+tools()+`<div id="dbview">${views()}</div><aside id="dbside" class="dbside" hidden></aside>`;
 for(const s of root.querySelectorAll("#dbbar .seg[data-n]"))s.style.flex=s.dataset.n;
 if(VIEW==="graph")drawGraph();else GRAPH=null;
 side();filter();
 for(const d of root.querySelectorAll("details"))if(opened.includes(d.className))d.open=true;
 if($("#dbkanban"))$("#dbkanban").scrollLeft=kx;
 if(focus){const f=$("#dbfind");f.focus();f.setSelectionRange(f.value.length,f.value.length)}
 else if(row){const n=root.querySelector(`#dbview li[data-id="${row}"]`);if(n)n.focus({preventScroll:true})}
}
// 자료가 그대로면 다시 그리지 않는다. 글자를 잡았거나 한글을 조합하는 중이어도 건너뛴다(다시 그리면 선택, 조합이 끊긴다). 다음 1분에 다시 본다
let RAW=$("#dbdata").textContent;
const busy=()=>{const g=window.getSelection&&getSelection();return!!(g&&!g.isCollapsed&&root.contains(g.anchorNode))||!!root.querySelector("[data-composing]")};
async function tick(){
 if(document.hidden||!REPO||busy())return;
 try{const r=await fetch("/dev.json?repo="+encodeURIComponent(REPO),{cache:"no-store"});if(!r.ok)return;const raw=await r.text();if(raw===RAW)return;D=JSON.parse(raw);RAW=raw;render()}catch{}
}

root.addEventListener("click",e=>{
 const v=e.target.closest("[data-view]");if(v){VIEW=v.dataset.view;render();return}
 if(e.target.closest("#dbnewonly")){NEWONLY=!NEWONLY&&!!SEEN;render();return}
 if(e.target.closest("#dbmore")){SHOWN+=20;render();return}
 if(e.target.closest("a"))return;
 if(e.target.closest("#dbside")){if(e.target.closest(".close")){SEL=null;side()}return}
 const n=e.target.closest("li[data-id]");
 SEL=n?+n.dataset.id:null;side();
});
root.addEventListener("mouseover",e=>{const n=e.target.closest("#dbgraph [data-step] li[data-id]");if(n)focusGraph(+n.dataset.id)});
root.addEventListener("mouseout",e=>{if(e.target.closest("#dbgraph [data-step] li[data-id]")&&!(e.relatedTarget&&e.relatedTarget.closest&&e.relatedTarget.closest("#dbgraph [data-step] li[data-id]")))focusGraph(null)});
addEventListener("resize",()=>{if(VIEW==="graph")drawGraph()});
root.addEventListener("input",e=>{if(e.target.id==="dbfind"){FIND=e.target.value;filter()}});
root.addEventListener("compositionstart",e=>{e.target.dataset&&(e.target.dataset.composing="1")});root.addEventListener("compositionend",e=>{e.target.dataset&&delete e.target.dataset.composing});
// 키: / 찾기, 1·2·3 보기, j, k 위아래, Enter 열기, Esc 닫기. 글을 쓰는 중이면 Esc 만 받는다
document.addEventListener("keydown",e=>{
 if(e.metaKey||e.ctrlKey||e.altKey)return;
 const typing=e.target.closest&&e.target.closest("input,textarea,select,[contenteditable]");
 if(e.key==="Escape"){FIND="";SEL=null;NEWONLY=false;render();if(document.activeElement&&document.activeElement.blur)document.activeElement.blur();return}
 if(typing)return;
 if(e.key==="/"){e.preventDefault();e.stopImmediatePropagation();$("#dbfind").focus();return}
 if(e.key.length===1&&"123".includes(e.key)){VIEW=["doc","kanban","graph"][+e.key-1];render();return}
 if(e.key==="j"||e.key==="k"){
  const rows=[...root.querySelectorAll("#dbview li[data-id]")].filter(n=>!n.hidden);if(!rows.length)return;
  const i=rows.indexOf(document.activeElement),next=rows[Math.max(0,Math.min(rows.length-1,i<0?0:i+(e.key==="j"?1:-1)))];
  next.focus();return;
 }
 if(e.key==="Enter"&&document.activeElement&&document.activeElement.dataset&&document.activeElement.dataset.id){SEL=+document.activeElement.dataset.id;side()}
});
setInterval(tick,60000);
render();
})();
