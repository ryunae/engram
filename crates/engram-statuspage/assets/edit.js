(()=>{let ed=null,ro=false;const SAY={
"version_conflict": "다른 곳에서 먼저 바뀌었어요. 확인하고 다시 해 주세요.",
"set_reverted": "이미 되돌린 묶음이에요. 새로고침해 주세요.",
"set_too_old": "7일이 지나 되돌릴 수 없는 묶음이에요.",
"merge_later": "그 뒤에 다시 합친 기록이 있어요. 나중에 합친 것부터 되돌려 주세요.",
"kept_text": "다른 곳에서 먼저 바뀌었어요. 수정한 내용은 입력칸에 남겨 두었어요. 확인하고 다시 저장해 주세요.",
"not_found": "선택한 항목이 지워졌어요. 새로고침해 주세요.",
"secret": "비밀번호나 API 키처럼 보이는 내용이라 저장하지 않았어요.",
"unknown_project": "그 프로젝트를 찾지 못했어요. 다시 선택해 주세요.",
"view_only": "이 기기에서는 보기만 돼요.",
"purge_closed": "삭제 기능이 꺼져 있어요. 터미널에서 삭제 스위치를 켜 주세요.",
"not_owner": "소유자만 지울 수 있어요.",
"tag_protected": "화면이 쓰는 태그라 바꾸거나 지울 수 없어요.",
"tag_same": "같은 이름으로는 합칠 수 없어요.",
"tag_no_scope": "추가할 곳을 선택하거나 검색해 주세요.",
"tag_undone": "이미 되돌린 작업이에요.",
"purge_changed": "안의 항목이 바뀌었어요. 다시 눌러서 확인해 주세요.",
"bad_time": "끝 시각은 시작 시각보다 늦어야 해요.",
"bad_range": "끝 날짜는 시작 날짜와 같거나 뒤여야 해요.",
"bad_repeat": "반복 규칙을 이해하지 못했어요. '매주 월수', '매달 | 10번', '매일 | 12/31까지'처럼 써 주세요.",
"invalid_event_range": "끝 날짜는 시작 날짜와 같거나 뒤여야 하고, 하루 일정이면 끝 시각이 시작 시각보다 늦어야 해요.",
"edit_off": "수정 기능이 꺼져 있어요. 설정을 확인해 주세요.",
"bad_request": "제목이나 날짜가 맞지 않아요. 수정해서 다시 해 주세요.",
"source_key_reused": "앞서 보낸 내용이 이미 저장됐을 수 있어 다시 저장하지 않았어요. 확인한 뒤 다시 보내면 새로 저장해요.",
"bad_day": "날짜를 끝까지 입력하거나 날짜 없음을 눌러 주세요.",
"unknown_routine": "그 루틴을 찾지 못했어요. 새로고침해 주세요.",
"routine_exists": "같은 이름의 루틴이 이미 있어요. 다른 이름을 써 주세요.",
"bad_routine": "이름을 입력하고 요일을 하나 이상 선택해 주세요.",
"none_picked": "옮길 일을 하나 이상 선택해 주세요.",
"no_title": "날짜와 +프로젝트 말고 할 일 제목도 입력해 주세요.",
"no_such_project": "프로젝트가 없어요. +이름을 지우면 프로젝트 없이 추가해요.",
"pick_project": "프로젝트가 없어요. 아래 후보를 누르면 그 프로젝트에 추가해요.",
"unknown_area": "그 영역이 없어요. 새로고침해 주세요.",
"invalid_link": "연결할 수 없어요. 영역은 두 단계까지만 만들 수 있어요.",
"no_stage": "이 프로젝트의 양식에는 그 단계의 상태가 없어요. 봇에게 바꿔 달라고 해 주세요.",
"invalid_status": "이 프로젝트의 양식에는 그 상태가 없어요. 봇에게 바꿔 달라고 해 주세요.",
"not_a_project": "프로젝트가 아니에요. 새로고침해 주세요.",
"not_loggable": "할 일이나 프로젝트에만 작업일지를 남길 수 있어요.",
"no_ev_title": "날짜와 시각 말고 일정 이름도 입력해 주세요.",
"no_note_title": "@영역 말고 메모 내용도 입력해 주세요.",
"alias_taken": "같은 이름이나 별칭의 프로젝트가 이미 있어요. 다른 이름을 써 주세요.",
"unknown_with": "그 사람이나 장소가 없어요. 새로고침해 주세요.",
"who_taken": "이미 있는 이름이에요. 다른 사람이면 '김민수 A치과'처럼 구분 이름을 넣어 주세요.",
"unsaved": "수정한 내용이 있어요. 저장하거나 닫기를 눌러 주세요.",
"saved": "저장했어요.",
"wait": "연결이 끊겼어요. 연결되면 저장할게요.",
"out": "연결이 끊겼어요. 연결되면 추가할게요.",
"long_body": "본문이 길어 화면에서는 수정할 수 없어요. 봇이나 CLI로 수정해 주세요.",
"not_a_note": "노트나 일정이 아니에요. 새로고침해 주세요.",
"api_timeout": "저장됐을 수 있어요. 새로고침해서 확인해 주세요.",
"internal": "저장됐을 수 있어요. 새로고침해서 확인해 주세요.",
"": "Engram에 연결할 수 없어요. 잠시 뒤 다시 해 주세요."
},INBOX="인박스",NO_HOME="프로젝트 없음",DROP=["•", "취소"],H={"X-Engram-Edit":"1"},
NAMES=["title","day","project_id","body","tag_list"],LABEL={title:"제목",day:"날짜",project_id:"프로젝트",body:"본문",tag_list:"태그"},
fields=f=>NAMES.map(n=>q(f,`[name=${n}]`)),
// 본문 칸의 값. 앞뒤 공백을 떼되 맨 앞의 빈 줄은 줄 수만큼 남긴다(서버의 body_text 와 같다). 공백뿐이면 빈 본문
bodyV=s=>{const t=s.trim();return t?"\n".repeat(s.slice(0,s.indexOf(t)).split("\n").length-1)+t:""},
tagsOf=s=>[...new Set(s.split(/[,\s]+/).map(x=>x.replace(/^#/,"")).filter(Boolean))],same=(a,b)=>JSON.stringify(a)===JSON.stringify(b),on=(t,h)=>document.addEventListener(t,h),
hex=()=>Array.from(crypto.getRandomValues(new Uint8Array(16)),b=>b.toString(16).padStart(2,"0")).join(""),
call=async(u,b,stay)=>{try{const r=await fetch(u,{method:b&&"POST",cache:"no-store",keepalive:!!stay,body:b&&JSON.stringify(b),
headers:b?{...H,"Content-Type":"application/json"}:H});return[r.status,await r.json().catch(()=>({}))]}catch{return[0,{}]}},
hold=(x,on)=>{x.busy=on;x.setAttribute("aria-busy",on?"true":"false")},
say=(f,k)=>{const s=q(f,".said");s.classList.remove("note");return s.textContent=Object.hasOwn(SAY,k)?SAY[k]:SAY[""]},
// 문제가 아닌 말(되묻기, 끝났다는 말)은 note 를 붙여 차분한 색으로 보인다. 문제는 say 가 note 를 뗀다
calm=(s,t)=>{s.classList.add("note");return s.textContent=t},
told=(f,c,b)=>say(f,c===504?"api_timeout":b.error),
// 닫을 때는 뚝 사라지지 않고 위로 살짝 올라가며 옅어지고, 차지하던 높이도 함께 줄어든다(2026-11-23, 날짜 달력 PR 364 와 같은 움직임).
// 사라지는 동안은 .out 이라 눌리지 않고(inert) 열린 편집 칸으로 치지 않아 바로 다시 누르면 새 칸이 뜬다. 안에 있던 커서는 먼저 뺀다.
// 움직임 줄이기면 전환 시간이 0 이라 바로 뺀다. 시험의 가짜 DOM 은 진짜 Element 가 아니라 바로 뺀다
gone=w=>{if(!w||w.classList.contains("out"))return;const a=document.activeElement;if(a&&w.contains(a))a.blur();
 if(typeof Element!=="function"||!(w instanceof Element))return w.remove();
 w.inert=true;w.setAttribute("aria-hidden","true");w.style.height=w.offsetHeight+"px";void w.offsetHeight;w.classList.add("out");w.style.height="0px";
 const ms=parseFloat(getComputedStyle(w).transitionDuration)*1000||0;ms?setTimeout(()=>w.remove(),ms+60):w.remove()},
close=(f=ed,back)=>{if(ed===f)ed=null;gone(f?.parentNode);back&&f?.row.focus();if(f?.areaed)row(f.row,1)},
fill=(f,t)=>{const[ti,da,pr,bo,tg]=fields(f),p=t.project_id??null;if(p!==null&&!q(pr,`option[value="${p}"]`))pr.append(new Option(t.project??"",p));
q(pr,'option[value=""]').textContent=t.areas?.some(a=>a.link_id)?NO_HOME:INBOX;ti.value=t.title;da.value=t.day??"";pr.value=p??"";bo.value=t.body??"";bo.disabled=t.body==null;if(t.body==null)bo.placeholder=SAY.long_body;
tg.value=(t.tags??[]).join(", ");f.was=cur(f);f.orig={title:t.title,day:t.day??null,project_id:p,body:t.body??"",tag_list:t.tags??[]};f.v=t.version;
f.classList.toggle("shut",/done|cancelled/.test(t.status));q(f,"fieldset").disabled=false},
clash=(f,rows)=>{q(f,".clash")?.remove();if(!rows.length)return;const p=document.createElement("p");p.className="said clash";p.textContent=`지금 저장된 값: ${rows.join(", ")}`;q(f,".said").after(p)},
refill=(f,t,ch)=>{ch={...ch,...diff(f)};const was=f.was,typed=fields(f).map(x=>x.value);fill(f,t);fields(f).forEach((x,i)=>{if(NAMES[i]in ch)x.value=typed[i]});
const now={title:t.title,day:t.day??"없음",project_id:t.project??"없음",body:t.body??SAY.long_body,tag_list:(t.tags??[]).join(", ")};
say(f,Object.keys(ch).length?"kept_text":"version_conflict");clash(f,NAMES.filter(k=>k in ch&&!same(f.was[k],was[k])&&!same(f.was[k],ch[k])).map(k=>`${LABEL[k]} '${now[k]}'`))},
open=async li=>{const f=q(document,"#editor").content.firstElementChild.cloneNode(true),w=document.createElement("li"),id=li.dataset.id;
w.className="ed";w.append(f);li.after(w);unfold(w);ed=f;f.row=li;q(f,".full").href="/item/"+id;const[c,b]=await call("/edit?id="+id);if(ed!==f)return;
if(c!==200)return stretch(w,()=>{f.classList.add("ro");say(f,["view_only","edit_off","not_found"].includes(b.error)?b.error:"")});
stretch(w,()=>{for(const p of b.projects)q(f,`optgroup[data-kind=${p.subkind}]`)?.append(new Option(p.name,p.id));
for(const g of f.querySelectorAll("optgroup"))g.children.length||g.remove();fill(f,b.task);q(f,".made").textContent=b.made??"";
// 영역 칸은 한 장 화면과 같은 HTML(pages/item.rs 의 area_box)을 받아 빈 영역 줄과 바꿔 끼운다. 알림은 고치기 칸의 줄 하나에만 쓴다
let ab=q(f,".areas");const ws=b.task.with??[];if(b.area_box){const t=document.createElement("div");t.innerHTML=b.area_box;const n=t.firstElementChild;q(n,".said")?.remove();ab.replaceWith(n);ab=n}
ab.dataset.id=id;ab.hidden=!b.area_box&&!ws.length;
// 붙은 사람, 장소(with 연결). 누르면 떼고, 다시 누르면 다시 잇는다
for(const w of ws)chip(ab,{id:w.id,name:w.name,link_id:w.link_id,on:true,op:"with"})});q(f,"input").focus()},
// 고치기 칸의 사람, 장소 칩(with 연결). 영역 칩 뒤, 「영역 추가」 앞에 선다. 영역 칩은 서버가 그린다(pages/item.rs 의 area_box)
chip=(box,a)=>{const c=document.createElement("button");c.setAttribute("type","button");c.setAttribute("class","area who");c.dataset.area=a.id;
if(a.link_id)c.dataset.link=a.link_id;c.dataset.op=a.op;c.setAttribute("aria-pressed",String(a.on));c.textContent=a.name;
const at=q(box,"button.aadd")??q(box,".said");at?box.insertBefore(c,at):box.append(" ",c)},
// 고르는 칸에서 붙인 영역이 칩 줄에 없으면 줄 끝(「영역 추가」 앞)에 칩을 더한다. 이름은 「큰 > 작은」 그대로다(큰 영역 칩 뒤가 아니라서)
apin=(box,b,link)=>{const c=document.createElement("button");c.setAttribute("type","button");c.setAttribute("class","area");c.dataset.area=b.dataset.area;
if(link)c.dataset.link=link;c.setAttribute("aria-pressed","true");c.textContent=b.getAttribute("aria-label")||b.textContent;
const g=document.createElement("span");g.className="agrp";g.append(c);box.insertBefore(g,q(box,"button.aadd"))},
area=async b=>{const box=b.closest(".areas"),f=b.closest("form")??box,link=b.dataset.link;if(box.busy)return;hold(box,1);
const[c,r]=await call("/edit",link?{op:"unlink",link:+link}:{op:b.dataset.op||"area",from:+box.dataset.id,to:+b.dataset.area});hold(box,0);
if(c!==200)return told(f,c,r);
// 같은 영역은 칩 줄과 고르는 칸에 둘 다 있을 수 있다. 모두 같은 상태로 맞춘다
const same=b.dataset.op?[b]:[...box.querySelectorAll("button.area")].filter(x=>!x.dataset.op&&x.dataset.area===b.dataset.area);
for(const x of same){x.dataset.link=r.link??"";x.setAttribute("aria-pressed",String(!link))}
if(!link&&!b.dataset.op&&same.every(x=>x.closest(".apanel")))apin(box,b,r.link);f.areaed=1},
row=async(li,gone)=>{try{const s=`li[data-id="${li.dataset.id}"]`,n=(await page())?.querySelectorAll(s)??[];
all(s).forEach((r,i)=>{if(n[i]){r.replaceWith(n[i]);if(ed?.row===r)ed.row=n[i]}else if(gone)r.remove()})}catch{}},
spot=li=>[li.dataset.id,all("li[data-id]").indexOf(li)],
back=([id,i])=>{const a=all("li[data-id]"),m=a.filter(r=>r.dataset.id===id);(m.find(r=>a.indexOf(r)>=i)??m.at(-1)??a[i]??a.at(-1))?.focus()},
cur=f=>{const[ti,da,pr,bo,tg]=fields(f);return{title:ti.value.trim(),day:da.value||null,project_id:pr.value?+pr.value:null,
...(!bo.disabled&&{body:bodyV(bo.value)}),tag_list:tagsOf(tg.value)}},
diff=f=>{if(fields(f)[1].validity.badInput)return null;const now=cur(f),ch={};for(const k in now)if(!same(now[k],f.was[k]))ch[k]=now[k];return ch},
dirty=f=>{if(!f?.v)return false;const ch=diff(f);return!ch||Object.keys(ch).length>0},
stay=()=>{if(!dirty(ed))return 0;say(ed,"unsaved");if(!ed.contains(document.activeElement))q(ed,"input").focus();return 1},
send=async(f,op,ch={})=>{const[c,b]=await call("/edit",{op,id:+f.row.dataset.id,version:f.v,...ch});
if(c===200){f.v=b.item.version;Object.assign(f.was,ch);return 1}
if(b.error==="version_conflict"&&b.item)return void refill(f,b.item,ch);told(f,c,b);if(c===504||c===500)row(f.row)},
moved=(f,ch)=>"옮겼어요 | "+[..."day"in ch?[ch.day?mdw(ch.day):"날짜 없음"]:[],
..."project_id"in ch?[[...fields(f)[2].querySelectorAll("option")].find(o=>o.value===String(ch.project_id??""))?.textContent]:[]].join(" | "),
act=async(f,op)=>{if(f.busy||!f.v)return;const ch=diff(f),li=f.row,at=spot(li);if(!ch)return say(f,"bad_day");
const set=Object.keys(ch).length;if(!set&&op==="set")return close(f,1);const prev=Object.fromEntries(Object.keys(ch).map(k=>[k,f.orig[k]]));
hold(f,1);const ok=(!set||await send(f,"set",ch))&&(op==="set"||await send(f,op));hold(f,0);if(!ok)return;
if(op==="done"||op==="drop")undo(li.dataset.id,f.v,"reopen",f.was.title,op);else if(op==="set"&&("day"in ch||"project_id"in ch))undo(li.dataset.id,f.v,"set",f.was.title,moved(f,ch),prev);
close(f,op==="drop");if(op!=="drop")return reload().then(()=>back(at));
for(const r of all(`li[data-id="${li.dataset.id}"]`)){const[g,t,m]=r.children;r.className="dropped";
if(g.matches("button.tick")){g.textContent="";g.dataset.op="reopen";g.setAttribute("aria-label","다시 열기")}else g.textContent=DROP[0];
if(ch.title)t.textContent=ch.title;m.className="badge";m.textContent=DROP[1]}},
add=async(f,pick)=>{const i=q(f,"input"),v=i.value.trim();if(!v||f.busy)return;const names=known(f);if(pick)names.add(nm(pick));
const r=pin(f,read(v,f.dataset.today,names,known(f,"areas"),whoSet(f)));if(pick&&nm(r.proj??"")!==nm(pick)){r.proj=pick;r.inbox=false}const as=plain(r,v);
if(!r.title)return say(f,"no_title");const day=dday(r,f.dataset.day||null,f.dataset.today);f.rid||=hex();hold(f,1);
const own=!r.proj&&!r.inbox&&f.dataset.pid;
const body={op:"add",request_id:f.rid,title:r.title,...(day&&{day}),...(r.proj&&{project:r.proj}),...(r.inbox&&{project_id:null}),...(own&&{project_id:+own}),...(r.tags.length&&{tags:r.tags}),...(r.areas.length&&{areas:r.areas}),...(r.with.length&&{with:r.with}),...(r.rep&&{repeat:r.rep}),...(!as&&{text:v})},[c,b]=await call("/edit",body);
hold(f,0);if(!c&&store()){hints(f);return oqueue(f,body,r.title,{title:v})}if(c===200){f.rid=null;i.value="";q(f,".said").textContent="";hints(f);const p=q(f,".parse");if(p)p.textContent="";await reload();fresh(b.item?.id);
const n=f.isConnected?f:q(document,`form.add[data-day="${f.dataset.day}"]`);if(!as&&n)q(n,".parse").textContent=`추가했어요. '${r.title}' | ${line({...r,proj:b.item?.project??r.proj},day)}`;return}
if(b.error==="source_key_reused")f.rid=null;if(b.field==="repeat")return say(f,"bad_repeat");if(b.error!=="unknown_project")return told(f,c,b);
const s=q(f,".said");s.classList.toggle("note",!!b.candidates?.length);s.textContent=`'${b.project??r.proj}' ${b.candidates?.length?SAY.pick_project:SAY.no_such_project}`;
for(const x of b.candidates??[]){const c=document.createElement("button");c.setAttribute("type","button");c.setAttribute("class","cand");
c.dataset.name=x.name;c.textContent=x.name;s.append(" ",c)}},
toggle=li=>{const same=ed?.row===li;close(ed,same);same||open(li)},
WAS={title:"title",pname:"title",day:"day",due:"day",project_id:"project_id",body:"body",summary:"body",tag_list:"tags",status:"status",starts:"starts_at",ends:"ends_at",end_day:"end_day",repeat:"repeat",tz:"tz"},
// 반복 규칙(055)을 반복 칸의 글로. 서버의 cli::repeat_text 와 같은 글이다
repT=r=>{const u=r&&{day:["매일","일"],week:["매주","주"],month:["매달","달"],year:["매년","년"]}[r.every];if(!u)return"";const n=r.interval??1;
return[(n>1?n+u[1]+"마다":u[0])+(r.days?.length?" "+r.days.map(d=>"월화수목금토일"[d-1]).join(""):""),r.until?r.until+"까지":r.count?r.count+"번":""].filter(Boolean).join(" | ")},
stored=(t,n)=>{if(n==="wkind")return String((t.props??{}).kind??"");if(n==="repeat")return repT(t.repeat);const v=WAS[n]?t[WAS[n]]:(t.props??{})[n];return n==="tag_list"?(v??[]).join(", "):n==="starts"||n==="ends"?(v??"").slice(0,5):String(v??"")},
cellV=(n,s)=>{const v=n==="tag_list"?tagsOf(s):n==="body"?bodyV(s):s.trim();return["day","due","starts","ends","end_day","repeat","tz"].includes(n)?v||null:n==="project_id"?(v?+v:null):v},
optText=(x,v)=>[...x.querySelectorAll("option")].find(o=>o.value===v)?.textContent??"",
shownV=x=>x.matches("select")?optText(x,x.value):x.type==="date"?(x.value?mdw(x.value):""):x.value.trim(),
cellOf=x=>(x.closest(".dayf")??x).previousElementSibling,
probe=async()=>{const[c]=await call("/edit?probe=1");ro=c===403||c===503;document.documentElement.classList.toggle("can",!ro)},
// 반복 일정의 한 회차. skip 은 이 날만 제외, unskip 은 뺀 날 되살리기, detach 는 그 회차를 한 번짜리 일정으로 새로 만든 뒤 이 날을 뺀다.
// 만들기가 먼저라 뒤가 실패해도 일정은 남고, 다시 누르면 같은 request_id 라 또 만들지 않는다. 달력에서 떼어 냈으면 달력에 남아 새 일정을 펼친다(거기서 바로 고친다)
// 달력에서 일정의 날짜가 바뀌면(바로 고치기, 이 날만 떼어 내기) 그 일정이 펼쳐진 달력 주소. 보던 틀(달 m·주 w)은 그대로 둔다
calTo=(day,id)=>{const u=new URL(location.href),p=u.searchParams;if(p.has("w"))p.set("w",day);else p.set("m",day.slice(0,7));p.set("d",day);p.set("e",id);u.hash="ev-"+id;return u.pathname+u.search+u.hash},
occ=async b=>{if(b.busy)return;const s=q(b.closest(".occ"),".occsaid"),id=+b.dataset.id,day=b.dataset.day,k=b.dataset.occ,
bad=(c,x)=>{hold(b,0);const e=c===504?"api_timeout":x.error;s.textContent=Object.hasOwn(SAY,e)?SAY[e]:SAY[""]};hold(b,1);s.textContent="";
if(k==="detach"&&!b.made){b.rid||=hex();const[c,x]=await call("/edit",{op:"detach",id,request_id:b.rid,day});if(c!==200)return bad(c,x);b.made=x.item.id}
const[c,x]=await call("/edit",{op:k==="unskip"?"unskip":"skip",id,day});if(c!==200)return bad(c,x);hold(b,0);if(b.made)return location.assign(b.closest(".calv")?calTo(day,b.made):"/item/"+b.made);await reload()},
// 달력에서 펼친 일정의 메모(일정 본문)를 그 자리에서 저장한다. 다른 곳에서 먼저 바뀌었으면 쓴 글은 칸에 두고 새 판만 받아, 다시 누르면 저장한다.
memo=async f=>{if(f.busy)return;hold(f,1);const[c,b]=await call("/edit",{op:"iset",id:+f.dataset.id,version:+f.dataset.version,body:bodyV(q(f,"textarea").value)});hold(f,0);
if(c===200)return reload();if(b.error==="version_conflict"&&b.item){f.dataset.version=b.item.version;return say(f,"kept_text")}told(f,c,b)},
// 일정의 「할 일 더하기」. 할 일을 따로 만들고(날짜는 칸의 값) 그 일정에 잇는다. 만들기가 먼저라 잇기가 실패해도 할 일은 남고, 다시 누르면 같은 request_id 라 또 만들지 않는다.
evTask=async f=>{const i=q(f,"[name=title]"),v=i.value.trim(),day=q(f,"[name=day]").value,box=f.closest(".evk");if(!v||f.busy)return;f.rid||=hex();hold(f,1);
if(!f.made){const[c,b]=await call("/edit",{op:"add",request_id:f.rid,title:v,...(day&&{day})});if(c!==200){hold(f,0);if(b.error==="source_key_reused")f.rid=null;return told(box,c,b)}f.made=b.item.id}
const[c,b]=await call("/edit",{op:"attach",from:f.made,to:+f.dataset.ev});hold(f,0);if(c!==200)return told(box,c,b);await reload()},
unlock=async b=>{b.disabled=true;const[c]=await call("/edit",{op:"unlock",id:+b.dataset.id});if(c===200)return reload();b.disabled=false;b.textContent="풀지 못했어요"},
// 「오케스트레이터 연결」과 「PM 연결」 켜고 끄기(button.sw, data-door 가 연결 이름). 먼저 단추를 바꿔 보이고(동그라미가 미끄러진다) 되면 다시 읽는다. 안 되면 되돌리고 그 줄 아래 글을 바꾼다
door=async b=>{const on=b.getAttribute("aria-checked")!=="true";b.disabled=true;b.setAttribute("aria-checked",on);const[c]=await call("/edit",{op:b.dataset.door==="pm"?"pm_door":"door",on});if(c===200)return typeof reload==="function"?reload():location.reload();
b.setAttribute("aria-checked",!on);b.disabled=false;const m=b.parentElement.querySelector("small");if(m)m.textContent="바꾸지 못했어요"},
// 봇 묶음 화면의 「묶음 되돌리기」. 첫 누름은 단추를 「한 번 더 누르면 되돌려요」로 바꾸고(3초 뒤 제자리) 두 번째에 보낸다. 되면 다시 읽어 되돌린 모양과 남긴 칸을 보인다
setrv=async b=>{if(b.disabled)return;if(!b.classList.contains("sure")){b.was??=b.textContent;b.classList.add("sure");b.textContent="한 번 더 누르면 되돌려요";return setTimeout(()=>{if(!b.disabled){b.classList.remove("sure");b.textContent=b.was}},3000)}
b.disabled=true;const[c,x]=await call("/edit",{op:"set_revert",set_id:+b.dataset.set});if(c===200)return typeof reload==="function"?reload():location.reload();b.disabled=false;b.classList.remove("sure");b.textContent=b.was;told(b.closest(".card"),c,x)},
// 대시보드 「AI 리포트」의 「읽음」. 그 앞의 안 읽은 리포트도 함께 읽음이 된다
rread=async b=>{b.disabled=true;const[c,x]=await call("/edit",{op:"rread",report:+b.dataset.id});if(c===200)return reload();b.disabled=false;told(b.closest(".card"),c,x)},
fieldIn=c=>c.matches("[name]")?c:q(c,"[name]"),
liveOpen=async(v,e)=>{if(ro){await probe();if(ro)return say(v.closest("form"),"view_only")}const c=v.nextElementSibling,at=v.matches(".md")?hitAt(v,e):null;stretch(v.matches(".md")?null:v.parentElement,()=>{v.hidden=true;c.hidden=false});
if(!v.matches(".md"))return fieldIn(c).focus();grow(c);if(!at)return c.focus();c.setSelectionRange(at.o,at.o);c.focus({preventScroll:true});try{scrollBy(0,c.getBoundingClientRect().top+caretY(c,at.o)-at.y)}catch{}},
// 노트 본문 쓰는 칸(2026-11-22). 읽는 모양과 같은 글 모양으로 열고, 글 길이만큼 늘어나며, 누른 블록(원문 줄 data-l)의 누른 글자 자리에 커서를 둔다
DOCT="form.iedit.doc textarea[name=body]",
grow=t=>{if(!t?.matches?.(DOCT)||t.hidden)return;const y=scrollY;t.style.height="auto";t.style.height=t.scrollHeight+t.offsetHeight-t.clientHeight+"px";if(scrollY!==y)scrollTo(scrollX,y)},
lineOff=(s,n)=>{let o=0;for(let i=0;i<n;i++){const k=s.indexOf("\n",o);if(k<0)return s.length;o=k+1}return o},
// 누른 글자 앞뒤 몇 글자를 원문에서 찾는다. 못 찾으면 블록의 첫 줄 앞. {o: 원문 글자 자리, y: 누른 줄의 화면 위치}
hitAt=(v,e)=>{const b=e?.target?.closest?.("[data-l]");if(!b||!v.contains(b))return null;const s=v.nextElementSibling.value,o=lineOff(s,+b.dataset.l);let at=o,y=b.getBoundingClientRect().top;
try{const r=document.caretRangeFromPoint?.(e.clientX,e.clientY),p=r?null:document.caretPositionFromPoint?.(e.clientX,e.clientY),n=r?.startContainer??p?.offsetNode,k=r?r.startOffset:p?.offset;
if(n?.nodeType===3&&b.contains(n)){const end=s.indexOf("\n\n",o),lim=end<0?s.length:end,before=n.data.slice(0,k).slice(-12),after=n.data.slice(k,k+12);
const i=before?s.indexOf(before,o):-1,j=i<0&&after?s.indexOf(after,o):-1;if(i>=0&&i<=lim)at=i+before.length;else if(j>=0&&j<=lim)at=j;
const lh=parseFloat(getComputedStyle(v).lineHeight)||20;y=e.clientY-lh/2}}catch{}return{o:Math.min(at,s.length),y}},
// 글자 자리의 칸 안 높이. 같은 모양의 숨은 상자에 앞 글을 넣어 잰다
caretY=(t,o)=>{const d=document.createElement("div"),cs=getComputedStyle(t);for(const k of["boxSizing","width","paddingTop","paddingRight","paddingBottom","paddingLeft","borderTopWidth","borderRightWidth","borderBottomWidth","borderLeftWidth","borderStyle","fontFamily","fontSize","fontWeight","lineHeight","letterSpacing","wordSpacing","tabSize","overflowWrap","wordBreak"])d.style[k]=cs[k];
Object.assign(d.style,{position:"absolute",visibility:"hidden",top:"0",left:"-9999px",whiteSpace:"pre-wrap"});d.textContent=t.value.slice(0,o);const m=document.createElement("span");m.textContent="\u200b";d.append(m);document.body.append(d);const y=m.offsetTop;d.remove();return y},
liveShut=(x,back)=>{const a=document.activeElement,here=a===x||a===q(document,"body"),v=cellOf(x),c=v.nextElementSibling,tt=x.closest("label.ttl");if(!v.matches(".md")){const t=shownV(x);v.textContent=t||"없음";v.classList.toggle("empty",!t)}const off=()=>{c.hidden=true;v.hidden=false;if(tt)tt.hidden=true};stretch(tt||v.matches(".md")?null:v.parentElement,off);if(back&&here)(tt?q(document,"h1.ttl"):v).focus()},
openTitle=async()=>{const l=q(document,"label.ttl");if(!l)return;const v=q(l,".val");l.hidden=false;await liveOpen(v);if(!v.hidden)l.hidden=true;else unfold(l)},
// 노트는 본문 첫 줄 「# 제목」이 제목이다(서버 core.update_item). 본문을 고치면 제목이, 제목을 고치면 본문 첫 줄이 따라 바뀌므로 둘 다 서버 값으로 맞추고 읽기 모양을 다시 받는다
retitle=async(f,n,it)=>{const t=q(f,"input[name=title]"),y=q(f,"textarea[name=body]");if(typeof it?.title==="string"){q(document,"h1").textContent=it.title;if(t){t.value=t.defaultValue=it.title;const v=cellOf(t);if(v&&!v.matches(".md"))v.textContent=it.title}}
if(n==="title"&&y&&typeof it?.body==="string"&&y.value!==it.body)y.value=y.defaultValue=it.body;
const c=y&&cellOf(y),m=c?.matches(".md")?(await page())?.querySelector(".val.md"):null;if(m){if(y.hidden)m.hidden=false;c.replaceWith(m)}},
settle=x=>{if(x.matches("select"))x.querySelectorAll("option").forEach(o=>o.defaultSelected=o.value===x.value);else x.defaultValue=x.value},
quiet=f=>{q(f,".said").textContent="";q(f,".clash")?.remove();q(f,".fixes")?.remove()},
stuck=(f,x,again)=>{f.stuck=x;q(f,".fixes")?.remove();const p=document.createElement("p");p.className="fixes";for(const[k,t]of[...(again?[["again",again]]:[]),["back","취소"]]){
const b=document.createElement("button");b.setAttribute("type","button");b.dataset.cell=k;b.textContent=t;p.append(b," ")}q(f,".said").after(p)},
refresh=async()=>{const a=document.activeElement,c=a?.matches?.(".val")?a.nextElementSibling:null,n=c?fieldIn(c)?.name:null;await reload();if(!n)return;
const f=q(document,"form.iedit,form.pedit"),x=f&&q(f,`[name=${n}]`);if(x)cellOf(x).focus()},
commit=(x,enter)=>{if(x.sending||x.locked)return;const f=x.closest("form"),n=x.name;if(x.validity?.badInput)return say(f,"bad_day");
if(same(cellV(n,x.value),cellV(n,dv(x)))){waits.delete(x);x.wait=0;x.value=dv(x);ddrop(dkey(x));x.held=null;quiet(f);return liveShut(x,enter)}if(x.held===x.value&&!enter)return;
x.sending=1;x.held=null;x.readOnly=true;if(x.matches("select"))x.disabled=true;f.jobs=(f.jobs??0)+1;
f.line=(f.line??Promise.resolve()).then(()=>liveSave(f,x,enter)).catch(()=>say(f,"")).finally(()=>{x.sending=0;x.readOnly=!!x.locked;x.disabled=false;if(!--f.jobs&&!q(f,".val[hidden]"))refresh()})},
cancelCell=x=>{if(x.sending)return;const late=x.locked;waits.delete(x);x.wait=0;x.value=dv(x);ddrop(dkey(x));x.held=null;x.locked=false;x.readOnly=false;quiet(x.closest("form"));liveShut(x,1);if(late)reload()},
liveSave=async(f,x,enter)=>{const n=x.name,base=dv(x),op=f.dataset.op||(f.matches("form.pedit")?"pset":"iset"),id=+f.dataset.id,
send=()=>call("/edit",{op,id,version:+f.dataset.version,[n]:cellV(n,x.value)},1);hold(f,1);let[c,b]=await send();
const gone=t=>(n==="body"||n==="summary")&&t.body==null;if(b.error==="version_conflict"&&b.item&&!gone(b.item)&&stored(b.item,n)===base){f.dataset.version=b.item.version;[c,b]=await send()}hold(f,0);
if(!c){x.held=x.value;stuck(f,x);waitOn(x,f);return dsync(x)}
if(x.wait){waits.delete(x);x.wait=0;dsync(x);if(b.error==="version_conflict"&&b.item&&!gone(b.item)&&same(cellV(n,stored(b.item,n)),cellV(n,x.value))){c=200;b={item:b.item}}}
const ia=q(document,".iacts"),cq=f.matches(".evq"); // 달력에서 펼친 일정을 바로 고치는 칸. 화면 제목(「일정」)은 건드리지 않고, 날짜가 바뀌면 그 날로 주소를 옮겨 새로 읽는다
if(c===200){for(const g of all(`form.iedit[data-id="${id}"]`))g.dataset.version=b.item.version;f.dataset.version=b.item.version;if(ia)ia.dataset.version=b.item.version;if(n==="tag_list")x.value=tagsOf(x.value).join(", ");else if(n==="repeat")x.value=repT(b.item.repeat);else if(!x.matches("select"))x.value=n==="body"?bodyV(x.value):x.value.trim();
settle(x);dsync(x);quiet(f);liveShut(x,enter);if(!cq&&(n==="title"||n==="pname"))q(document,"h1").textContent=x.value;
if(cq&&(n==="day"||n==="end_day")&&b.item.day)history.replaceState(history.state,"",calTo(b.item.day,id));
undo(id,b.item.version,op,cq?b.item.title:q(document,"h1")?.textContent,"저장했어요",{[n]:cellV(n,base)});
if(f.matches(".doc")&&(n==="title"||n==="body"))await retitle(f,n,b.item);else if(n==="body"&&cellOf(x).matches(".md")){const m=(await page())?.querySelector(".val.md");if(m)cellOf(x).replaceWith(m)}return}
if(b.error!=="version_conflict"||!b.item){if(b.error==="bad_request"&&(n==="starts"||n==="ends"))say(f,"bad_time");else if(b.error==="bad_request"&&n==="end_day")say(f,"bad_range");else if(b.error==="bad_request"&&n==="repeat")say(f,"bad_repeat");else told(f,c,b);x.held=x.value;return stuck(f,x,"다시 저장")}
f.dataset.version=b.item.version;if(ia)ia.dataset.version=b.item.version;if(gone(b.item)){x.locked=true;say(f,"long_body");return stuck(f,x)}
const now=stored(b.item,n),typed=x.value;if(x.matches("select")){if(now&&![...x.querySelectorAll("option")].some(o=>o.value===now))x.append(new Option(b.item.project??now,now));
x.querySelectorAll("option").forEach(o=>o.defaultSelected=o.value===now)}else x.defaultValue=now;x.value=typed;x.held=typed;dsync(x);
say(f,"kept_text");clash(f,[`${LABEL[n]??x.closest("label")?.firstChild.textContent.trim()??n} '${(x.matches("select")?optText(x,now):now)||"없음"}'`]);stuck(f,x,"내 글로 저장")},
clean=f=>{f.classList.remove("dirty");for(const x of f.querySelectorAll("[name]")){if(x.matches("select"))x.querySelectorAll("option").forEach(o=>o.defaultSelected=o.value===x.value);
else x.defaultValue=x.value}if(f.contains(document.activeElement))document.activeElement.blur()},
// 연결을 기다려 저장(2026-11-28). 오프라인(서비스 워커가 보인 저장한 화면)이나 Tailscale 이 끊겨 저장 요청이 맥에 닿지 않으면(응답 없음)
// 칸(form.iedit·pedit)과 새 노트·작업일지 칸을 waits 에 두고 「연결되면 저장할게요」를 보인다. 3·6·12·30초 간격으로, 그리고 online·화면이 다시 보일 때 바로 다시 보낸다.
// 아이폰 홈 화면 앱은 Background Sync 가 없어 화면이 떠 있는 동안만 보낸다. 칸의 글은 기기 보관에 q 표시와 함께 남아, 앱을 닫았다 열면 저장된 글이
// 그대로일 때(base 가 같을 때) 다시 기다려 보낸다. 그사이 다른 곳에서 바뀌었으면 보내지 않고 「이어 쓰기 / 버리기」로 묻는다. 맥에서는 판(version)으로 겹침을 가린다.
// 쓰는 중인 칸(초점)은 건너뛰고 칸을 벗어날 때 평소처럼 저장한다. 보낸 요청이 닿았는데 답만 잃었으면 다음 요청이 판 겹침으로 오고, 그 값이 보낸 글과 같으면 저장된 것으로 본다.
// 새 노트·작업일지는 같은 request_id 로 다시 보내 두 번 생기지 않는다
WT=[3e3,6e3,12e3,3e4],waits=new Set,
waitOn=(t,f,soon)=>{t.wait=(t.wait??0)+1;waits.add(t);calm(q(f,".said"),SAY.wait);clearTimeout(waitOn.t);waitOn.t=setTimeout(retry,soon?0:WT[Math.min(t.wait-1,WT.length-1)])},
retry=()=>{clearTimeout(waitOn.t);osend();let left=0;for(const t of[...waits]){if(!t.isConnected){waits.delete(t);continue}
if(t.matches("form")){if(!q(t,"textarea,input[name=log]")?.value.trim()){waits.delete(t);t.wait=0;continue}if(!t.busy)(t.matches("form.log")?log:note)(t);continue}
if(t.sending)continue;if(document.activeElement===t){left=1;continue}t.held=null;commit(t)}if(left)waitOn.t=setTimeout(retry,WT.at(-1))},
// 새로 만들기도 연결을 기다려 보낸다(2026-11-28). 할 일 빠른 추가(form.add)·일정 추가(form.evadd)·원고 새 글(form.wadd, write.js 가 engram:out 으로 넘김)이
// 맥에 닿지 않으면 보낸 요청을 그대로(같은 request_id) 기기 보관의 보낼 목록(out:)에 두고 칸을 비워 다음 것을 바로 쓰게 한다. 맥은 같은 request_id·같은 내용이면
// 새로 만들지 않고 앞서 만든 것을 돌려주므로(replayed), 답만 잃은 요청을 다시 보내도 하나만 생긴다. 목록은 그 칸이 없는 화면에서도, 앱을 닫았다 열어도
// 3·6·12·30초 간격과 online·화면이 다시 보일 때 쌓인 차례대로 보낸다. 504 도 같은 키로 다시 보내면 안전해 기다린다. 맥이 거절하면(없는 +프로젝트 같은 것)
// 보내기를 멈추고, 그 칸이 있는 화면에서 글을 칸에 되돌려 까닭을 보인다. 「버리기」는 그 칸의 기다리는 것을 지운다
OK="engram:draft:out:",
okey=f=>`${location.pathname}|${f.matches("form.wadd")?"w"+f.dataset.parent:(f.matches("form.evadd")?"e":"a")+(f.dataset.day??"")}`,
oall=()=>{const s=store(),o=[];if(!s)return o;try{for(let i=0;i<s.length;i++){const k=s.key(i);if(!k?.startsWith(OK))continue;const d=dget(k);if(d?.b?.request_id)o.push(d)}}catch{}return o.sort((a,b)=>a.at-b.at)},
oqueue=(f,b,v,vals)=>{dput(OK+b.request_id,{v,b,k:okey(f),vals,at:Date.now()});f.rid=null;for(const x of f.querySelectorAll("input[type=text],textarea"))x.value="";const p=q(f,".parse");if(p)p.textContent="";oshow();osoon()},
osoon=now=>{clearTimeout(osoon.t);if(oall().some(d=>!d.bad))osoon.t=setTimeout(retry,now?0:WT[Math.min(osoon.n=(osoon.n??-1)+1,WT.length-1)])},
oshow=()=>{const o=oall();for(const f of all("form.add,form.evadd,form.wadd")){const k=okey(f),mine=o.filter(d=>d.k===k),s=q(f,".said");if(!s)continue;
const bad=mine.find(d=>d.bad),i=q(f,"[name=title]");if(bad&&i&&!i.value.trim()){for(const[n,v]of Object.entries(bad.vals??{title:bad.v})){const x=q(f,`[name=${n}]`);if(x)x.value=v}ddrop(OK+bad.b.request_id);say(f,bad.bad);continue}
const w=mine.filter(d=>!d.bad);if(!w.length){if(s.dataset.out){s.textContent="";delete s.dataset.out}continue}
calm(s,`${SAY.out} ${w.map(d=>`'${d.v}'`).join(" | ")}`);s.dataset.out="1";const x=document.createElement("button");x.type="button";x.className="odrop";x.textContent="버리기";s.append(" ",x)}},
osend=async()=>{if(osend.on)return;osend.on=1;const done=[];let left=0;try{for(const d of oall()){if(d.bad)continue;const k=OK+d.b.request_id,[c,b]=await call("/edit",d.b);
if(!c||c===504){left=1;break}if(c===200||b.error==="source_key_reused"){ddrop(k);done.push(d);continue}dput(k,{...d,bad:b.error||"bad_request"})}}finally{osend.on=0}
if(done.length&&typeof reload==="function")await reload();oshow();for(const f of all("form.add,form.evadd,form.wadd")){const s=q(f,".said"),got=done.filter(d=>d.k===okey(f));if(got.length&&s&&!s.dataset.out&&!s.textContent)calm(s,`추가했어요. ${got.map(d=>`'${d.v}'`).join(" | ")}`)}
if(left)osoon();else osoon.n=-1},
// 쓰던 글 기기 보관(2026-11-24). 아이패드 웹 앱이 화면을 버리거나 연결이 끊겨도 쓰던 글이 남게, 고치는 칸(form.iedit·pedit 의 글 칸)과
// 새 노트·작업일지 칸에 쓰는 글을 이 기기의 localStorage 에만 둔다(서버로 보내지 않는다). 그림은 올린 주소만 본문에 있어 글만 남는다.
// 쓰는 동안은 잠깐 쉬었다가 적고, 화면이 가려지거나 떠날 때는 바로 적는다. 저장되거나 취소하면 지운다. 14일 넘은 것과 40개를 넘는 옛것은 치운다.
// 화면이 미리 채운 글 그대로면(x.seed: 빠른 열기 Shift+Enter 가 채운 제목, compose.js) 쓴 것이 없으니 남기지 않는다.
// 다시 열었을 때 남은 글이 저장된 글과 다르면 칸에 바로 넣지 않고 「이어 쓰기 / 버리기」를 묻는다(앞이 저장된 글과 같으면 끝 40자를, 아니면 앞 40자를 보여 준다). 쓰기 시작할 때의 글과 지금 저장된 글이 다르면
// (그사이 다른 곳에서 바뀜) 그렇다고 알린다. 새 노트·작업일지 칸은 저장된 글이 없으니 바로 넣는다. localStorage 가 없으면(가짜 DOM 시험) 아무 일도 안 한다
DK="engram:draft:",DWAIT=400,DDAYS=14,DMAX=40,DLEN=200000,DNAME={title:"제목",pname:"이름",body:"본문",summary:"요약",memo:"메모",tag_list:"태그"},
DBACK="이 기기에 남아 있던 글을 불러왔어요. 필요 없으면 지워 주세요.",dts=new Map,
store=()=>{try{return typeof localStorage==="object"&&localStorage||null}catch{return null}},
dkey=x=>{if(!store()||!x?.matches?.("textarea,input[type=text]"))return null;const f=x.closest("form"),id=f?.dataset.id;
if(f?.matches("form.iedit,form.pedit"))return id&&x.name?`${DK}cell:${id}:${x.name}`:null;if(!x.matches("textarea"))return null;
return f?.matches("form.log")?id?`${DK}log:${id}`:null:f?.matches("form.note")?`${DK}note:${location.pathname}`:null},
dget=k=>{try{const d=JSON.parse(store().getItem(k)??"null");return d&&typeof d.v==="string"?d:null}catch{return null}},
ddrop=k=>{if(!k)return;clearTimeout(dts.get(k)?.t);dts.delete(k);try{store().removeItem(k)}catch{}},
dsweep=most=>{const s=store(),rows=[];try{for(let i=0;i<s.length;i++){const k=s.key(i);if(k?.startsWith(DK))rows.push([k,dget(k)?.at??0])}
rows.sort((a,b)=>b[1]-a[1]).forEach(([k,at],i)=>{if(i>=most||Date.now()-at>DDAYS*864e5)s.removeItem(k)})}catch{}},
dput=(k,d)=>{const s=store(),t=JSON.stringify(d);if(d.v.length>DLEN)return;try{s.setItem(k,t)}catch{dsweep(DMAX>>1);try{s.setItem(k,t)}catch{}}},
dsync=x=>{const k=dkey(x);if(!k)return;const base=dv(x);if(!x.value.trim()||x.value.trim()===base.trim()||x.value===x.seed)return ddrop(k);
clearTimeout(dts.get(k)?.t);dts.delete(k);dput(k,{v:x.value,base,at:Date.now(),...(x.wait&&{q:1})})},
dlater=x=>{const k=dkey(x);if(!k)return;clearTimeout(dts.get(k)?.t);dts.set(k,{x,t:setTimeout(()=>dsync(x),DWAIT)})},
dflush=()=>{for(const{x}of[...dts.values()])dsync(x)},
dwhen=at=>{const t=new Date(at),p=n=>String(n).padStart(2,"0");return`${t.getMonth()+1}/${t.getDate()} ${p(t.getHours())}:${p(t.getMinutes())}`},
doffer=()=>{if(!store())return;for(const f of all("form.iedit,form.pedit,form.log,form.note"))for(const x of f.querySelectorAll("textarea,input[type=text]")){
const k=dkey(x),d=k&&!dts.has(k)?dget(k):null;if(!d)continue;const base=dv(x);if(d.v.trim()===base.trim()){ddrop(k);continue}if(x.value!==base)continue;
if(!f.matches("form.iedit,form.pedit")){x.value=d.v;if(f.matches(".ned")){const late=f.dataset.id&&typeof d.base==="string"&&d.base.trim()!==base.trim();q(f,".nstate").textContent="쓰던 글을 불러왔어요"+(late?" | 그 뒤 다른 곳에서 바뀌었어요":"");if(late)nclash(f)}else q(f,".said").textContent=DBACK;continue}
if(d.q&&typeof d.base==="string"&&d.base.trim()===base.trim()){x.value=d.v;const l=x.closest("label.ttl"),v=cellOf(x);if(l)l.hidden=false;if(v){v.hidden=true;v.nextElementSibling.hidden=false;grow(x)}x.held=x.value;stuck(f,x);waitOn(x,f,1);continue}
if([...f.querySelectorAll(".draft")].some(p=>p.k===k))continue;const p=document.createElement("p"),m=document.createElement("span"),one=t=>t.trim().replace(/\s+/g," "),all1=one(d.v),tail=all1.length>40&&!!one(base)&&all1.startsWith(one(base).slice(0,40)),cut=tail?"..."+all1.slice(-40):all1.slice(0,40)+(all1.length>40?"...":"");
p.className="draft";p.setAttribute("role","status");p.k=k;p.x=x;
m.textContent=`${DNAME[x.name]??"글"} | ${dwhen(d.at)}에 이 기기에서 쓰다 만 글이 있어요. '${cut}'`+(typeof d.base==="string"&&d.base.trim()!==base.trim()?" 그 뒤 다른 곳에서 바뀌었어요. 불러온 뒤 확인하고 저장해 주세요.":"");
p.append(m);for(const[key,t]of[["use","이어 쓰기"],["drop","버리기"]]){const b=document.createElement("button");b.setAttribute("type","button");b.dataset.draft=key;b.textContent=t;p.append(" ",b)}
q(f,".said").after(p)}},
// 이어 쓰기는 칸을 열고 남은 글을 넣기만 한다. 저장은 평소처럼 칸을 벗어날 때 한다. 칸을 못 열면(보기만 되는 기기) 안내를 다시 건다
dtake=async b=>{const p=b.closest(".draft"),x=p.x,k=p.k,d=dget(k);p.remove();if(b.dataset.draft==="drop"||!d)return ddrop(k);if(!x.isConnected)return doffer();
if(x.closest("label.ttl"))await openTitle();else if(!cellOf(x).hidden)await liveOpen(cellOf(x));if(x.hidden)return doffer();
x.value=d.v;grow(x);x.focus();x.dispatchEvent(new Event("input",{bubbles:true}))},
lost=(n,v)=>{const t=document.createElement("textarea");t.name="left";t.readOnly=true;t.setAttribute("aria-label","칸이 없어 넣지 못한 글");t.value=v;q(n,".said").before(t)},
ask=(w,text,keys)=>{const a=q(w,".ask");w.classList.add("asking");a.textContent=text;a.hidden=false;for(const[k,label,bad]of keys){const b=document.createElement("button");
b.setAttribute("type","button");if(bad)b.setAttribute("class","bad");b.dataset.wipe=k;b.textContent=label;a.append(" ",b)}},
shut=w=>{const a=q(w,".ask");w.classList.remove("asking");a.hidden=true;a.textContent=""},
sureSync=i=>{const w=i.closest(".wipe"),ok=i.value.trim()===w.sure;q(w,".ask").querySelectorAll("button.bad").forEach(b=>b.disabled=!ok)},
sure=(w,t)=>{const a=q(w,".ask"),i=document.createElement("input");w.sure=t;i.type="text";i.className="sure";i.autocomplete="off";i.placeholder=t;i.setAttribute("aria-label","지울 제목 입력");
a.insertBefore(i,a.querySelector("button"));if(t)a.querySelectorAll("button.bad").forEach(b=>b.disabled=true)},
purging=(w,r)=>{const t=q(document,"h1")?.textContent??"",n=r.counts,also=[n.item_events&&`변경 기록 ${n.item_events}줄`,n.links&&`연결 ${n.links}개`].filter(Boolean).join("과 ");
if(r.inside){ask(w,`'${t}' 안에 항목이 ${r.inside}개 있어요. 되돌릴 수 없어요. 지우려면 제목을 똑같이 입력하세요.`,[["yes","프로젝트만 지우기 (안의 항목은 인박스로)",1],["all",`안의 항목까지 ${r.inside}개 모두 지우기`,1],["no","취소"]]);return sure(w,t)}
ask(w,`'${t}' 항목을 완전히 지워요.${also?` ${also}도 함께 사라져요.`:""} 되돌릴 수 없어요. 지우려면 제목을 똑같이 입력하세요.`,[["yes","완전 삭제",1],["no","취소"]]);sure(w,t)},
clearing=(w,r)=>{const n=r.counts,g=n.item_events+n.trimmed;if(!g)return calm(q(w,".said"),"지울 기록이 없어요");
ask(w,`이전 변경 기록 ${g}줄을 지워요. 지금 값은 그대로예요. 미룸 횟수와 과거 날짜 화면은 달라질 수 있고, 되돌릴 수 없어요.`,[["yes","기록 지우기",1],["no","취소"]])},
// 원고 고르기의 「보관한 원고」와 원고 화면 차례의 「원고 삭제」: 원고와 그 안의 글을 지운다. 자료집으로 옮긴 시트처럼 원고 밖에 놓인 것은 남는다
bookGone=(w,r)=>{const t=w.dataset.title;ask(w,`'${t}' 원고와 그 안의 글 ${r.inside}개를 완전히 지워요.${r.kept?` 원고 밖에 놓인 ${r.kept}개(자료집 시트 ${r.kept_sheets}개)는 남아요.`:""} 되돌릴 수 없어요. 지우려면 제목을 똑같이 입력하세요.`,[["yes","완전 삭제",1],["no","취소"]]);sure(w,t)},
// 원고 화면의 「휴지통 비우기」(제목 없음: 지울 글 수를 입력)와 아래에 글이 있는 휴지통 글의 「완전 삭제」(제목을 입력)
emptying=(w,r)=>{const t=w.dataset.title,n=r.inside;if(!n)return calm(q(w,".said"),"지울 글이 없어요");const more=`${n}개(${r.chars.toLocaleString("ko-KR")}자${r.snapshots?`, 스냅샷 ${r.snapshots}개`:""})`;
if(t){ask(w,`'${t}' 글과 그 아래 글까지 ${more}를 완전히 지워요. 되돌릴 수 없어요. 지우려면 제목을 똑같이 입력하세요.`,[["yes","완전 삭제",1],["no","취소"]]);return sure(w,t)}
const names=r.titles.map(x=>`'${x}'`).join(", ")+(n>r.titles.length?` 외 ${n-r.titles.length}개`:"");
ask(w,`휴지통의 글 ${more}를 완전히 지워요: ${names}. 되돌릴 수 없어요. 지우려면 글 수 ${n}을 입력하세요.`,[["yes","휴지통 비우기",1],["no","취소"]]);sure(w,String(n))},
picks=f=>[...f.querySelectorAll("[name=t]")].filter(x=>x.checked).map(x=>x.value),few=a=>a.slice(0,8).join(", ")+(a.length>8?` 외 ${a.length-8}개`:""),
tagSync=f=>{const op=q(f,"select").value,i=q(f,"[name=target]"),names=picks(f);i.hidden=op==="delete";
i.placeholder=op==="rename"?"새 이름":op==="add"?"추가할 태그":names.length>1?`비우면 '${names[0]}'로 합쳐요`:"합칠 이름";
q(f,".picked").textContent=names.length?`선택한 태그 ${names.length}개: ${few(names)}`:"선택한 태그 없음";q(f,".ask").hidden=true;q(f,".said").textContent=""},
tagGo=async b=>{const f=b.closest(".tagform"),said=q(f,".said"),ask=q(f,".ask"),go=b.dataset.tagGo==="yes",tag_op=q(f,"select").value,names=picks(f),typed=q(f,"[name=target]").value.trim(),
target=tag_op==="merge"&&names.length>1?typed||names[0]:typed,body=tag_op==="add"?{scope:names}:{names};
said.classList.remove("note");if(!names.length)return said.textContent="태그를 먼저 선택해 주세요";if(tag_op==="merge"&&!target)return said.textContent="합칠 태그를 2개 이상 선택하거나 이름을 입력해 주세요";if(tag_op!=="delete"&&!target)return said.textContent="이름을 입력해 주세요";
const[c,r]=await call("/edit",{op:"tags",tag_op,...body,...(tag_op!=="delete"&&{target}),...(go&&{apply:true})});
if(c!==200)return said.textContent=SAY[r.error]||"처리하지 못했어요";if(go)return location.reload();
ask.hidden=false;ask.textContent="";const y=document.createElement("button");y.setAttribute("type","button");y.dataset.tagGo="yes";y.textContent="실행";ask.append(y);
const what=tag_op==="delete"?`${few(names)} 지우기`:tag_op==="add"?`${few(names)}에 ${target} 추가`:`${few(names.filter(n=>n!==target))} -> ${target}`;
calm(said,`${what} | 항목 ${r.count}개가 바뀌어요`+(r.samples.length?`: ${r.samples.slice(0,3).join(", ")}`:""))},
tagUndo=async b=>{const[c,r]=await call("/edit",{op:"tags-undo",op_id:+b.dataset.tagUndo});if(c===200)location.reload();else b.textContent=SAY[r.error]||"되돌리지 못했어요"},
wipe=async b=>{const w=b.closest(".wipe"),k=b.dataset.wipe;if(w.busy)return;if(k==="no")return shut(w);if((w.op==="purge"||w.op==="ms-purge"||w.op==="ms-empty")&&(k==="yes"||k==="all")){const i=q(w,".sure");if(i&&i.value.trim()!==w.sure)return i.focus()}const look=k==="purge"||k==="clear"||k==="ms-purge"||k==="ms-empty";if(look)w.op=k;
const inside=w.inside;shut(w);q(w,".said").textContent="";hold(w,1);
const[c,r]=await call("/edit",{op:w.op,id:+w.dataset.id,...(!look&&{apply:true}),...(k==="all"&&{contents:true,inside}),...((w.op==="ms-purge"||w.op==="ms-empty")&&!look&&{inside})});hold(w,0);
if(c!==200)return told(w,c,r);if(look){w.inside=r.inside;return w.op==="purge"?purging(w,r):w.op==="ms-purge"?bookGone(w,r):w.op==="ms-empty"?emptying(w,r):clearing(w,r)}
if(w.op==="ms-purge"||w.op==="ms-empty"){if(w.dataset.back)location.href=w.dataset.back;else reload();return}if(w.op==="purge"){location.href=w.dataset.back||BACK[w.dataset.kind];return}await reload();const n=q(document,".wipe");if(n)calm(q(n,".said"),`변경 기록 ${r.counts.item_events+r.counts.trimmed}줄을 지웠어요`)},
iop=async b=>{const f=b.closest("[data-version]"),op=b.dataset.iop;if(f.busy)return;hold(f,1);
const[c,r]=await call("/edit",{op,id:+f.dataset.id,version:+f.dataset.version,...(b.dataset.to?{to:+b.dataset.to}:{})});hold(f,0);
if(c!==200){if(r.error==="version_conflict"&&r.item){f.dataset.version=r.item.version;await reload()}return told(q(document,".iacts")||f,c,r)}
if(op==="back")return location.assign("/item/"+f.dataset.id);
if(op==="done"||op==="drop")undo(f.dataset.id,r.item?.version,f.dataset.kind==="task"?"reopen":"restore",q(document,"h1")?.textContent,op==="drop"&&f.dataset.kind!=="task"?"삭제했어요":op);return reload()},
// 메모를 다른 노트 끝에 붙이기(napp): 더보기의 「다른 노트에 붙이기」 가 찾기 칸을 열고, 이름을 치면 노트를 찾아(빠른 이동과 같은 찾기) 줄로 보인다.
// 고르면 묻지 않고 바로 붙이고 메모는 휴지통으로 간다. 「되돌리기」 가 8초 뜬다(붙인 노트 본문을 붙이기 전 판으로, 메모는 복원)
NAPP={note_full:"붙이면 노트가 너무 길어져요(4만 자까지). 붙이지 않았어요.",not_a_note:"지운 노트이거나 노트가 아니라서 붙일 수 없어요.",not_found:"그 노트를 찾지 못했어요. 다시 찾아 주세요."},
nfind=i=>{clearTimeout(i.tm);i.tm=setTimeout(async()=>{const p=i.closest(".napp"),l=q(p,".nappl"),v=i.value.trim(),me="/item/"+q(document,".iacts")?.dataset.id;let rows=[];
if(v)try{const r=await fetch("/go?q="+encodeURIComponent(v),{cache:"no-store"});rows=(await r.json()).items.filter(x=>x.kind==="note"&&x.href!==me)}catch{}
if(i.value.trim()!==v)return;l.replaceChildren(...rows.map(x=>{const li=document.createElement("li"),b=document.createElement("button");b.setAttribute("type","button");b.className="nappgo";b.dataset.to=x.href.split("/").pop();b.textContent=x.title;li.append(b);return li}));
const s=q(p,".said");if(v&&!rows.length)calm(s,"그런 이름의 노트가 없어요");else s.textContent=""},200)},
napp=async b=>{let p=b.closest(".napp");const ia=q(document,".iacts"),name=b.textContent;if(p.busy||!ia)return;hold(p,1);
const[c,r]=await call("/edit",{op:"napp",id:+ia.dataset.id,version:+ia.dataset.version,to:+b.dataset.to});hold(p,0);
if(c!==200){if(r.error==="version_conflict"){await reload();p=q(document,".panel.napp");if(!p)return;p.hidden=false}
const s=q(p,".said");s.classList.remove("note");return s.textContent=c===504?SAY.api_timeout:NAPP[r.error]??(Object.hasOwn(SAY,r.error)?SAY[r.error]:SAY[""])}
undo(r.into.id+","+ia.dataset.id,r.into.version+","+r.item.version,"back,restore",null,`'${name}'에 붙였어요`,[{to:r.into.was},{}]);return reload()},
UNDO={done:"완료했어요",drop:"취소했어요"},BACK={task:"/tasks",note:"/notes",log:"/",event:"/events",project:"/projects"},
undo=(id,v,op,title,did,prev)=>{if(v==null)return;let t=q(document,"#undo");if(!t){t=document.createElement("div");t.setAttribute("id","undo");
t.setAttribute("role","status");q(document,"body").append(t)}const b=document.createElement("button");b.setAttribute("type","button");
b.className="undo";b.dataset.id=id;b.dataset.v=v;b.dataset.op=op;b.prev=prev;b.textContent="되돌리기";
t.textContent=`${title?`'${title}' `:""}${UNDO[did]??did}. `;t.append(b);show(t)},
show=t=>{t.hidden=false;clearTimeout(t.tm);t.tm=setTimeout(()=>t.hidden=true,8000)},
// 붙이기 되돌리기는 걸음마다 동작이 다르다(op 와 prev 가 걸음 수만큼: 본문 되돌리기 back, 메모 복원 restore).
// 붙인 노트가 그 뒤에 또 바뀌었거나(첫 걸음 version_conflict) 없어졌으면(not_found) 그 본문은 두고 메모만 살린 뒤 그렇게 알린다
unwind=async b=>{const t=b.closest("#undo"),vs=b.dataset.v.split(","),ops=b.dataset.op.split(",");if(b.disabled)return;b.disabled=true;let c,r,half=0;
for(const[i,id]of b.dataset.id.split(",").entries()){[c,r]=await call("/edit",{op:ops[i]??ops[0],id:+id,version:+vs[i],...(Array.isArray(b.prev)?b.prev[i]:b.prev)});
if(c!==200){if(ops.length>1&&!i&&(r.error==="version_conflict"||r.error==="not_found")){half=r.error==="not_found"?2:1;continue}break}}
if(c===200&&half){t.textContent=half>1?"메모는 되살렸어요. 붙인 노트는 그 뒤에 없어졌어요.":"메모는 되살렸어요. 붙인 노트는 그 뒤에 바뀌어서 붙인 글이 그대로 있어요.";show(t);return reload()}
if(c===200){t.hidden=true;if(r.item?.day&&q(document,"form.evq")&&("day"in(b.prev??{})||"end_day"in(b.prev??{})))history.replaceState(history.state,"",calTo(r.item.day,r.item.id));return reload()}
t.textContent=c===504?SAY.api_timeout:Object.hasOwn(SAY,r.error)?SAY[r.error]:SAY[""];show(t);return reload()},
rowTitle=li=>{const s=li.children[1],x=[...s.children].map(c=>c.textContent).join(""),t=s.textContent;return t.slice(0,t.length-x.length).trim()},pnew=async f=>{const i=q(f,"[name=pname]"),v=i.value.trim();if(!v||f.busy)return;f.rid||=hex();hold(f,1);
const ty=f.dataset.type,up=q(f,"select[name=parent]")?.value,[c,b]=await call("/edit",{op:"pnew",request_id:f.rid,pname:v,subkind:f.dataset.kind,...(ty&&{type:ty}),...(up&&{parent:+up})});hold(f,0);
if(c===200){f.rid=null;location.href=(ty?"/write/":"/project/")+b.item.id;return}if(b.error==="source_key_reused")f.rid=null;told(f,c,b)},
// 있는 노트 편집기(/item/<id>/edit, form.ned[data-id]). 마지막으로 저장된 값(f.orig, 처음에는 nedWas)과 달라진 칸만 본문 고치기(iset)로 보낸다.
// 서버 자동 저장(2026-12-21, 노트 4-2). 저장해도 편집기에 머문다(판과 저장된 값만 새로 맞추고 위 막대에 「저장됨 시:분」). 서버로는 드물게 보낸다:
// 마지막으로 손댄 지 data-idle 초(30초)가 지났을 때, 화면을 가리거나 떠날 때, 「저장」·⌘Enter 를 누를 때. 바뀐 칸이 없으면 보내지 않는다. 글자는 지금처럼 치는 대로 기기에 남는다(쓰던 글 보관).
// 화면 안의 링크(「노트」, 목록, 나무, 메뉴)나 Esc 로 떠날 때는 먼저 저장하고 그 링크로 간다. 저장하지 못했으면 한 번 멈춰 알리고, 다시 누르면 간다(글은 기기에 남아 있다).
// 다른 곳에서 먼저 바뀌었으면(version_conflict) 덮어쓰지 않는다: 자동 저장을 멈추고(f.clash) 알린다. 「저장」 을 직접 누르면 그때 이 글로 저장한다(먼저 바뀐 글은 버전 관리에 남는다).
// 기기에 남아 있던 쓰던 글을 되살렸는데 그 뒤 다른 곳에서 바뀌었을 때도 같다(doffer). 보낸 요청이 닿았는데 답만 잃었으면 다음 저장이 판 겹침으로 오는데, 서버의 값이 그때 보낸 값(f.sent)과 같으면 내 저장으로 보고 잇는다.
// data-hold 가 있는 노트(「자동 반영」 공유를 켰거나 공유 상태를 못 읽음)는 자동으로 보내지 않고 「저장」 을 누를 때만 보낸다(결정 11: 쓰다 만 글이 바깥 사본으로 나가지 않게). 그 안내는 서버가 .said 에 적어 둔다(f.rest).
nedTags=f=>[...f.querySelectorAll("button.nt")].filter(x=>x.getAttribute("aria-pressed")==="true").map(x=>x.dataset.tag),
nedWas=f=>{const g=n=>dv(f.querySelector(`[name=${n}]`));return{title:g("title"),body:g("body"),day:g("day")||null,project_id:g("project_id")?+g("project_id"):null,tag_list:nedTags(f)}},
nedNow=f=>{const g=n=>f.querySelector(`[name=${n}]`).value;return{title:g("title").trim(),body:g("body"),day:g("day")||null,project_id:g("project_id")?+g("project_id"):null,tag_list:nedTags(f)}},
nedCh=f=>{const now=nedNow(f),ch={};for(const k in now)if(!same(now[k],f.orig[k]))ch[k]=now[k];return[now,ch]},
nedF=()=>document.querySelector("form.ned[data-id]"),
NCLASH="다른 곳에서 먼저 바뀌었어요. 덮어쓰지 않고 자동 저장을 멈췄어요. 쓴 글은 여기 남아 있어요. '저장'을 누르면 이 글로 저장하고, 먼저 바뀐 글은 버전 관리에 남아요.",
nclash=f=>{const s=q(f,".said"),a=document.createElement("a");f.clash=1;s.classList.remove("note");s.textContent=NCLASH+" ";a.href="/item/"+f.dataset.id;a.target="_blank";a.rel="noopener";a.textContent="지금 저장된 글 보기";s.append(a)},
// 저장된 값을 칸의 처음 값으로 삼는다(쓰던 글 보관과 「쓰는 중」 판정이 처음 값과 견준다). 보낸 뒤에 더 친 글은 그대로 쓰던 글이다
nedKeep=(f,now)=>{f.orig=now;for(const x of f.querySelectorAll("[name]")){const v=x.name==="project_id"?String(now.project_id??""):now[x.name]??"";
if(x.matches("select"))for(const o of x.options)o.defaultSelected=o.value===v;else x.defaultValue=x.name==="title"&&x.value.trim()===v?x.value:v}
const t=q(f,"textarea"),st=q(f,".nstate"),d=new Date,p=n=>String(n).padStart(2,"0");dsync(t);st.dataset.saved=`저장됨 ${p(d.getHours())}:${p(d.getMinutes())}`;if(t.value===now.body)st.textContent=st.dataset.saved},
// by: 0 손으로(「저장」, ⌘Enter), 1 자동(쉼, 화면 안에서 떠남), 2 자동인데 화면이 가려지거나 닫히는 중(keepalive). 저장됐거나 보낼 것이 없으면 true
nsend=async(f,by)=>{clearTimeout(f.idle);const id=+f.dataset.id,t=q(f,"textarea"),s=q(f,".said"),st=q(f,".nstate");let[now,ch]=nedCh(f);
if(!Object.keys(ch).length){if(!by){ddrop(dkey(t));st.textContent=st.dataset.saved||"바뀐 것이 없어요"}return true}
if(by&&(f.dataset.hold||f.clash))return false;if(!now.title){s.classList.remove("note");s.textContent="제목을 입력해 주세요";return false}
for(let again=1;;again=0){const body={op:"iset",id,version:+f.dataset.version,...ch};
// keepalive 요청은 브라우저가 64KB 까지만 받는다. 긴 글은 보통 요청으로 보낸다(닫히는 중이면 못 갈 수 있고, 그때 글은 기기에 남아 있다)
hold(f,1);const[c,b]=await call("/edit",body,by===2&&JSON.stringify(body).length<2e4);hold(f,0);
// 뗀 태그가 답에 남아 있으면 그 틀에 늘 붙는 태그다(core.types.tags). 칩을 다시 누르고 알린다
const kept=(ch.tag_list&&b.item?.tags||[]).filter(x=>!now.tag_list.includes(x)&&f.orig.tag_list.includes(x));
if(c===200){if(kept.length){const all=[...f.querySelectorAll("button.nt")];for(const x of all)if(kept.includes(x.dataset.tag))x.setAttribute("aria-pressed","true");now={...now,tag_list:all.map(x=>x.dataset.tag).filter(x=>now.tag_list.includes(x)||kept.includes(x))}}
f.dataset.version=b.item.version;f.clash=0;f.sent=null;nedKeep(f,now);calm(s,kept.length?`이 양식에는 '${kept.join(", ")}' 태그가 항상 붙어요`:f.rest||"");return true}
if(b.error==="version_conflict"&&b.item){const i=b.item,got={title:i.title,body:i.body??"",day:i.day??null,project_id:i.project_id??null,tag_list:i.tags??[]};f.dataset.version=i.version;
if(again&&f.sent&&same(got,f.sent)){f.orig=f.sent;f.sent=null;[now,ch]=nedCh(f);if(!Object.keys(ch).length){nedKeep(f,now);return true}continue}
f.sent=null;nclash(f);return false}
if(!c||c===504||c===500)f.sent=now;told(f,c,b);return false}},
nsave=async(f,by=0)=>{while(f.going)await f.going;f.going=nsend(f,by);try{return await f.going}finally{f.going=null}},
nedArm=f=>{f.fail=0;clearTimeout(f.idle);if(!f.dataset.hold&&!f.clash)f.idle=setTimeout(()=>{if(f.isConnected)nsave(f,1)},(+f.dataset.idle||30)*1e3)},
// 바꿔 끼워 연 편집기(노트 틀의 가운데 칸)도 같은 채비를 한다. f.leave 는 화면을 바꿔 끼우는 쪽이 떠나기 전에 부른다
nedInit=()=>{const f=nedF();if(!f||f.orig)return;f.orig=nedWas(f);f.rest=q(f,".said").textContent;f.leave=()=>nsave(f,1)},
note=async f=>{if(f.dataset.id&&f.classList.contains("ned"))return nsave(f);const t=q(f,"textarea,input[name=log]"),v=t.value.trim();if(!v||f.busy)return;
// 틀을 고른 새 노트(노트 0-6)는 첫 줄이 비면 채워진 본문 틀의 첫 줄이 제목이 된다. 제목을 적게 한다
const ty=f.querySelector("select.ntype")?.value;if(ty&&!t.value.split("\n")[0].trim()){const s=q(f,".said"),m="첫 줄에 제목을 적어 주세요.";s.classList.remove("note");s.textContent=m;return void t.addEventListener("input",()=>{if(s.textContent===m)s.textContent=""},{once:true})}
f.rid||=hex();hold(f,1);
const tags=[...f.querySelectorAll("button.nt")].filter(x=>x.getAttribute("aria-pressed")==="true").map(x=>x.dataset.tag);
if(!tags.length&&f.dataset.tag)tags.push(f.dataset.tag);const quick=f.classList.contains("quick"),r=quick?readNote(v,known(f,"areas")):{log:v,areas:[]};if(!r.log){hold(f,0);return say(f,"no_note_title")}
// 편집기(/notes/new, form.ned)는 옆 칸의 날짜와 프로젝트를 같이 보내고, 남긴 뒤 그 노트 화면으로 간다
const dy=f.querySelector("[name=day]")?.value,pj=f.querySelector("[name=project_id]")?.value;
const[c,b]=await call("/edit",{op:"note",request_id:f.rid,log:r.log,...(tags.length&&{tags}),...(r.areas.length&&{areas:r.areas}),...(dy&&{day:dy}),...(pj&&{project_id:+pj}),...(ty&&{type:ty})});hold(f,0);if(!c)return waitOn(f,f);const auto=f.wait;waits.delete(f);f.wait=0;
if(c===200){f.rid=null;t.value="";ddrop(dkey(t));if(ty)try{localStorage.removeItem("ntype")}catch{}if(f.classList.contains("ned")&&b.item?.id)return void(location.href="/item/"+b.item.id);await reload();
const n=q(document,quick?"form.note.quick":"form.note");
if(n){if(quick)q(n,".parse").textContent=`남겼어요. '${r.log.split("\n")[0]}'${r.areas.map(x=>" | @"+x).join("")}`;if(!auto)q(n,"textarea,input[name=log]").focus()}return}
if(b.error==="source_key_reused")f.rid=null;if(quick)q(f,".parse").textContent="";told(f,c,b)},
// 빠른 메모 칸의 @영역: 할 일 칸(read)처럼 아는 영역 이름만 떼어 그 영역에 붙인다. 영역이 없으면 글을 그대로 둔다
readNote=(v,areas)=>{const ws=v.split(/\s+/),keep=[],spots=[];for(let i=0;i<ws.length;i++){const w=ws[i];if(w.length>1&&w[0]==="@"){const[s,k]=named(ws,i,areas);if(s){spots.includes(s)||spots.push(s);i+=k;continue}}keep.push(w)}
return spots.length?{log:keep.join(" "),areas:spots}:{log:v,areas:[]}},
lookNote=f=>{const r=readNote(q(f,"input").value.trim(),known(f,"areas"));q(f,".parse").textContent=!r.areas.length?"":r.log?`Enter로 추가 '${r.log}'${r.areas.map(x=>" | @"+x).join("")}`:SAY.no_note_title},
// 파일 가져오기(2026-11-29): 고른 .md·.txt 를 하나씩 「노트 남기기」로 보낸다(고른 태그가 붙는다). 첫 줄이 「# 제목」이면 그 글이 제목이고, 아니면 파일 이름이 제목이다.
// 맨 앞 YAML 머리말(--- … ---)은 본문 끝의 접는 문단 「원래 속성」으로 옮긴다. UTF-8 로 읽히지 않으면 EUC-KR(윈도 메모장)로 읽는다. 줄바꿈·탭 말고 보이지 않는 글자는 뺀다.
// 요청 번호는 글과 태그의 SHA-256 앞 16바이트라, 같은 파일을 다시 가져오면 새로 만들지 않고 「이미 있음」으로 센다(HTTPS 에서만. 아니면 무작위 번호라 다시 만든다)
IMAX=40000,IFILES=50,
itext=async x=>{const b=new Uint8Array(await x.arrayBuffer());try{return new TextDecoder("utf-8",{fatal:true}).decode(b)}catch{return new TextDecoder("euc-kr").decode(b)}},
ilog=(name,raw)=>{let t=raw.replace(/\r\n?/g,"\n").replace(/[\p{Cc}\p{Cf}]/gu,c=>c==="\n"||c==="\t"?c:""),meta="";
const m=/^---\n([\s\S]*?)\n---[ \t]*(?:\n|$)/.exec(t);if(m){meta=m[1].trim();t=t.slice(m[0].length)}
const h=/^\s*#[ \t]+(.+?)[ \t#]*(?:\n|$)/.exec(t);let title=name.replace(/\.(md|markdown|txt)$/i,"").trim()||"가져온 노트",body=t;if(h){title=h[1].trim();body=t.slice(h[0].length)}
body=body.trim();if(meta)body+=(body?"\n\n":"")+"> [!note]- 원래 속성\n"+meta.split("\n").map(l=>"> "+l).join("\n");return body?`${title}\n${body}`:title},
irid=async(log,tags)=>{try{const d=await crypto.subtle.digest("SHA-256",new TextEncoder().encode(JSON.stringify([log,tags])));return Array.from(new Uint8Array(d).slice(0,16),b=>b.toString(16).padStart(2,"0")).join("")}catch{return hex()}},
nimp=async(f,files)=>{if(f.busy||!files.length)return;const s=q(f,".said");s.classList.remove("note");
if(files.length>IFILES)return s.textContent=`한 번에 ${IFILES}개까지 가져올 수 있어요`;
const tags=[...f.querySelectorAll("button.nt")].filter(x=>x.getAttribute("aria-pressed")==="true").map(x=>x.dataset.tag);
hold(f,1);let made=0,had=0,dead=0,stop="";const skip=[];
for(const[i,x]of files.entries()){calm(s,`가져오는 중 ${i+1}/${files.length}`);
if(!/\.(md|markdown|txt)$/i.test(x.name)&&!/^text\//.test(x.type)){skip.push(`${x.name}(글 파일 아님)`);continue}
if(x.size>IMAX*4){skip.push(`${x.name}(4만 자 넘음)`);continue}
let log;try{log=ilog(x.name,await itext(x))}catch{skip.push(`${x.name}(불러오지 못함)`);continue}
if([...log].length>IMAX){skip.push(`${x.name}(4만 자 넘음)`);continue}
const[c,b]=await call("/edit",{op:"note",request_id:await irid(log,tags),log,...(tags.length&&{tags})});
if(c===200){if(!b.replayed)made++;else if(b.item?.status==="cancelled")dead++;else had++;continue}
if(c===400||b.error==="secret"){skip.push(`${x.name}(${b.error==="secret"?"비밀번호처럼 보이는 글":"저장할 수 없는 글자"})`);continue}
stop=c===504?SAY.api_timeout:Object.hasOwn(SAY,b.error)?SAY[b.error]:SAY[""];break}
hold(f,0);if(made)await reload();
const n=q(document,"form.note")??f,ns=q(n,".said"),msg=[made&&`${made}개를 노트로 만들었어요.`,had&&`${had}개는 이미 있어 건너뛰었어요.`,
dead&&`${dead}개는 전에 지운 노트와 같아 다시 만들지 않았어요.`,skip.length&&`건너뜀: ${skip.join(", ")}`,stop].filter(Boolean).join(" ");
if(stop||skip.length){ns.classList.remove("note");ns.textContent=msg}else calm(ns,msg)},
hm=(h,m)=>h<24&&m<60?`${String(h).padStart(2,"0")}:${String(m).padStart(2,"0")}`:null,
clock=(w,nx,pm)=>{let m;const h=x=>pm&&x<12?x+12:x;
if(m=/^(\d{1,2}):(\d{2})(?:[-~](\d{1,2}):(\d{2}))?$/.exec(w))return[hm(h(+m[1]),+m[2]),m[3]?hm(h(+m[3]),+m[4]):null,0];
if(m=/^(\d{1,2})시(?:(반)|(\d{1,2})분)?$/.exec(w)){const half=!m[2]&&!m[3]&&nx==="반",mins=!m[2]&&!m[3]&&/^(\d{1,2})분$/.exec(nx??"");
return[hm(h(+m[1]),m[2]||half?30:+(m[3]??(mins?mins[1]:0))),null,half||mins?1:0]}return null},
// 반복 낱말: 「매주」로 시작하면 바로 뒤의 요일(월수금·평일)과 끝(12/31까지·10번)까지가 반복 글이다. 뜻은 서버가 읽는다(repeat::parse)
REP0=/^(매일|매주|매달|매월|매년|매해|격일|격주|격월|\d{1,2}(일|주|달|개월|년)마다)$/,REP1=/^(평일|주말|[월화수목금토일]+(요일)?|(\d{4}-\d{2}-\d{2}|\d{1,2}\/\d{1,2})까지|\d{1,3}(번|회))$/,
readEv=(raw,today,who=new Set(),areas=new Set())=>{const t=ymd(today),ws=raw.trim().split(/\s+/),title=[],rep=[],withs=[],spots=[];let day=null,s=null,e=null,all=false,end=null;
for(let i=0;i<ws.length;i++){const w=ws[i],ap=w==="오전"||w==="오후",j=ap?i+1:i;
if(w.length>1&&w[0]==="@"){const[s,k]=named(ws,i,areas);if(s){spots.includes(s)||spots.push(s);i+=k;continue}
const[n,m,shown]=whoAt(ws,i,who);if(n){withs.includes(n)||withs.push(n);title.push(shown);i+=m;continue}}
if(!rep.length&&REP0.test(w)){rep.push(w);while(REP1.test((ws[i+1]??"").replace(/[\u00b7,]/g,"")))rep.push(ws[++i]);continue}
const til=!end&&w.length>1&&w[0]==="~"?when(w.slice(1),ws[i+1],ws[i+2],t):null;
if(til&&til[0]){end=iso(til[0]);i+=til[1]-1;const n=ws[i+1]==="오전"||ws[i+1]==="오후",c=clock(ws[i+(n?2:1)]??"",ws[i+(n?3:2)],ws[i+1]==="오후");
if(c&&c[0]&&!c[1]){e=c[0];i+=(n?2:1)+c[2]}continue}
if(w==="종일"&&!s&&!all){all=true;continue}
const c=s||all?null:clock(ws[j]??"",ws[j+1],w==="오후");
if(c&&c[0]&&(!c[1]||c[1]>c[0])){[s,e]=c;i=j+c[2];continue}
const got=day?null:when(w,ws[i+1],ws[i+2],t);if(got&&got[0]){day=iso(got[0]);i+=got[1]-1;continue}title.push(w)}
return{title:title.join(" "),day,s,e,end,rep:rep.join(" "),areas:spots,with:withs}},
evSpan=(r,d)=>r.end&&r.end>d?`${mdw(d)} ${r.s||"종일"} ~ ${mdw(r.end)}${r.e?" "+r.e:""}`:`${mdw(d)} ${r.s?r.s+(r.e?"~"+r.e:""):"종일"}`,
evLine=(r,d)=>evSpan(r,d)+(r.rep?` | 반복 ${r.rep}`:"")+(r.areas??[]).map(x=>" | @"+x).join("")+(r.with??[]).map(x=>" | @"+x).join(""),
lookEv=f=>{const v=q(f,"input").value.trim(),p=q(f,".parse");if(!p)return;if(!v)return p.textContent="";const r=readEv(v,f.dataset.today,whoSet(f),known(f,"areas"));
p.textContent=r.title?`Enter로 추가 '${r.title}' | ${evLine(r,r.day??f.dataset.day)}${f.dataset.tzn&&r.s?` | ${f.dataset.tzn} 시각`:""}`:SAY.no_ev_title},
addEv=async f=>{const i=q(f,"input"),v=i.value.trim();if(!v||f.busy)return;const r=readEv(v,f.dataset.today,whoSet(f),known(f,"areas"));
if(!r.title)return say(f,"no_ev_title");const day=r.day??f.dataset.day;f.rid||=hex();hold(f,1);
const body={op:"event",request_id:f.rid,title:r.title,day,...(r.s&&{starts_at:r.s}),...(r.e&&{ends_at:r.e}),...(r.end&&r.end!==day&&{end_day:r.end}),...(r.rep&&{repeat:r.rep}),...(f.dataset.tz&&r.s&&{tz:f.dataset.tz}),...(r.areas.length&&{areas:r.areas}),...(r.with.length&&{with:r.with}),...(r.title!==v&&{text:v})},[c,b]=await call("/edit",body);
hold(f,0);if(!c&&store())return oqueue(f,body,r.title,{title:v});if(c===200){f.rid=null;i.value="";await reload();const n=f.matches(".evsheet")&&f.isConnected&&!f.classList.contains("out")?f:q(document,`form.evadd[data-day="${f.dataset.day}"]`);
if(n){q(n,".parse").textContent=`추가했어요. '${r.title}' | ${evLine(r,day)}`;q(n,"input").focus()}return}
if(b.error==="source_key_reused")f.rid=null;say(f,b.field==="ends_at"?"bad_time":b.field==="end_day"?"bad_range":b.field==="repeat"?"bad_repeat":c===504?"api_timeout":b.error)},
log=async f=>{const t=q(f,"textarea"),v=t.value.trim(),id=f.dataset.id;if(!v||f.busy)return;f.rid||=hex();hold(f,1);
const[c,b]=await call("/edit",{op:"log",id:+id,request_id:f.rid,log:v});hold(f,0);if(!c)return waitOn(f,f);const auto=f.wait;waits.delete(f);f.wait=0;
if(c===200){f.rid=null;t.value="";ddrop(dkey(t));await reload();if(!auto)q(document,`form.log[data-id="${id}"]`)?.querySelector("textarea").focus();return}
if(b.error==="source_key_reused")f.rid=null;told(f,c,b)},
review=async b=>{const li=b.closest("li[data-pid]"),card=b.closest(".card"),op=b.dataset.rv;if(li.busy)return;hold(li,1);
const[s,r]=await call("/edit",{op,id:+li.dataset.pid,...((op==="keep"||op==="fresh")&&{request_id:hex()})});hold(li,0);
if(s===200)return reload();told(card,s,r)},
WD="일월화수목금토",ymd=s=>{const[y,m,d]=s.split("-").map(Number);return new Date(Date.UTC(y,m-1,d))},
iso=t=>t.toISOString().slice(0,10),plus=(t,n)=>new Date(t.getTime()+n*864e5),
mdw=s=>{const t=ymd(s),y=s.slice(0,4),now=q(document,"[data-today]")?.dataset.today.slice(0,4);return`${!now||y===now?"":y+"년 "}${t.getUTCMonth()+1}/${t.getUTCDate()}(${WD[t.getUTCDay()]})`},
REL={"오늘":0,"내일":1,"모레":2,"글피":3},
when=(w,nx,nx2,t)=>{let m;if(w in REL)return[plus(t,REL[w]),1];
if(m=/^(\d{1,2})\/(\d{1,2})$/.exec(w))return[ahead(t,+m[1],+m[2]),1];
if((m=/^(\d{1,2})월$/.exec(w))&&(nx=/^(\d{1,2})일$/.exec(nx??"")))return[ahead(t,+m[1],+nx[1]),2];
if((m=/^(\d{1,3})일(후|뒤)?$/.exec(w))&&(m[2]||/^(후|뒤)$/.test(nx??"")))return[plus(t,+m[1]),m[2]?1:2];
const mon=plus(t,7-(t.getUTCDay()+6)%7),wk=x=>"월화수목금토일".indexOf((/^([월화수목금토일])요일$/.exec(x??"")??[])[1]);
if(w==="다음주"||w==="다음"&&nx==="주"){const k=w==="다음주"?1:2,i=wk(k===1?nx:nx2);return i<0?[mon,k]:[plus(mon,i),k+1]}
if((m=wk(w))>=0)return[plus(t,(m+1-t.getUTCDay()+7)%7||7),1];return null},
ahead=(t,mo,d)=>{let x=new Date(Date.UTC(t.getUTCFullYear(),mo-1,d));if(x.getUTCMonth()!==mo-1)return null;
if(x<t)x=new Date(Date.UTC(t.getUTCFullYear()+1,mo-1,d));return x},
nm=s=>s.normalize("NFC").toLowerCase().replace(/\s+/g," ").trim(),
listed=(f,k)=>{try{return JSON.parse(f.dataset[k]||"[]")}catch{return[]}},
known=(f,k="names")=>new Set(listed(f,k).map(nm)),
named=(ws,i,names)=>{for(let j=ws.length;j>i;j--){const s=ws.slice(i,j).join(" ").slice(1).replace(/[,.]$/,"");if(names.has(nm(s)))return[s,j-i-1]}return[null,0]},
read=(raw,today,names=new Set(),areas=new Set(),who=new Set())=>{const t=ymd(today),ws=raw.trim().split(/\s+/),title=[],tags=[],spots=[],withs=[];let day=null,proj=null,rep=null;
for(let i=0;i<ws.length;i++){const w=ws[i];if(w.length>1&&w[0]==="+"&&!proj){const[s,k]=named(ws,i,new Set([...names,...areas]));proj=s??w.slice(1).replace(/[,.]$/,"");i+=k;continue}
if(w.length>1&&w[0]==="@"){const[s,k]=named(ws,i,areas);if(s){spots.includes(s)||spots.push(s);i+=k;continue}
const[n,m,shown]=whoAt(ws,i,who);if(n){withs.includes(n)||withs.push(n);title.push(shown);i+=m;continue}}
if(w.length>1&&w[0]==="#"){const g=w.slice(1).replace(/[,.]$/,"");tags.includes(g)||tags.push(g);continue}
if(!rep&&REP0.test(w)&&(rep=repAt(ws,i))){i+=rep.n;continue}
const got=day?null:when(w,ws[i+1],ws[i+2],t);if(got&&got[0]){day=iso(got[0]);i+=got[1]-1;continue}title.push(w)}
const inbox=proj===INBOX;return{title:title.join(" "),day,proj:inbox?null:proj,inbox,tags,areas:spots,with:withs,rep:rep?.text??"",dom:rep?.dom??0,first:rep?.first}},
// 할 일 칸의 반복 말(D-8272): 「매주 월 회의」, 「매달 10일 대금 납부」, 「2주마다 청소」. 낱말은 일정 칸과 같고(REP0·REP1) 뜻은 서버가 읽는다(repeat::parse).
// 요일은 매주·N주마다 뒤에서만, 「10일」은 매달 뒤에서만 반복 말이다. 「10일」은 규칙이 아니라 첫 날짜에 담긴다(매달 반복은 그 날짜의 날을 따른다).
// 첫 날짜는 기준 날(글에 쓴 날짜, 없으면 칸의 날짜, 없으면 오늘)부터 처음 맞는 날이다. 서버가 못 읽을 모양(0주마다, 끝이 둘)은 반복으로 보지 않고 제목에 남긴다
repAt=(ws,i)=>{const w0=ws[i],u=/^(매일|격일)$|일마다$/.test(w0)?"day":/^(매주|격주)$|주마다$/.test(w0)?"week":/^(매년|매해)$|년마다$/.test(w0)?"year":"month";
if(/^0+\D/.test(w0))return null;const text=[w0],wd=new Set;let n=0,dom=0,ends=0,m;
for(;;n++){const x=(ws[i+n+1]??"").replace(/[\u00b7,]/g,"");
if(u==="month"&&!dom&&(m=/^(\d{1,2})일$/.exec(x))&&+m[1]>0&&+m[1]<32&&!/^(후|뒤)$/.test(ws[i+n+2]??"")){dom=+m[1];continue}
if(!REP1.test(x))break;
if(/까지$|\d(번|회)$/.test(x)){if(ends++||/^0+(번|회)$/.test(x))return null}
else{if(u!=="week")break;for(const c of x==="평일"?"월화수목금":x==="주말"?"토일":x.replace("요일",""))wd.add(WD.indexOf(c))}
text.push(ws[i+n+1])}
return{text:text.join(" "),n,dom,first:b=>{let t=ymd(b);for(let k=0;k<400&&!(dom?t.getUTCDate()===dom:!wd.size||wd.has(t.getUTCDay()));k++)t=plus(t,1);return iso(t)}}},
// 할 일의 날짜: 반복이면 기준 날부터 처음 맞는 날, 아니면 글의 날짜나 칸의 날짜(d)
dday=(r,d,today)=>r.rep?r.first(r.day??d??today):r.day??d,
// @ 뒤 이름이 사람, 장소면 [이름, 더 읽은 낱말 수, 제목에 남길 글]. 이름 뒤에 조사가 붙어도 안다(「@김원장에게」). 제목에는 @ 만 뗀다
JOSA=["이랑","에게","한테","에서","께","님","과","와","랑","의","은","는","이","가","을","를","에"],
whoAt=(ws,i,who)=>{if(!who.size)return[null,0,null];for(let j=ws.length;j>i;j--){const raw=ws.slice(i,j).join(" ").slice(1),s=raw.replace(/[,.]$/,"");if(who.has(nm(s)))return[s,j-i-1,raw];
for(const p of JOSA)if(s.length>p.length&&s.endsWith(p)&&who.has(nm(s.slice(0,-p.length))))return[s.slice(0,-p.length),j-i-1,raw]}return[null,0,null]},
// 사람과 장소: 칸의 data-who([[이름, 종류], …]). 일정 칸은 처음 눌렀을 때 화면 서버에서 받아 둔다(/canvas.json?who=1)
whos=f=>listed(f,"who").filter(x=>Array.isArray(x)&&typeof x[0]==="string"),
whoSet=f=>new Set(whos(f).map(x=>nm(x[0]))),
WHO_WORD={person:"사람",place:"장소",area:"영역",client:"거래처",project:"프로젝트"},
whoLoad=async f=>{if(f.dataset.who&&f.dataset.areas||f.whoAsked)return;f.whoAsked=1;try{const r=await fetch("/canvas.json?who=1",{cache:"no-store"});if(!r.ok)return;const b=await r.json(),w=b.who??[];
f.dataset.who||=JSON.stringify(w.filter(x=>x[2]==="person"||x[2]==="place").map(x=>[x[1],x[2]]));f.dataset.areas||=JSON.stringify(w.filter(x=>x[2]==="area").map(x=>x[1]))}catch{}},
line=(r,d)=>`${d?mdw(d):"날짜 없음"}${r.rep?` | 반복 ${r.rep}${r.dom?` ${r.dom}일`:""}`:""}${r.proj?" | +"+r.proj:r.inbox?" | "+INBOX:""}${r.areas.map(x=>" | @"+x).join("")}${(r.with??[]).map(x=>" | @"+x).join("")}${r.tags.map(x=>" | #"+x).join("")}`,
plain=(r,v)=>r.title===v&&!r.rep&&!r.day&&!r.proj&&!r.inbox&&!r.tags.length&&!r.areas.length&&!r.with?.length,
token=i=>{const v=i.value,at=i.selectionStart??v.length,m=/(?:^|\s)([+@])([^+@#]*)$/.exec(v.slice(0,at));return m&&{sign:m[1],word:m[2],start:at-m[2].length-1,end:at}},
hints=f=>{const h=q(f,".hints");if(!h)return;h.textContent="";const t=token(q(f,"input"));if(!t)return;const w=nm(t.word),cap=6,late=n=>nm(n[0]).startsWith(w)?0:1;
// @ 는 영역과 사람, 장소를 함께 고른다. 후보마다 종류를 흐린 글씨로 붙인다
const pool=t.sign==="+"?listed(f,"names").map(n=>[n,""]):[...listed(f,"areas").map(n=>[n,"area"]),...whos(f)];
const hit=pool.filter(n=>nm(n[0]).includes(w)&&nm(n[0])!==w).sort((x,y)=>late(x)-late(y));
for(const[n,k]of hit.slice(0,cap)){const b=document.createElement("button");
b.setAttribute("type","button");b.setAttribute("class","sug");b.dataset.name=n;if(k)b.dataset.kind=k;b.textContent=t.sign+n;if(k)b.dataset.word=WHO_WORD[k];h.append(b," ")}
if(hit.length>cap){const m=document.createElement("span");m.setAttribute("class","m");m.textContent=`외 ${hit.length-cap}개 | 더 입력하세요`;h.append(m)}
// 친 이름이 아직 없으면 새 사람, 새 장소로 바로 만든다. 같은 이름(영역 포함)이 있으면 숨긴다
const word=t.word.trim();if(t.sign==="@"&&word&&!/[@#+]/.test(word)&&!pool.some(n=>nm(n[0])===w)&&!whoAt(["@"+word],0,whoSet(f))[0])
for(const[k,label]of[["person","새 사람으로 추가"],["place","새 장소로 추가"]]){const b=document.createElement("button");
b.setAttribute("type","button");b.setAttribute("class","sug new");b.dataset.new=k;b.dataset.name=word;b.textContent=label;h.append(b," ")}},
fit=(f,n,k)=>{const i=q(f,"input"),t=token(i);if(!t)return;const who=k==="person"||k==="place";
// 사람, 장소는 조사를 붙여 쓰도록 띄어쓰기 없이 이름 바로 뒤에 커서를 둔다
i.value=i.value.slice(0,t.start)+t.sign+n+(who?"":" ")+i.value.slice(t.end);const at=t.start+1+n.length+(who?0:1);i.focus();i.setSelectionRange?.(at,at);seen(f)},
seen=f=>f.matches("form.evadd")?(hints(f),lookEv(f)):look(f),
// 「새 사람으로 추가」: 이름만으로 만들고 후보 목록에 넣은 뒤 그 이름을 칸에 넣는다. 같은 이름이 있으면 묻는다
newWho=async(f,b)=>{const name=b.dataset.name,kind=b.dataset.new;if(f.busy)return;hold(f,1);
const[c,r]=await call("/edit",{op:"pnew",request_id:hex(),pname:name,subkind:kind});hold(f,0);
if(c===200){f.dataset.who=JSON.stringify([[name,kind],...whos(f)]);return fit(f,name,kind)}
if(r?.error==="alias_taken"){const s=q(f,".said");if(s)s.textContent=SAY.who_taken;const i=q(f,"input"),t=token(i);if(t){i.value=i.value.slice(0,t.start)+"@"+name+" "+i.value.slice(t.end);i.focus()}return}told(f,c,r)},
pin=(f,r)=>{const w=f.dataset.wname;if(r&&w&&!r.with.includes(w))r.with.push(w);return r},
look=f=>{hints(f);const v=q(f,"input").value.trim(),r=v&&pin(f,read(v,f.dataset.today,known(f),known(f,"areas"),whoSet(f))),p=q(f,".parse");if(!p)return;
p.textContent=!v||plain(r,v)?"":r.title?`Enter로 추가 '${r.title}' | ${line(r.proj||r.inbox?r:{...r,proj:f.dataset.pname},dday(r,f.dataset.day||null,f.dataset.today))}`:SAY.no_title},
mk=(li,on)=>{li.classList.toggle("sel",on);const t=q(li,"button.tick");t.setAttribute("aria-label","선택");t.setAttribute("aria-pressed",String(on))},
pick=li=>mk(li,!li.classList.contains("sel")),
bulk=async b=>{const card=b.closest(".card"),box=b.closest(".bulk");
if(b.matches(".pick")){if(card.classList.contains("picking"))return reload();close(ed);card.classList.add("picking");
b.setAttribute("aria-pressed","true");b.textContent="선택 끝내기";return card.querySelectorAll("li.carried").forEach(li=>mk(li,true))}
const rows=card.querySelectorAll("li.sel"),to=b.dataset.to,done=b.dataset.said;if(!rows.length)return say(card,"none_picked");
if(box.busy)return;hold(box,1);let n=0,skip=0,why=null;const gone=[];
for(const li of rows){const id=+li.dataset.id,[c,t]=await call("/edit?id="+id);if(c!==200){why=c===504?"api_timeout":t.error??"";break}
const k=t.task;if(/done|cancelled/.test(k.status)){skip++;continue}if(to!=="drop"&&(k.day??"")===to){n++;continue}
const[s,r]=await call("/edit",to==="drop"?{op:"drop",id,version:k.version}:{op:"set",id,version:k.version,day:to||null});
if(s===200){n++;if(to==="drop")gone.push([id,r.item?.version])}else if(r.error==="version_conflict")skip++;else{why=s===504?"api_timeout":r.error??"";break}}
hold(box,0);await reload();if(gone.length)undo(gone.map(x=>x[0]),gone.map(x=>x[1]),"reopen",null,`${n}개를 ${done}`);
const nc=q(document,".card.task");if(!nc)return;
q(nc,".said").classList.toggle("note",!skip&&why===null);q(nc,".said").textContent=[n&&!gone.length?`${n}개를 ${done}.`:"",skip?`${skip}개는 다른 곳에서 먼저 바뀌어 건너뛰었어요.`:"",
why===null?"":Object.hasOwn(SAY,why)?SAY[why]:SAY[""]].filter(Boolean).join(" ")},
chk=async b=>{const c=b.closest(".card"),k=b.dataset.key,done=b.getAttribute("aria-pressed")!=="true",g=q(b,".g"),txt=g.textContent,kids=[...g.children],
show=(on,t,...x)=>slide([...b.parentNode.children],()=>{b.setAttribute("aria-pressed",String(on));g.textContent=t;g.append(...x)});b.disabled=true;if(done)b.dataset.ticking="1";show(done,done?"×":"");
const[s,r]=await call("/edit",{op:"check",day:b.dataset.day,key:k,label:b.dataset.label,done,request_id:hex()});
if(s===200){lull.at=Date.now();await lull();return reload().then(()=>q(document,`button.chk[data-key="${k}"]`)?.focus())}show(!done,txt,...kids);told(c,s,r);
if(r.error==="view_only")c.querySelectorAll("button.chk").forEach(x=>x.disabled=true);else b.disabled=false},
// 눌러서 폭이 바뀐 단추 곁의 단추들은 미끄러져 비켜 준다(motion.js 의 flip). 시험용 DOM 에서는 바로 바뀐다
slide=(els,go)=>typeof flip==="function"?flip(els.filter(x=>x.matches?.(".chk")),go):go(),
// 완료한 줄은 바로 빠지지 않고 --t-linger 만큼 머문다. 그 사이 다른 줄을 또 완료하면 마지막 누름부터 다시 잰다(연달아 체크할 때 줄이 발밑에서 움직이지 않게).
// 움직임 줄이기거나 화면이 아닌 곳(시험용 DOM)에서는 기다리지 않는다
lull=async()=>{if(typeof matchMedia!=="function"||typeof getComputedStyle!=="function"||matchMedia("(prefers-reduced-motion:reduce)").matches)return;
let ms=0;try{ms=parseFloat(getComputedStyle(document.documentElement).getPropertyValue("--t-linger"))||0}catch{}for(let d;(d=(lull.at||0)+ms-Date.now())>0;)await new Promise(r=>setTimeout(r,d))},
// 방금 더한 줄은 바탕이 잠깐 짙었다가 돌아온다
fresh=id=>{const li=id&&q(document,`li[data-id="${id}"]`);if(!li)return;li.classList.add("fresh");setTimeout(()=>li.classList.remove("fresh"),1000)},
finish=async b=>{const li=b.closest("li[data-id]"),id=+li.dataset.id,card=b.closest(".card"),sib=[...li.parentNode.children],
done=b.dataset.op==="done",to=done?sib.slice(sib.indexOf(li)+1).find(x=>x.dataset.id)?.dataset.id:id,was=[li.className,b.getAttribute("aria-pressed")],
show=(cls,on)=>{li.className=cls;b.setAttribute("aria-pressed",on)};b.disabled=true;show(done?"done":"open",String(done));if(done){li.dataset.ticking="1";lull.at=Date.now()}
const[c,t]=await call("/edit?id="+id);if(c!==200){b.disabled=false;delete li.dataset.ticking;show(...was);return say(card,["view_only","edit_off","not_found"].includes(t.error)?t.error:"")}
const[s,r]=await call("/edit",{op:b.dataset.op,id,version:t.task.version});
if(s===200&&b.dataset.op==="done")undo(id,r.item?.version,"reopen",rowTitle(li),"done");
if(s===200&&done)await lull();
if(s===200)return reload().then(()=>(to&&q(document,`li[data-id="${to}"]`)?.querySelector("button.tick")||q(document,"form.add")?.querySelector("input"))?.focus());
b.disabled=false;delete li.dataset.ticking;show(...was);told(card,s,r)},
cell=async i=>{const f=i.closest("form.fill");if(!f||f.busy||i.value===i.defaultValue)return;f.rid||=hex();hold(f,1);
const[c,b]=await call("/edit",{op:"fill",request_id:f.rid,type:f.dataset.type,day:f.dataset.day,name:i.name,value:i.value});hold(f,0);
if(c===200){f.rid=null;i.defaultValue=i.value;const s=q(f,".said");calm(s,SAY.saved);setTimeout(()=>{if(s.textContent===SAY.saved)s.textContent=""},2000);return}
if(b.error==="source_key_reused")f.rid=null;told(f,c,b)},
// 틀 항목 표(/types/items, 노트 본문에 끼운 표)의 칸 하나. 노트 안의 칸은 본문 폼의 칸과 섞이지 않게 name 대신 data-n 을 쓴다. 줄마다 차례로 보내고(판 번호가 이어진다), 틀 값 검사에 걸리면 그 말을 보인다
tcell=i=>{const tr=i.closest("[data-id]"),w=i.closest(".tview"),f=i.dataset.f,chk=i.type==="checkbox",raw=chk?i.checked:i.value.trim();if(String(raw)===i.dataset.was)return;
tr.go=(tr.go||Promise.resolve()).then(async()=>{const v=chk?raw:f==="number"&&raw!==""&&isFinite(+raw)?+raw:f==="multiselect"?raw.split(",").map(x=>x.trim()).filter(Boolean):raw,s=q(w,".said");
const[c,b]=await call("/edit",{op:"cell",id:+tr.dataset.id,version:+tr.dataset.version,name:i.name||i.dataset.n,value:v});
if(c===200){if(tr.matches("li")){location.reload();return 1}tr.dataset.version=b.item.version;i.dataset.was=String(raw);calm(s,SAY.saved);setTimeout(()=>{if(s.textContent===SAY.saved)s.textContent=""},2000);return}
if(b.error==="invalid_props"){s.classList.remove("note");s.textContent="이 칸에 넣을 수 없는 값이에요. 칸 종류와 선택지를 확인해 주세요.";return}told(w,c,b)})},
// 보드(.tboard)의 카드를 줄기 l 로 옮긴다. 카드의 고르기 값을 그 줄기 값(data-v)으로 바꿔 tcell 로 보내니 저장 길은 고르기와 같다. 저장되면 다시 읽은 화면에서 그 카드를 다시 잡고(tmove 표시. 다시 읽기 전에 적어 둔다), 안 되면 표시와 고르기를 되돌리고 임시로 넣은 선택지도 뺀다
tmove=(li,l)=>{const i=li&&l&&q(li,"[data-f]"),v=l?.dataset.v;let o;if(!i||l===li.closest(".bx-lane"))return;if(i.matches("select")&&![...i.options].some(x=>x.value===v))i.append(o=new Option(v,v));
i.value=v;try{sessionStorage.setItem("tmove",li.dataset.id)}catch{}tcell(i);li.go?.then(ok=>{if(ok)return;try{sessionStorage.removeItem("tmove")}catch{}i.value=i.dataset.was;o?.remove()})},
// 틀 표 맨 아래 「+ 새 항목」 줄(tfoot 의 tr.tnew). 제목과 채운 칸만 보내 그 틀의 항목을 만들고 화면을 다시 읽는다. 다시 읽은 뒤 알림과 커서는 아래 tnewDone 이 놓는다
tnew=async tr=>{if(tr.busy)return;const w=tr.closest(".tview"),s=q(w,".said"),ti=q(tr,"[data-new=title]"),title=ti.value.trim(),day=q(tr,"[data-new=day]"),props={},no=t=>{s.classList.remove("note");s.textContent=t};
if(!title){no("제목을 적어 주세요.");return ti.focus()}if(day&&!day.value){no("날짜를 선택해 주세요.");return day.focus()}
for(const i of tr.querySelectorAll("[data-f]")){const f=i.dataset.f,raw=i.type==="checkbox"?i.checked:i.value.trim(),v=f==="number"&&isFinite(+raw)?+raw:f==="multiselect"?raw.split(",").map(x=>x.trim()).filter(Boolean):raw;if(raw!==""&&raw!==false&&(!Array.isArray(v)||v.length))props[i.dataset.n]=v}
const body={op:"tnew",request_id:tr.rid||=hex(),type:tr.dataset.type,kind:tr.dataset.kind,title};if(day)body.day=day.value;if(Object.keys(props).length)body.props=props;
hold(tr,1);const[c,b]=await call("/edit",body);hold(tr,0);
if(c===200){try{sessionStorage.setItem("tnew",JSON.stringify([tr.dataset.type,title]))}catch{}return location.reload()}
if(b.error==="source_key_reused")tr.rid=null;if(b.error==="invalid_props")return no("칸 값을 확인해 주세요. 필수 칸이 비었거나 종류, 선택지에 맞지 않는 값이 있어요.");if(b.error==="invalid_change")return no("이 양식은 여기서 항목을 추가할 수 없어요. 새로고침해 주세요.");told(w,c,b)},
tnewDone=()=>{try{const d=JSON.parse(sessionStorage.getItem("tnew"));sessionStorage.removeItem("tnew");const tr=d&&[...document.querySelectorAll("tr.tnew")].find(x=>x.dataset.type===d[0]);if(!tr)return;calm(q(tr.closest(".tview"),".said"),`'${d[1]}' 항목을 추가했어요.`);q(tr,"[data-new=title]").focus()}catch{}},
picked=f=>[...f.querySelectorAll("[data-d]")].filter(x=>x.getAttribute("aria-pressed")==="true").map(x=>+x.dataset.d),
press=(f,ds)=>f.querySelectorAll("[data-d]").forEach(x=>x.setAttribute("aria-pressed",ds.includes(+x.dataset.d))),
rform=f=>({k:f.dataset.key,name:q(f,"input").value,was:q(f,"input").defaultValue,ds:picked(f),days:f.dataset.days,line:q(f,".m")?.textContent,said:q(f,".said").textContent,note:q(f,".clash")}),
rback=o=>{const home=q(document,o.k?`form.routine[data-key="${o.k}"]`:"form.routine.new"),n=home??q(document,"form.routine.new"),m=q(n,"input"),moved=o.ds.join()!==o.days,rows=[];
if(!home){if(o.name!==o.was)lost(n,o.name);return[n,o.name!==o.was]}
if(o.name!==o.was){if(m.defaultValue!==o.was&&m.defaultValue!==o.name)rows.push(`이름 '${m.defaultValue}'`);m.value=o.name}
if(moved){const now=q(n,".m")?.textContent;if(now!==o.line&&n.dataset.days!==o.ds.join())rows.push(`요일 '${now}'`);press(n,o.ds)}
n.classList.toggle("dirty",m.value!==m.defaultValue||picked(n).join()!==n.dataset.days);q(n,".said").textContent=o.said;
if(rows.length)clash(n,rows);else if(o.note)q(n,".said").after(o.note);return[n,o.name!==o.was||moved]},
rsend=async(f,body)=>{if(f.busy)return;hold(f,1);const[c,b]=await call("/edit",{op:"routine",version:+f.dataset.version,...body});hold(f,0);
if(c!==200&&b.error!=="version_conflict")return say(f,c===504?"api_timeout":b.error==="bad_request"?"bad_routine":b.error);
const me=rform(f),others=all("form.routine.dirty").filter(x=>x!==f).map(rform);if(c===200)clean(f);await reload(false,()=>clean(f));others.forEach(rback);if(c===200)return;
const[n,kept]=rback(me);say(n,kept?"kept_text":"version_conflict")},
save=f=>{const i=q(f,"input"),name=i.value.trim(),ds=picked(f),k=f.dataset.key,moved=ds.join()!==f.dataset.days;
if(!name||!ds.length&&(moved||!k))return say(f,"bad_routine");if(k&&!moved&&name===i.defaultValue)return;
rsend(f,k?{act:"set",key:k,...(name!==i.defaultValue&&{new_name:name}),...(moved&&{days:ds})}:{act:"add",name,days:ds})},
tap=(f,b)=>{const a=b?.dataset.act;if(b?.dataset.d||b?.matches(".every")){f.classList.add("dirty");
return b.dataset.d?b.setAttribute("aria-pressed",b.getAttribute("aria-pressed")!=="true"):press(f,[1,2,3,4,5,6,7])}
if(!a)return;if(a==="remove"&&!(b.armed>Date.now())){b.was??=b.textContent;b.armed=Date.now()+3000;b.textContent="한 번 더 누르면 삭제돼요";
return setTimeout(()=>{b.armed=0;b.textContent=b.was},3000)}rsend(f,{act:a,key:f.dataset.key})};
addEventListener("beforeunload",e=>{if(dirty(ed))e.preventDefault()});
// 일간 맨 위의 더하는 한 줄: 메모·할 일·일정 가운데 고른 칸만 보인다. 고른 것은 기기에 남기고, 새로 고침으로 화면이 바뀌어도 다시 맞춘다
const QF={note:"form.note",task:"form.add",event:"form.evadd",many:"form.many"},
qpick=k=>{const b=q(document,".qadd"),hit=!!k;if(!b)return;try{k?localStorage.setItem("qadd",k):k=localStorage.getItem("qadd")}catch{}if(!QF[k])k="note";stretch(hit?b:null,()=>{b.dataset.q=k});
for(const x of b.querySelectorAll("button[data-q]"))x.setAttribute("aria-pressed",String(x.dataset.q===k));return b};
qpick();on("engram:reloaded",()=>qpick());addEventListener("pageshow",()=>qpick());
on("click",e=>{const b=e.target.closest?.("button[data-q]"),f=b&&q(qpick(b.dataset.q),QF[b.dataset.q]);if(f)q(f,"input,textarea")?.focus()});
// 여러 줄 붙여넣기(2026-12-19): 봇이나 다른 앱이 만든 여러 줄을 한 번에 넣는다. 줄 앞의 [할 일]·[일정]·[메모]로 종류를 고르고(없으면 할 일),
// 목록 기호(-, *, 1.)와 빈 체크(- [ ])는 뗀다. 줄마다 그 칸과 같은 한 줄 풀이(read·readEv·readNote)로 풀어 표에 보인다. 모르는 종류와 제목 없는 줄은
// 까닭과 함께 표에 남고 보내지 않는다. 「추가」는 맞는 줄을 차례대로 보내고, 들어간 줄은 칸에서 지운다. 거절된 줄은 칸과 표에 까닭과 함께 남는다.
// 줄마다 request_id 를 기억해 두어(같은 글이 여럿이면 몇 번째인지까지) 답을 잃고 다시 눌러도 두 번 생기지 않는다
MKIND={"할 일":"task","할일":"task","일정":"event","메모":"note"},MWORD={task:"할 일",event:"일정",note:"메모"},MMAX=50,
mrows=f=>{const box=f.parentElement,src=q(box,"form.add")??f,ev=q(box,"form.evadd"),day=f.dataset.day||null,seen=new Map;
return f.querySelector("textarea").value.split("\n").filter(l=>l.trim()).map(raw=>{const n=(seen.get(raw)??0)+1;seen.set(raw,n);const row={raw,key:raw+"\n"+n};
let t=raw.trim().replace(/^(?:[-*\u2022]\s+(?:\[[ xX]?\]\s+)?|\d{1,3}[.)]\s+)/,"");const m=/^\[([^\]]{1,10})\](?:\s+|$)/.exec(t);row.k="task";
if(m){row.k=MKIND[m[1].trim()];t=t.slice(m[0].length);if(!row.k){row.v=t;row.bad=`[${m[1]}]은 여기서 넣지 못하는 종류예요`;return row}}row.v=t;
if(row.k==="task"){const r=read(t,f.dataset.today,known(src),known(src,"areas"),whoSet(src));if(!r.title){row.bad=SAY.no_title;return row}const d=dday(r,day,f.dataset.today);row.title=r.title;row.line=line(r,d);
row.body={op:"add",title:r.title,...(d&&{day:d}),...(r.proj&&{project:r.proj}),...(r.inbox&&{project_id:null}),...(r.tags.length&&{tags:r.tags}),...(r.areas.length&&{areas:r.areas}),...(r.with.length&&{with:r.with}),...(r.rep&&{repeat:r.rep}),...(!plain(r,t)&&{text:t})};return row}
if(row.k==="event"){const r=readEv(t,f.dataset.today,whoSet(src),known(src,"areas"));if(!r.title){row.bad=SAY.no_ev_title;return row}const d=r.day??day,tz=ev?.dataset.tz;row.title=r.title;row.line=evLine(r,d);
row.body={op:"event",title:r.title,day:d,...(r.s&&{starts_at:r.s}),...(r.e&&{ends_at:r.e}),...(r.end&&r.end!==d&&{end_day:r.end}),...(r.rep&&{repeat:r.rep}),...(tz&&r.s&&{tz}),...(r.areas.length&&{areas:r.areas}),...(r.with.length&&{with:r.with}),...(r.title!==t&&{text:t})};return row}
const r=readNote(t,known(src,"areas"));if(!r.log){row.bad=SAY.no_note_title;return row}row.title=r.log;row.line=r.areas.map(x=>"@"+x).join(" | ");
row.body={op:"note",log:r.log,tags:["메모"],...(r.areas.length&&{areas:r.areas})};return row})},
mlook=f=>{const rows=mrows(f),tb=q(f,"tbody"),why=f.why??new Map,ok=rows.filter(r=>!r.bad).length,bad=rows.length-ok,btn=q(f,".mgo button");tb.textContent="";
for(const r of rows.slice(0,MMAX)){const tr=document.createElement("tr"),no=r.bad??why.get(r.key);if(no)tr.className="bad";
for(const t of[r.k?MWORD[r.k]:"?",r.title??r.v,no??r.line])tr.insertCell().textContent=t;tb.append(tr)}
q(f,"table").hidden=!rows.length;const over=rows.length>MMAX;btn.disabled=!ok||over||!!f.busy;btn.textContent=ok?`${ok}줄 추가`:"추가";
q(f,".parse").textContent=over?`한 번에 ${MMAX}줄까지 넣을 수 있어요. 지금 ${rows.length}줄이에요`:rows.length?[ok&&`${ok}줄을 넣을 수 있어요`,bad&&`${bad}줄은 형식이 맞지 않아요`].filter(Boolean).join(" | "):""},
msend=async f=>{if(f.busy)return;const rows=mrows(f);if(!rows.some(r=>!r.bad)||rows.length>MMAX)return;f.rids??=new Map;f.why=new Map;hold(f,1);mlook(f);
const left=[];let made=0,stop="";
for(const r of rows){if(r.bad||stop){left.push(r.raw);continue}const rid=f.rids.get(r.key)??hex();f.rids.set(r.key,rid);
const[c,b]=await call("/edit",{...r.body,request_id:rid});if(c===200){made++;f.rids.delete(r.key);continue}left.push(r.raw);
if(!c){stop="연결이 끊겼어요. 남은 줄은 칸에 그대로 있어요. 연결되면 다시 눌러 주세요.";continue}
if(b.error==="source_key_reused")f.rids.delete(r.key);f.why.set(r.key,b.error==="unknown_project"?`'${b.project??""}' ${SAY.no_such_project}`:c===504?SAY.api_timeout:Object.hasOwn(SAY,b.error)?SAY[b.error]:SAY[""])}
const t=q(f,"textarea");t.value=left.join("\n");hold(f,0);if(made)await reload();
// 다시 그린 화면에 칸이 새로 들어왔으면(다 넣어 칸이 빈 경우) 그 칸에 알린다. 남은 줄이 있으면 칸이 그대로 남아 있다
const n=f.isConnected?f:q(document,".qadd form.many")??f;if(n!==f){n.rids=f.rids;n.why=f.why}mlook(n);
const msg=[made&&`${made}줄을 넣었어요.`,n.why.size&&`${n.why.size}줄은 넣지 못했어요. 표에서 이유를 확인하고 수정해 주세요.`,stop].filter(Boolean).join(" ");
const s=q(n,".said");if(n.why.size||stop){s.classList.remove("note");s.textContent=msg}else calm(s,msg)};
on("input",e=>{const f=e.target.closest?.("form.many");if(f){f.why=null;q(f,".said").textContent="";mlook(f)}});
on("submit",e=>{const f=e.target;if(f.matches?.("form.many")){e.preventDefault();msend(f)}});
on("keydown",e=>{const f=e.key==="Enter"&&(e.metaKey||e.ctrlKey)&&!e.isComposing&&e.target.closest?.("form.many");if(f){e.preventDefault();msend(f)}});
on("input",e=>{if(e.target.matches?.(".nappq"))return nfind(e.target);dlater(e.target)});addEventListener("pagehide",dflush);addEventListener("online",retry);addEventListener("pageshow",()=>{if(waits.size||oall().length)retry()});on("visibilitychange",()=>{if(!document.hidden&&(waits.size||oall().length))retry()});on("engram:reloaded",oshow);on("engram:out",e=>{const d=e.detail;if(!store())return;d.took=1;oqueue(d.f,d.b,d.v,d.vals)});if(store()){oshow();if(oall().some(d=>!d.bad))osoon(1)}on("visibilitychange",()=>{if(document.hidden)dflush()});on("engram:reloaded",nedInit);on("engram:reloaded",doffer);nedInit();if(store()){dsweep(DMAX);doffer()}
// 있는 노트 편집기의 자동 저장 때(위 nsend): 손댄 뒤 쉴 때, 가려지거나 닫힐 때, 화면 안의 링크로 떠날 때(먼저 저장하고 그 링크를 다시 누른다)
for(const k of["input","change","click","keyup"])on(k,e=>{const f=e.target?.closest?.("form.ned[data-id]");if(f?.orig)nedArm(f)});
on("visibilitychange",()=>{const f=document.hidden&&nedF();if(f?.orig)nsave(f,2)});addEventListener("pagehide",()=>{const f=nedF();if(f?.orig)nsave(f,2)});
document.addEventListener("click",e=>{const a=e.target?.closest?.("a[href]"),f=a&&nedF();
if(!f?.orig||e.defaultPrevented||e.button||e.metaKey||e.ctrlKey||e.shiftKey||e.altKey||a.target==="_blank"||a.hasAttribute("download")||a.getAttribute("href")[0]==="#"||f.dataset.hold||f.clash||f.fail||!Object.keys(nedCh(f)[1]).length)return;
e.preventDefault();e.stopPropagation();nsave(f,1).then(ok=>{if(ok)return a.click();f.fail=1;const s=q(f,".said");if(!f.clash)s.textContent=s.textContent.replace(/[.\s]*$/,"")+". 다시 누르면 저장하지 않고 나가요. 쓴 글은 이 기기에 남아 있어요."})},true);
// 웹에서 담기 북마클릿: 보던 페이지의 제목·주소·고른 문장(2,000자까지)을 # 뒤에 실어 편집기를 새 탭으로 연다(팝업이 막히면 그 탭에서). 주소는 이 화면의 것으로 여기서 만든다. 화면을 다시 읽어 링크가 새로 그려져도(engram:reloaded) 다시 넣는다
const nclip=()=>{const a=document.querySelector("a.nclip");if(a)a.href=`javascript:(()=>{const u=${JSON.stringify(location.origin+"/notes/new#")}+new URLSearchParams({title:document.title,url:location.href,text:String(getSelection()).slice(0,2000)});if(!window.open(u,"_blank"))location.href=u})()`};nclip();on("engram:reloaded",nclip);

on("input",e=>{const su=e.target.closest(".sure");if(su)sureSync(su);e.target.closest("form.routine")?.classList.add("dirty");const f=e.target.closest("form.add");if(f&&!f.rid)f.rid=hex();if(f)look(f);const v=e.target.closest("form.evadd");if(v){hints(v);lookEv(v)}const tf=e.target.closest(".tagform");if(tf)tagSync(tf);const qn=e.target.closest("form.note.quick");if(qn)lookNote(qn)});
on("change",e=>{const im=e.target.closest?.("input.nimp");if(im){const fs=[...im.files];im.value="";return nimp(im.closest("form"),fs)}});
// 작은 영역 페이지의 큰 영역 고르기(.upick). 고르면 바로 붙이고, 「큰 영역 없음」은 떼기만 한다. 거절되면 그 자리에 까닭을 보이고 값을 되돌린다
on("change",async e=>{const s=e.target.closest?.("select.adopt"),w=s?.closest(".upick");if(!w||w.busy)return;const was=[...s.options].find(o=>o.defaultSelected)?.value??"";hold(w,1);
const[c,b]=await call("/edit",{op:"adopt",id:+w.dataset.id,parent:s.value?+s.value:null});hold(w,0);if(c===200)return typeof reload==="function"?reload():location.reload();s.value=was;told(w,c,b)});
on("change",e=>{const i=e.target.closest("input");if(i&&i.closest("form.fill"))cell(i);if(e.target.closest("tr.tnew"));else if(e.target.closest("table.ttable,.tboard"))tcell(e.target);else if(e.target.matches("select")&&e.target.closest("form.iedit,form.pedit"))commit(e.target,1)});
on("keydown",e=>{const tr=e.target?.closest?.("tr.tnew");if(tr&&e.key==="Enter"&&!e.isComposing&&!e.target.matches("button")){e.preventDefault();tnew(tr)}});on("click",e=>{const b=e.target?.closest?.("button.tadd");if(b)tnew(b.closest("tr"))});tnewDone();
// 노트 본문에 끼운 틀 표의 머리 칸: 누르면 그 칸으로 줄을 다시 놓고, 다시 누르면 거꾸로다. 화면에서만이고 본문의 `정렬:` 줄은 고치지 않는다(다시 읽으면 본문대로). 차례는 서버(type_table.rs 의 order)와 같다: 빈 값은 늘 뒤, 숫자 칸만 숫자로
// 「줄:」 에 잘려 안 보이던 줄(tr[hidden])까지 같이 재고 위에서 그만큼만 보인다. 줄이 너무 많아 서버가 숨긴 줄을 안 보냈으면(「N개 가운데 M개」 만 있다) 그 칸으로 정렬한 표 전체로 간다
const tsort=th=>{const w=th.closest(".tview"),tb=q(w,"tbody"),n=th.cellIndex;if(!tb)return;const rows=[...tb.rows],show=rows.filter(r=>!r.hidden).length,i0=q(tb,`td:nth-child(${n+1}) [data-f]`),
more=w.nextElementSibling?.matches("p.m")&&q(w.nextElementSibling,"a");if(more&&show===rows.length){const u=new URL(more.href),k=n?i0?.dataset.n:".";if(k)u.searchParams.set("sort",k);u.searchParams.delete("desc");return location.assign(u)}
const num=i0?.dataset.f==="number",desc=th.getAttribute("aria-sort")==="ascending",val=r=>{const c=r.cells[n],i=q(c,"[data-f]");return(i?i.type==="checkbox"?i.checked?"예":"":i.value:c.textContent).trim()},
as=s=>num&&!isNaN(+s)?+s:null,cmp=(a,b)=>{if(!a||!b)return!a-!b;const x=as(a),y=as(b);a=a.toLowerCase();b=b.toLowerCase();const by=x!==null&&y!==null?x-y:x!==null?-1:y!==null?1:a<b?-1:a>b?1:0;return desc?-by:by};
tb.append(...rows.map(r=>[val(r),r]).sort((a,b)=>cmp(a[0],b[0])).map(([,r],i)=>(r.hidden=i>=show,r)));for(const t of th.parentNode.cells)t.removeAttribute("aria-sort");th.setAttribute("aria-sort",desc?"descending":"ascending")},
thOf=e=>{const th=e.target?.closest?.("th");return th?.closest(".bx-type")?th:null};
on("click",e=>{const th=thOf(e);if(th)tsort(th)});
// 머리 칸은 서버가 글자만 낸다. 탭이 닿기 직전에 탭 자리를 줘서 자판으로도 누른다(화면을 다시 읽어 새로 그려진 표도 같다)
on("keydown",e=>{if(e.key==="Tab")for(const b of document.querySelectorAll(".bx-type"))for(const t of b.querySelectorAll("th"))t.tabIndex=0;const th=thOf(e);if(th&&e.target===th&&(e.key==="Enter"||e.key===" ")){e.preventDefault();tsort(th)}});
on("focusout",e=>{const d=e.target.closest?.(".dayf"),x=d?q(d,"[name]"):e.target;if(!x?.matches?.("[name]")||!x.closest("form.iedit,form.pedit")||document.activeElement===x)return;if(d&&e.relatedTarget&&d.contains(e.relatedTarget))return;commit(x)});
on("pointerdown",e=>{if(e.target?.closest?.("button.clear,button[data-cell]"))e.preventDefault()});
let held=null;const orderSpot=t=>t?.closest?.("[data-order]")??(a=>a?.parentNode?.matches?.("nav")&&!a.matches(".brand")?a:null)(t?.closest?.("a"));
const band=x=>{while(x&&!x.matches(".h"))x=x.previousElementSibling;return x}; // 메뉴 묶음 이름 줄. 끌기는 같은 묶음 안에서만 된다
on("pointerdown",e=>{const c=e.target?.closest?.("[data-order]");if(c)c.draggable=!!e.target.closest("h2")});
on("dragstart",e=>{const x=orderSpot(e.target);if(!x||x.dataset.order&&!x.draggable)return;held=x;x.classList.add("dragging");e.dataTransfer.effectAllowed="move"});
on("dragover",e=>{const y=held&&orderSpot(e.target);if(!y||y.parentNode!==held.parentNode||band(y)!==band(held))return;e.preventDefault();if(y===held||Date.now()<(held.cool??0))return;
const r=y.getBoundingClientRect(),to=e.clientY<r.top+r.height/2?y:y.nextSibling;if(to===held||to===held.nextSibling)return;
held.cool=Date.now()+flip([...y.parentNode.children].filter(c=>c!==held&&orderSpot(c)===c),()=>y.parentNode.insertBefore(held,to))});
on("dragend",async()=>{if(!held)return;const x=held,keys=[...x.parentNode.children].filter(c=>orderSpot(c)===c).map(c=>c.dataset.order??c.getAttribute("href"));held=null;x.classList.remove("dragging");landed(x);
const[c]=await call("/edit",{op:"order",name:x.matches("a")?"nav":"day_cards",keys});if(c!==200)location.reload()});
// 보드 카드 끌기(2026-12-15): 마우스로만 끈다(폰은 고르기 그대로). 놓을 수 있는 곳은 같은 보드의 줄기다. 키보드는 카드 안에서 Alt+Shift+좌우(글 칸에서는 낱말 고르기라 뺀다)
let tcard=null;const tli=t=>{const li=t?.closest?.("li[data-id]");return li?.closest(".tboard")?li:null},tlane=t=>{const l=tcard&&t?.closest?.(".bx-lane"),b=l?.closest(".tboard");return b&&b===tcard.closest(".tboard")?l:null},
tover=l=>{for(const x of all(".bx-lane.over"))if(x!==l)x.classList.remove("over");l?.classList.add("over")};
on("pointerdown",e=>{const li=tli(e.target);if(!li)return;li.draggable=e.pointerType==="mouse"&&!e.target.closest("select,input");for(const a of li.querySelectorAll("a"))a.draggable=false});
on("dragstart",e=>{const li=tli(e.target);if(!li?.draggable)return;tcard=li;li.classList.add("dragging");e.dataTransfer.effectAllowed="move";e.dataTransfer.setData("text/plain",li.dataset.id)});
on("dragover",e=>{if(!tcard)return;const l=tlane(e.target);tover(l);if(l){e.preventDefault();e.dataTransfer.dropEffect="move"}});
on("drop",e=>{const l=tlane(e.target);if(!l)return;e.preventDefault();tmove(tcard,l)});
on("dragend",()=>{if(!tcard)return;tcard.classList.remove("dragging");tcard=null;tover()});
on("keydown",e=>{const li=e.altKey&&e.shiftKey&&!e.metaKey&&!e.ctrlKey&&/^Arrow(Left|Right)$/.test(e.key)&&!e.target?.matches?.("input")&&tli(e.target);if(!li)return;e.preventDefault();
const ls=[...li.closest(".tboard").querySelectorAll(".bx-lane")];tmove(li,ls[ls.indexOf(li.closest(".bx-lane"))+(e.key==="ArrowLeft"?-1:1)])});
try{const m=sessionStorage.getItem("tmove");if(m){sessionStorage.removeItem("tmove");q(document,`.tboard li[data-id="${+m}"] [data-f]`)?.focus()}}catch{}
addEventListener("beforeunload",e=>{if(all("[name]").some(x=>x.closest("form.iedit,form.pedit")&&!x.sending&&x.value!==dv(x)))e.preventDefault()});
if(q(document,"form.iedit,form.pedit,.workcards"))probe();
on("engram:reloaded",()=>{if(q(document,"form.evq"))probe()}); // 달력은 일정을 펼칠 때 고치는 칸이 생긴다
// 탭 바꾸기(/tabs): 고른 네 화면을 저장한다. 같은 화면을 두 번 고르면 저장하지 않고 알린다. 「기본값으로」는 빈 목록을 저장한다
const tabset=async(f,keys)=>{const m=q(f,".msg");if(new Set(keys).size<keys.length){m.textContent="같은 화면을 두 번 선택했어요.";return}
const[c]=await call("/edit",{op:"order",name:"tabs",keys});if(c===200)location.reload();else m.textContent="저장하지 못했어요. 잠시 뒤 다시 해 주세요."};
on("click",e=>{const f=e.target?.closest?.("button[data-reset]")?.closest("form.tabset");if(f)tabset(f,[])});
// AI 담당(/ai): 자리마다 한 줄(.aiseat). 담당을 바꾸면 모델 칸을 그 회사의 공식 목록(.sheet.ai 의 data-models)으로 다시 채우고, 모델을 바꾸면 그 모델이 받는 effort 만 남긴다.
// 저장 단추 하나가 바꾼 줄만 ai 동작으로 하나씩 보낸다. 칸을 비운 채 보내면 API 가 그 칸을 지우므로 이름표(data-labels)까지 함께 보낸다
const AIEF={low:"낮음",medium:"보통",high:"높음",max:"최대"},AINOTE={off:"",grok:"모델은 Grok 설정을 따라요.",claude:"",gemini:""},
AISAY={unknown_model:"목록에 없는 모델이에요. 새로고침해서 다시 선택해 주세요.",unknown_module:"꺼진 기능이에요. 새로고침해 주세요.",not_owner:"소유자만 바꿀 수 있어요.",invalid_change:"선택한 값이 맞지 않아요. API 키 실행을 켜면 한도도 넣어 주세요.",bad_request:"선택한 값이 맞지 않아요. 다시 확인해 주세요."},
aiEl=(r,n)=>r.querySelector(`[name=${n}]`),aiName=r=>q(r,".setname").textContent,
aiList=r=>{let d={};try{d=JSON.parse(r.closest(".sheet.ai")?.dataset.models||"{}")}catch{}return d[aiEl(r,"engine").value]||[]},
aiFill=(s,first,rows,keep)=>{s.replaceChildren(new Option(first,""),...rows.map(([v,t])=>new Option(t,v)));s.value=rows.some(r=>r[0]===keep)?keep:""},
aiEffort=r=>{const m=aiEl(r,"model"),ef=aiEl(r,"effort"),row=aiList(r).find(x=>x[0]===m.value);aiFill(ef,"기본 추론 강도",(row?.[2]||[]).map(k=>[k,`추론 강도 ${AIEF[k]||k}`]),ef.value);ef.disabled=!m.value},
aiEngine=r=>{const en=aiEl(r,"engine").value;q(r,"fieldset.aim").disabled=!/^(claude|gemini)$/.test(en);
 aiFill(aiEl(r,"model"),"기본 모델",aiList(r).map(([v,t])=>[v,t||v]),aiEl(r,"model").value);aiEffort(r);q(r,".aino").textContent=AINOTE[en]??""},
aiBody=r=>{const b={op:"ai",module:r.dataset.module,engine:aiEl(r,"engine").value};try{b.labels=JSON.parse(r.dataset.labels||"[]")}catch{b.labels=[]}
 if(q(r,"fieldset.aim").disabled)return b;const md=aiEl(r,"model").value,ef=aiEl(r,"effort").value,cap=aiEl(r,"month_cap_usd"),c=cap.value.trim();
 if(md)b.model=md;if(md&&ef)b.effort=ef;b.fallback=aiEl(r,"fallback").checked;
 if(c!==""){const n=Number(c);if(!Number.isInteger(n)||n<0||n>1000){q(r,"details.aiapi").open=true;cap.focus();return"한도는 0~1000 사이 정수(달러)로 넣어 주세요."}b.month_cap_usd=n}
 if(b.fallback&&!("month_cap_usd"in b)){q(r,"details.aiapi").open=true;cap.focus();return"API 키로 실행하려면 이달 한도를 넣어 주세요."}return b},
aiSave=async f=>{const m=q(f,".msg");if(f.busy)return;m.classList.remove("note");m.textContent="";
 const rows=[...f.querySelectorAll(".aiseat[data-dirty]")];if(!rows.length){calm(m,"바뀐 것이 없어요.");return}
 const bodies=[];for(const r of rows){const b=aiBody(r);if(typeof b==="string"){m.textContent=`${aiName(r)}: ${b}`;return}bodies.push([r,b])}
 hold(f,1);const bad=[];for(const[r,b]of bodies){const[c,x]=await call("/edit",b);if(c===200)delete r.dataset.dirty;else bad.push(`${aiName(r)}: ${AISAY[x.error]??(c===504?SAY.api_timeout:Object.hasOwn(SAY,x.error)?SAY[x.error]:SAY[""])}`)}
 hold(f,0);if(bad.length)m.textContent=bad.join(" ");else calm(m,"저장했어요.")};
on("change",e=>{const t=e.target,r=t?.closest?.(".aiseat");if(!r)return;r.dataset.dirty="";q(r.closest("form"),".msg").textContent="";
 if(t.name==="engine")aiEngine(r);else if(t.name==="model")aiEffort(r);else if(t.name==="fallback"){aiEl(r,"month_cap_usd").required=t.checked;q(r,".aist").textContent=t.checked?"켜짐":"꺼짐"}});
on("input",e=>{const r=e.target?.closest?.(".aiseat");if(r)r.dataset.dirty=""});
on("submit",e=>{const f=e.target;if(f.matches?.("form.aiset")){e.preventDefault();aiSave(f)}});
on("submit",e=>{const f=e.target;if(f.matches("form.tabset")){e.preventDefault();return tabset(f,[...f.querySelectorAll("select")].map(x=>x.value))}if(f.matches("form.fill,form.iedit,form.pedit"))return e.preventDefault();
const go=f.matches("form.editor")?x=>act(x,"set"):f.matches("form.add")?add:f.matches("form.routine")?save:f.matches("form.log")?log:f.matches("form.note")?note:f.matches("form.evadd")?addEv:f.matches("form.evmemo")?memo:f.matches("form.evtask")?evTask:f.matches("form.pnew")?pnew:null;if(go){e.preventDefault();if(f.matches("form.editor")||!stay())go(f)}});
on("input",e=>grow(e.target));on("focusin",e=>{const v=e.target?.closest?.("form.evadd,form.note.quick");if(v)whoLoad(v)});addEventListener("resize",()=>grow(q(document,DOCT)));
on("engram:commit",e=>{const x=e.target;if(x?.matches?.("[name]")&&x.closest("form.iedit,form.pedit"))commit(x,1)}); // compose.js 가 글을 바꾼 뒤 저장을 맡긴다
on("click",e=>{const k=e.target.closest("button.unlock");if(k)return unlock(k);const sw=e.target.closest("button.sw[data-door]");if(sw)return door(sw);const sr=e.target.closest("button[data-set]");if(sr)return setrv(sr);const rr=e.target.closest("button.rread");if(rr)return rread(rr);const oc=e.target.closest("button[data-occ]");if(oc)return occ(oc);const f=e.target.closest("form.editor");if(e.target.closest(f?"a":"a,button,li[data-id]")&&stay())return e.preventDefault();
const fd=e.target.closest("summary")?.parentNode;if(fd?.matches("details.find")&&!fd.open){e.preventDefault();fd.open=true;return q(fd,"input").focus()}
const un=e.target.closest("button.undo");if(un)return unwind(un);const dr=e.target.closest("button[data-draft]");if(dr)return dtake(dr);
const od=e.target.closest("button.odrop");if(od){const k=okey(od.closest("form"));for(const d of oall())if(d.k===k&&!d.bad)ddrop(OK+d.b.request_id);return oshow()}const ar=e.target.closest("button.area");if(ar)return area(ar);const hn=e.target.closest("button.sug");if(hn){const hf=hn.closest("form.add,form.evadd");return hn.dataset.new?newWho(hf,hn):fit(hf,hn.dataset.name,hn.dataset.kind)}
if(e.target.closest("h1.ttl"))return openTitle();const va=e.target.closest(".val");if(va&&!e.target.closest("a,summary,.tview,.emb")){if(!va.hidden&&!(va.matches(".md")&&String(getSelection())!==""))liveOpen(va,e);return}
const ce=e.target.closest("button[data-cell]");if(ce){const x=ce.closest("form").stuck;return ce.dataset.cell==="again"?commit(x,1):cancelCell(x)}
const cl=e.target.closest("button.clear");if(cl){const i=cl.parentNode.querySelector("input");if(i){i.value="";commit(i,1)}return}const cd=e.target.closest("button.cand");if(cd)return add(cd.closest("form.add"),cd.dataset.name);
const rv=e.target.closest("button[data-rv]");if(rv)return review(rv);
const tg=e.target.closest("button[data-tag-go]");if(tg)return tagGo(tg);const tu=e.target.closest("button[data-tag-undo]");if(tu)return tagUndo(tu);const wi=e.target.closest("button[data-wipe]");if(wi)return wipe(wi);const io=e.target.closest("button[data-iop]");if(io)return iop(io);
const ni=e.target.closest("button.nimp");if(ni)return q(ni.closest("form"),"input.nimp")?.click();const pr=e.target.closest("button.print");if(pr){pr.closest("details").open=false;return window.print()}
// 「편집기」: 한 줄 입력에 쓰던 글을 편집기의 기기 보관 자리에 옮겨 두고(이미 쓰던 글이 있으면 그 뒤에 잇는다) 고른 태그와 함께 /notes/new 로 간다
const nf=e.target.closest("a.nfull");if(nf){const f=nf.closest("form"),t=q(f,"textarea"),v=t.value.trim(),k=DK+"note:/notes/new",tags=[...f.querySelectorAll("button.nt")].filter(x=>x.getAttribute("aria-pressed")==="true").map(x=>x.dataset.tag);
if(v&&store()){const old=dget(k)?.v.trim();dput(k,{v:old?old+"\n\n"+v:v,base:"",at:Date.now()});t.value="";ddrop(dkey(t))}
e.preventDefault();return void(location.href="/notes/new"+(tags.length?"?"+tags.map(x=>"tag="+encodeURIComponent(x)).join("&"):""))}
const na=e.target.closest("button.napp");if(na){na.closest("details").open=false;const p=q(document,".panel.napp"),i=q(p,"input"),s=q(p,".said");clearTimeout(i.tm);i.value=q(p,".nappl").textContent=s.textContent="";s.classList.remove("note");p.hidden=false;unfold(p);return i.focus()}
const np=e.target.closest("button.nappgo");if(np)return napp(np);
// 「웹에서 담기」 는 북마크 막대로 옮겨 다른 사이트에서 누르는 링크다. 여기서 누르면 쓰는 법만 알린다(이 화면은 끼워 넣은 스크립트를 막는다)
const nc=e.target.closest("a.nclip");if(nc){e.preventDefault();return void calm(q(nc.closest("form"),".said"),"북마크 막대로 끌어다 놓고, 담을 웹 페이지에서 눌러 주세요")}
const nt=e.target.closest("button.nt");if(nt)return nt.setAttribute("aria-pressed",String(nt.getAttribute("aria-pressed")!=="true"));
const o=e.target.closest("button[data-op]")?.dataset.op;
if(f)return o==="undate"?q(f,"[name=day]").value="":o==="cancel"?close(f,1):o&&act(f,o);
const r=e.target.closest("form.routine");if(r)return tap(r,e.target.closest("button"));
const b=e.target.closest("button.chk");if(b)return b.disabled||chk(b);
const bk=e.target.closest("button.pick,button[data-to]");if(bk)return bulk(bk);
const sl=e.target.closest("li.carried");if(sl&&sl.closest(".card.picking"))return pick(sl);if(e.target.closest(".card.picking"))return;
const tick=e.target.closest("button.tick");if(tick)return tick.disabled||finish(tick);
// 할 일 줄(tabindex 가 있는 줄, pages/mod.rs)만 그 자리에서 고치는 칸을 편다. 기억이나 양식 보드의 줄도 data-id 가 있지만 할 일이 아니고, 줄 안의 단추와 링크는 제 일만 한다
const li=e.target.closest("li[data-id][tabindex]");if(li&&!e.target.closest("a,button,input,select,textarea,label,summary"))toggle(li)});
on("keydown",e=>{if(e.target?.matches?.(".nappq")&&!e.isComposing){const p=e.target.closest(".napp");if(e.key==="Escape"){e.preventDefault();return void fold(p,()=>{p.hidden=true})}if(e.key==="Enter"){e.preventDefault();return q(p,"button.nappgo")?.click()}}
const lx=e.target?.matches?.("[name]")&&e.target.closest("form.iedit,form.pedit")?e.target:null;
if(lx&&e.key==="Escape"){e.preventDefault();return cancelCell(lx)}if(lx&&e.key==="Enter"&&!e.isComposing&&(!lx.matches("textarea")||e.metaKey||e.ctrlKey)){e.preventDefault();return commit(lx,1)}
if(e.target?.matches?.(".val.md")&&(e.key==="Enter"||e.key===" ")){e.preventDefault();return liveOpen(e.target)}if(e.target?.matches?.("h1.ttl")&&(e.key==="Enter"||e.key===" ")){e.preventDefault();return openTitle()}
const af=e.target?.closest?.("form.add,form.evadd"),hn=af&&e.key==="Tab"&&!e.shiftKey&&Array.from(af.querySelectorAll("button.sug")).find(b=>!b.dataset.new);if(hn){e.preventDefault();if(e.isComposing)return af.addEventListener("compositionend",()=>fit(af,hn.dataset.name,hn.dataset.kind),{once:true});return fit(af,hn.dataset.name,hn.dataset.kind)}
const lf=e.target?.closest?.("form.log,form.note");
// 노트 목록의 한 줄 입력(form.note[data-line]): Enter 로 바로 남긴다. Shift+Enter 는 줄바꿈, 한글 조합 중과 명령 창이 열린 동안은 그대로 둔다
if(lf?.matches("form.note[data-line]")&&e.target.matches("textarea")&&e.key==="Enter"&&!e.shiftKey&&!e.altKey&&!e.isComposing&&e.keyCode!==229&&e.target.getAttribute("aria-expanded")!=="true"){e.preventDefault();return stay()||note(lf)}
if(lf&&(e.metaKey||e.ctrlKey)&&e.key==="Enter"){e.preventDefault();return stay()||(lf.matches("form.log")?log(lf):note(lf))}
const ut=q(document,"#undo");if((e.metaKey||e.ctrlKey)&&e.key==="z"&&ut&&!ut.hidden&&!e.target?.closest?.("input,textarea,select")){
const ub=q(ut,"button.undo");if(ub){e.preventDefault();return stay()||unwind(ub)}}
if(e.key==="Escape"){if(stay())return;close(ed,1);if(q(document,".card.picking"))reload()}
else if(e.key==="Enter"&&e.target.matches("input")&&e.target.closest("form.fill")){e.preventDefault();cell(e.target)}
else if(e.key==="Enter"&&e.target.matches("li[data-id]"))e.target.closest(".card.picking")?e.target.matches(".carried")&&pick(e.target):stay()||toggle(e.target)})})();// 날짜 달력(2026-11-22). 아이패드 웹 앱(크롬·Safari 의 홈 화면 웹 앱)에서는 기본 날짜 달력이 날짜를 눌러도 고르지 못했다(일반 탭에서는 됨, 원인은 브라우저 쪽으로 추정).
// 웹 앱으로 열었을 때만 기본 달력 대신 이 달력을 날짜 칸 아래에 띄운다. 고른 값은 원래 칸에 넣고 input·change 를 보내 저장 흐름은 그대로 둔다.
// 맨 위에서는 듣기만 한다(가짜 DOM 시험에서도 이 파일이 돈다)
(()=>{const app=()=>typeof navigator==="object"&&navigator.standalone===true||typeof matchMedia==="function"&&!!matchMedia("(display-mode: standalone)")?.matches,
date=t=>!!t?.matches?.("main input[type=date]:not(:disabled)"),pad=n=>String(n).padStart(2,"0"),
iso=d=>d.getFullYear()+"-"+pad(d.getMonth()+1)+"-"+pad(d.getDate()),
parse=v=>{const m=/^(\d{4})-(\d{2})-(\d{2})$/.exec(v||"");return m?new Date(+m[1],m[2]-1,+m[3]):null};
let box=null,cur=null,view=null,out=null;
// 닫을 때 날짜 칸에 커서를 돌려 두지 않는다. 아이패드는 날짜 칸에 커서가 가면 기본 달력을 또 띄운다(2026-11-22 배포 뒤 확인)
// 닫을 때는 뚝 사라지지 않고 위로 살짝 올라가며 옅어지고, 차지하던 높이도 함께 줄어든다(2026-11-23). 사라지는 동안은 .out 이라 눌리지 않고 열린 달력으로 치지 않는다.
// 움직임 줄이기면 전환 시간이 0 이라 바로 뺀다
const shut=()=>{if(!box)return;const a=document.activeElement;if(a&&(box.contains(a)||a===cur))a.blur();const b=box;box=null;cur=null;
 b.removeAttribute("role");b.setAttribute("aria-hidden","true");b.style.height=b.offsetHeight+"px";void b.offsetHeight;b.classList.add("out");b.style.height="0px";
 const ms=typeof getComputedStyle==="function"?parseFloat(getComputedStyle(b).transitionDuration)*1000||0:0;ms?setTimeout(()=>b.remove(),ms+60):b.remove()},
pick=v=>{const i=cur;if(!i)return;i.value=v;for(const t of["input","change"])i.dispatchEvent(new Event(t,{bubbles:true}));
 if(i.closest("form.iedit,form.pedit"))i.dispatchEvent(new Event("engram:commit",{bubbles:true}));shut()},
el=(tag,cls,txt,at={})=>{const e=document.createElement(tag);if(cls)e.className=cls;if(txt!=null)e.textContent=txt;for(const k in at)e.setAttribute(k,at[k]);return e},
bt=(txt,at,cls)=>el("button",cls,txt,{type:"button",...at}),
draw=()=>{const y=view.getFullYear(),m=view.getMonth(),lead=new Date(y,m,1).getDay(),n=new Date(y,m+1,0).getDate(),now=iso(new Date()),on=cur.value,
 inn=el("div","dpkin"),hd=el("div","dpkh"),g=el("div","dpkg"),ft=el("div","dpkf");
 hd.append(bt("<",{"data-cal":"-1","aria-label":"이전 달"}),el("b",null,`${y}년 ${m+1}월`),bt(">",{"data-cal":"1","aria-label":"다음 달"}));
 for(const w of"일월화수목금토")g.append(el("span","dpkw",w));for(let k=0;k<lead;k++)g.append(el("span"));
 for(let d=1;d<=n;d++){const v=`${y}-${pad(m+1)}-${pad(d)}`;g.append(bt(String(d),{"data-day":v,"aria-pressed":String(v===on)},v===now?"today":null))}
 ft.append(bt("오늘",{"data-day":now}),bt("닫기",{"data-cal":"x"}));inn.append(hd,g,ft);box.replaceChildren(inn)},
open=i=>{if(cur===i&&box)return;shut();cur=i;i.readOnly=true;view=parse(i.value)??new Date();view.setDate(1);
 box=document.createElement("div");box.className="dpk";box.setAttribute("role","dialog");box.setAttribute("aria-label","날짜 선택");draw();i.parentNode.append(box);
 box.querySelector("[aria-pressed=true]")?.focus({preventScroll:true})};
// 달력 바깥을 누르면 누름이 끝날 때(pointerup) 닫는다(2026-11-25). 누르는 순간 닫으면 달력 높이만큼 화면이 밀려, 뗄 때 그 단추가 손가락 밑에 없어
// click 이 가지 않았다(「날짜 없음」 과 달력 아래 단추의 첫 누름이 먹히지 않음). out 은 누를 때 떠 있던 달력이고, 그 누름이 다른 달력을 열었으면 닫지 않는다
document.addEventListener("pointerdown",e=>{out=box&&!box.contains(e.target)&&e.target!==cur?box:null;if(!date(e.target)||!app())return;
 e.preventDefault();e.target.readOnly=true;open(e.target)},true);
for(const t of["pointerup","pointercancel"])document.addEventListener(t,()=>{if(out&&out===box)shut();out=null},true);
document.addEventListener("click",e=>{if(date(e.target)&&app()){e.preventDefault();return open(e.target)}
 const b=box&&e.target.closest?.(".dpk button");if(!b||!box.contains(b))return;e.preventDefault();e.stopPropagation();
 if(b.dataset.day)return pick(b.dataset.day);if(b.dataset.cal==="x")return shut();view.setMonth(view.getMonth()+ +b.dataset.cal);draw()},true);
document.addEventListener("keydown",e=>{if(box&&e.key==="Escape"&&(box.contains(e.target)||e.target===cur)){e.preventDefault();e.stopPropagation();return shut()}
 if(date(e.target)&&app()&&[" ","Enter","ArrowDown"].includes(e.key)){e.preventDefault();e.stopPropagation();open(e.target)}},true)})();
// 일정 달력 손가락 조작(2026-11-22). 폰·아이패드에서 날짜 칸을 누르면 화면 위에 그날 일정 더하기 칸이 뜨고 바로 쓸 수 있다.
// 달력을 옆으로 밀면 이전·다음 달로 넘긴다(세로 스크롤은 브라우저가 그대로 한다, .cal 의 touch-action:pan-y). 마우스로 누르면 예전처럼 날짜 칸이 링크다.
// 이전·다음 달 화면은 끌기 전에 미리 읽어 그 달력(.calghost)을 양옆에 숨겨 붙여 둔다(2026-11-23, 끌기 시작한 뒤 읽으면 늦게 붙어 끊겼다).
// 밀면 두 달이 손가락을 따라 함께 밀리고(transform 만), 놓으면 끝까지 미끄러진 뒤 읽어 둔 화면으로 main 을 바꾼다(다시 읽거나 화면 전환을 겹치지 않는다).
// clip-path 로 달력 칸 밖(넓은 화면의 옆 목록)은 가린다. 칸 높이는 일정 수와 상관없이 같다(calendar.rs 의 CAL_CHIPS).
// 더하기 칸은 main 밖(body 끝)에 둔다. 목록을 새로 읽어 main 을 바꿔도 칸과 커서가 남는다. 맨 위에서는 듣기만 한다(가짜 DOM 시험에서도 이 파일이 돈다).
// 누름마다 도는 closest 는 가짜 DOM 이 아는 한 단계 선택자만 쓴다(.dn, .cal, .evx)
(()=>{let kind="",sheet=null,drag=null,swiped=0,turning=false;const docs=new Map;
// 주간 보기 시간축(2026-11-24). 서버가 적어 둔 분(data-s·e)과 나란히 놓을 줄(data-c 째/data-n 줄)대로 그날 칸 안에 일정을 놓는다.
// CSP 가 style 속성을 막아 자리는 여기서 준다. 놓기 전(.laid 없음)과 스크립트가 없을 때는 그날 칸에 위에서부터 쌓여 있다
const layCal=g=>{const lo=+g.dataset.lo*60,all=+g.dataset.hi*60-lo;if(!(all>0))return;
 for(const a of g.querySelectorAll(".tv")){const s=+a.dataset.s,e=+a.dataset.e,n=+a.dataset.n||1;
  a.style.top=(s-lo)/all*100+"%";a.style.height=(e-s)/all*100+"%";a.style.left=+a.dataset.c/n*100+"%";a.style.width=100/n+"%"}
 g.classList.add("laid");for(const x of g.querySelectorAll(".nowl"))x.remove();
 // 오늘 칸에 지금 시각 선. 보이는 시간 밖이면 긋지 않는다
 const t=g.querySelector(".wkc.today"),d=new Date,m=d.getHours()*60+d.getMinutes()-lo;
 if(t&&m>=0&&m<=all){const i=document.createElement("i");i.className="nowl";i.setAttribute("aria-hidden","true");i.style.top=m/all*100+"%";t.append(i)}},
lay=()=>{try{for(const g of document.querySelectorAll(".wk"))if(g.dataset?.hi)layCal(g)}catch{}},
touchy=()=>kind==="touch"||kind==="pen",
el=(tag,cls,txt,at={})=>{const e=document.createElement(tag);if(cls)e.className=cls;if(txt!=null)e.textContent=txt;for(const k in at)e.setAttribute(k,at[k]);return e},
fit=()=>{const v=typeof visualViewport==="object"?visualViewport:null;if(sheet&&v)sheet.style.transform=`translateY(${Math.max(0,v.offsetTop)}px)`},
// 닫을 때는 위로 살짝 올라가며 옅어진 뒤 빠진다(2026-11-23). 사라지는 동안은 .out 이라 눌리지 않고, 바로 다시 날짜를 누르면 새 칸이 뜬다
shut=()=>{if(!sheet)return;const s=sheet,a=document.activeElement;sheet=null;if(a&&s.contains(a))a.blur();
 if(typeof Element!=="function"||!(s instanceof Element))return s.remove();
 s.inert=true;s.setAttribute("aria-hidden","true");s.classList.add("out");
 const ms=parseFloat(getComputedStyle(s).animationDuration)*1000||0;ms?setTimeout(()=>s.remove(),ms+60):s.remove()},
// 새로 읽기(refresh.js 의 reload)가 없거나 실패하면 그 주소로 간다
go=async href=>{history.replaceState(history.state,"",href);if(typeof reload==="function")await reload()},
open=a=>{const c=a.closest(".cell"),g=c?.closest(".cal"),day=c?.dataset.day;if(!day)return;
 document.querySelectorAll("main .cal .cell.sel").forEach(x=>x.classList.remove("sel"));c.classList.add("sel");
 if(!sheet){sheet=el("form","evadd evsheet",null,{"aria-label":"일정 추가"});const hd=el("div","evsh");
  const x=el("button","evx",null,{type:"button","aria-label":"닫기"});x.innerHTML='<svg class="i" aria-hidden="true"><use href="#i-x"/></svg>';hd.append(el("b"),x);
  sheet.append(hd,el("input",null,null,{type:"text",name:"title",maxlength:"200",placeholder:"일정 추가 | 15:00 미팅","aria-label":"일정 추가",autocomplete:"off",enterkeyhint:"done"}),
   el("p","hints"),el("p","parse",null,{role:"status"}),el("p","said",null,{role:"status"}));document.body.append(sheet)}
 else if(sheet.dataset.day!==day)for(const p of sheet.querySelectorAll(".parse,.said"))p.textContent="";
 sheet.dataset.day=day;sheet.dataset.today=g.dataset.today||day;if(g.dataset.tz){sheet.dataset.tz=g.dataset.tz;sheet.dataset.tzn=g.dataset.tzn}
 sheet.querySelector(".evsh b").textContent=(a.getAttribute("aria-label")||day).split(",")[0];
 // 누름 안에서 커서를 둬야 폰이 자판을 띄운다
 const i=sheet.querySelector("input");i.focus({preventScroll:true});fit();
 if(i.value.trim())i.dispatchEvent(new Event("input",{bubbles:true}));
 go(a.href)},
// 이웃 달 화면은 끌기 전에 미리 읽어 둔다(폰·아이패드로 열 때, 손가락이 닿을 때, 달을 넘긴 뒤). 끌기 시작한 뒤에 읽으면 손가락이 움직이는 동안
// 옆이 비어 있다가 늦게 붙어 끊겨 보인다. 주소마다 한 번 읽고 10초 넘게 지난 것은 다시 읽되, 새 것이 올 때까지 옛 것을 쓴다. 못 읽은 것은 남기지 않는다
fetchDoc=href=>{const x=docs.get(href);if(x&&(x.busy||Date.now()-x.at<10000))return x.p;
 const y={at:Date.now(),doc:x?.doc||null,busy:true};docs.set(href,y);
 y.p=fetch(href,{cache:"no-store"}).then(async r=>r.ok?new DOMParser().parseFromString(await r.text(),"text/html"):null).catch(()=>null)
  .then(doc=>{y.busy=false;if(doc?.querySelector("main .cal")){y.doc=doc;attach()}else if(!y.doc)docs.delete(href);return y.doc});
 return y.p},
// 지금 달력과 [쪽, 주소](-1 이전 달, 1 다음 달)
near=()=>{const c=document.querySelector("main .cal"),[prev,next]=document.querySelectorAll("main .calbar a.cb:not(.now)");
 return c&&prev&&next?{c,to:[[-1,prev.href],[1,next.href]]}:null},
ghostOf=(c,s)=>[...c.children].find(x=>x.classList.contains("calghost")&&+x.dataset.s===s),
// 읽어 둔 이웃 달력(.calghost)을 양옆에 미리 붙여 둔다. 밀 때만 보인다(.moving). 미는 동안에는 붙은 것을 바꾸지 않는다
attach=()=>{const n=near();if(!n)return;const moving=n.c.classList.contains("moving");
 for(const [s,to] of n.to){const src=docs.get(to)?.doc?.querySelector("main .cal"),old=ghostOf(n.c,s);
  if(!src||old&&(moving||old.dataset.to===to&&old.src===src))continue;
  const g=document.importNode(src,true);g.classList.add("calghost");if(s<0)g.classList.add("prev");g.dataset.s=s;g.dataset.to=to;g.src=src;
  g.setAttribute("aria-hidden","true");g.inert=true;g.querySelectorAll(".sel").forEach(x=>x.classList.remove("sel"));if(g.dataset.hi)layCal(g);old?old.replaceWith(g):n.c.append(g)}},
prime=()=>{const n=near();if(!n)return;attach();for(const [,to] of n.to)fetchDoc(to)},
coarse=()=>typeof matchMedia==="function"&&matchMedia("(any-pointer:coarse)").matches,
// 달력을 dx 만큼 옮기고, 원래 자리 밖은 가린다
put=(d,dx)=>{d.g.style.transform=`translateX(${dx}px)`;d.g.style.clipPath=`inset(-2px ${dx}px -2px ${-dx}px)`},
// 전환이 끝나기를 기다린다(움직임 줄이기면 바로)
settle=el=>new Promise(ok=>{const ms=parseFloat(getComputedStyle(el).transitionDuration)*1000||0;if(!ms)return ok();let t=0;
 const f=e=>{if(e&&e.target!==el)return;clearTimeout(t);el.removeEventListener("transitionend",f);ok()};el.addEventListener("transitionend",f);t=setTimeout(f,ms+100)}),
end=async e=>{const d=drag;if(!d||e.pointerId!==d.id)return;drag=null;if(!d.on)return;swiped=Date.now();
 const w=d.g.getBoundingClientRect().width||1,fast=Math.abs(d.dx)>30&&Math.abs(d.dx)/Math.max(1,Date.now()-d.t)>0.5,
  s=d.dx<0?1:-1,to=(near()?.to.find(x=>x[0]===s)||[])[1]||"";
 if(e.type==="pointercancel"||!to||!(Math.abs(d.dx)>w*0.2||fast)){d.g.classList.remove("swiping");put(d,0);
  await settle(d.g);if(drag)return;d.g.classList.remove("moving");d.g.style.transform="";d.g.style.clipPath="";return}
 shut();turning=true;
 try{const y=docs.get(to)||{p:fetchDoc(to)},doc=y.doc||await y.p;attach();
  // 읽지 못했으면 예전처럼 그 주소로 간다
  if(!doc?.querySelector("main .cal")||!ghostOf(d.g,s)){location.assign(to);return}
  d.g.classList.remove("swiping");put(d,-s*w);await settle(d.g);
  // 떠나는 달은 버리지 않고 돌아올 때의 옆 달로 쓴다(곧 새로 읽는다)
  const m=document.querySelector("main").cloneNode(true),back=document.implementation.createHTMLDocument("");
  m.querySelectorAll(".calghost").forEach(x=>x.remove());back.body.append(back.importNode(m,true));
  history.replaceState(history.state,"",to);if(typeof reload==="function")await reload(false,null,doc);
  if(d.g.isConnected){location.assign(to);return}
  const b=(near()?.to.find(x=>x[0]===-s)||[])[1];if(b&&!docs.get(b)?.doc)docs.set(b,{at:0,doc:back,busy:false,p:Promise.resolve(back)});
  prime();
  // 오래전에 읽어 둔 화면이었으면 지금 것을 다시 읽어, 그사이 바뀐 일정이 있으면 바꿔 놓는다(밀거나 쓰는 중이 아닐 때)
  if(Date.now()-(y.at||0)>=10000)fetchDoc(to).then(n=>{const a=n?.querySelector("main"),now=document.querySelector("main");
   if(a&&now&&!drag&&!turning&&!sheet&&location.href===to&&a.innerHTML!==doc.querySelector("main")?.innerHTML&&typeof reload==="function")reload(false,null,n)})}
 finally{turning=false}};
lay();document.addEventListener("engram:reloaded",lay);
addEventListener("pageshow",()=>{if(coarse())prime()});
document.addEventListener("visibilitychange",()=>{if(!document.hidden){lay();if(coarse())prime()}});
document.addEventListener("pointerdown",e=>{kind=e.pointerType||"";const t=e.target;
 if(sheet&&!sheet.contains(t)&&!t?.closest?.(".dn")?.closest(".cal")&&!sheet.querySelector("input").value.trim())shut();
 if(touchy()&&!turning)prime();
 const g=touchy()&&e.isPrimary!==false&&!turning?t?.closest?.(".cal"):null;
 drag=g?{g,id:e.pointerId,x:e.clientX,y:e.clientY,t:Date.now(),dx:0,on:false}:null},true);
document.addEventListener("pointermove",e=>{const d=drag;if(!d||e.pointerId!==d.id)return;const dx=e.clientX-d.x,dy=e.clientY-d.y;
 if(!d.on){if(Math.abs(dy)>10&&Math.abs(dy)>=Math.abs(dx)){drag=null;return}if(Math.abs(dx)<10)return;d.on=true;d.g.classList.add("swiping","moving")}
 d.dx=dx;put(d,dx)},{passive:true});
document.addEventListener("pointerup",end,true);document.addEventListener("pointercancel",end,true);
document.addEventListener("click",e=>{const t=e.target;
 if(Date.now()-swiped<500&&t?.closest?.(".cal")){e.preventDefault();e.stopPropagation();return}
 if(sheet&&t?.closest?.(".evx")){e.preventDefault();e.stopPropagation();return shut()}
 const a=t?.closest?.(".dn");if(!a?.closest(".cal")||!touchy())return;e.preventDefault();e.stopPropagation();open(a)},true);
document.addEventListener("keydown",e=>{if(sheet&&e.key==="Escape"&&sheet.contains(e.target)){e.preventDefault();e.stopPropagation();shut()}},true);
if(typeof visualViewport==="object"&&visualViewport){visualViewport.addEventListener("resize",fit);visualViewport.addEventListener("scroll",fit)}})();
// 노트 한 건 화면의 왼쪽 틀(2026-12-20, 노트 1-3): /notes 와 같은 나무와 그 옆의 목록(aside.nlist)은 서버가 같이 그린다. 넓은 화면(1200px~)에서만 보인다(page.css).
// 어느 목록인지는 주소에만 있다(노트 1-2): 목록에서 연 노트의 주소에는 그 목록의 조건이 값마다 in=이름:값 으로 실려 온다(기본 목록은 in=all). ?in= 이 없으면(찾기·본문 링크로 연 노트) 그 노트가 사는 곳의 목록이다(노트 1-4).
// 여기서는 「목록」 단추로 목록 칸을 접고(접은 것은 기기에 남는다, nlist) 지금 노트의 줄이 칸 안에 보이게 한다. 스크립트가 없으면 접지 못할 뿐이다.
// 제목 옆 「편집기」 링크에는 이 화면의 in= 을 실어, 편집기(노트 4-1: 같은 틀의 가운데 칸)에서도 같은 목록이 선다.
(()=>{try{if(!document.querySelector?.("main>aside.nlist"))return;
const shut=()=>{try{return localStorage.getItem("nlist")==="0"}catch{return false}},
paint=()=>{document.body.classList.toggle("lshut",shut());const h=document.querySelector(".dochead");let b=document.querySelector(".nlt");
 if(h&&!b){b=document.createElement("button");b.setAttribute("type","button");b.className="nlt";b.textContent="목록";h.prepend(b)}
 if(b)b.setAttribute("aria-pressed",String(!shut()));
 const ed=h?.querySelector(":scope>a.nedit"),ins=new URLSearchParams(location.search).getAll("in");if(ed&&ins.length)ed.setAttribute("href",ed.getAttribute("href").split("?")[0]+"?"+new URLSearchParams(ins.map(v=>["in",v])));
 const s=document.querySelector("main>aside.nlist"),c=s?.querySelector("a[aria-current]");if(c){const r=c.getBoundingClientRect(),v=s.getBoundingClientRect();if(r.top<v.top||r.bottom>v.bottom)s.scrollTop+=r.top-v.top-v.height/2}};
document.addEventListener("click",e=>{if(!e.target?.closest?.(".nlt"))return;try{localStorage.setItem("nlist",shut()?"1":"0")}catch{}paint()});
document.addEventListener("engram:reloaded",paint);paint()}catch{}})();
// 본문만 바꿔 끼우기(2026-12-20, 노트 1-5): 넓은 화면(1200px~, 목록 칸이 보이는 폭)의 노트 한 건 화면에서 목록 칸의 노트를 누르면 쪽을 옮기지 않는다.
// 그 주소의 화면을 받아 나무와 목록 칸을 뺀 나머지(사는 곳, 제목 줄, 본문, 정보 칸)만 바꿔 끼우고 주소를 바꾼다(pushState). 나무의 펼침과 두 칸의 스크롤, 「더보기」 로 받은 줄은 그대로다.
// 목록 칸은 지금 줄 표시와 이 노트 번호가 든 링크(정렬·쓴 사람, 더보기)만, 나무는 표시(목록의 가지, 노트가 사는 가지)만 받은 화면대로 옮긴다. 뒤로·앞으로는 그 주소를 다시 받아 같은 방법으로 바꾼다.
// 받지 못했거나 받은 화면이 같은 목록의 노트 화면이 아니면 보통 링크처럼 간다. 쓰던 글이 있으면(dirty) 끼어들지 않는다. 버전 관리 화면에서는 하지 않는다.
// 바꾼 뒤 engram:reloaded 를 알려 「목록」·「정보」 단추, 쓰던 글 되살리기, 받은 줄 함이 새 본문에 다시 걸리고, engram:opened 로 연 기록(최근)을 남긴다. 그 밖의 스크립트는 document 에서 듣는다.
// 편집기도 같은 방법으로 열고 닫는다(2026-12-21, 노트 4-2): 제목 옆 「편집기」 를 누르면 가운데 칸만 편집기(form.ned)로 바꿔 끼우고, 편집기의 「노트」·Esc·목록의 다른 노트는 가운데 칸만 그 노트 화면으로 되돌린다.
// 떠나기 전에 편집기의 쓰던 글을 저장하게 한다(f.leave, 위 nsave). 노트 화면으로 연 쪽에서만 한다: 편집기 주소로 바로 연 쪽은 노트 화면의 스크립트들이 서 있지 않아 예전처럼 쪽을 옮긴다.
(()=>{try{const SIDE="details.ntree,aside.nlist",DOC="main>.sheet.doc:not(.olds)",q1=(r,s)=>r?.querySelector(s);
if(typeof DOMParser!=="function"||typeof matchMedia!=="function"||typeof history?.pushState!=="function"||!q1(document,"main>aside.nlist")||!q1(document,DOC))return;
const W=matchMedia("(min-width:1200px)"),idOf=h=>(/^\/item\/(\d{1,18})(?:\/edit)?(?:\?|$)/.exec(h||"")||[])[1],here=()=>location.pathname+location.search,name=l=>q1(l,".nall")?.getAttribute("href");
let seq=0,at=here();
const mark=(list,id)=>{for(const a of list.querySelectorAll("ul.log a[href^='/item/']"))if(idOf(a.getAttribute("href"))===id)a.setAttribute("aria-current","true");else a.removeAttribute("aria-current")},
go=async(href,push,plain)=>{const n=++seq,id=idOf(href),main=q1(document,"main"),list=q1(main,":scope>aside.nlist");if(list)mark(list,id);let doc=null;
 try{await q1(main,":scope>form.ned")?.leave?.()}catch{}
 try{const r=await fetch(href,{headers:{Accept:"text/html"}});if(r.ok)doc=new DOMParser().parseFromString(await r.text(),"text/html")}catch{}
 if(n!==seq)return;const got=q1(doc,"main>aside.nlist");
 if(!list||!got||!(q1(doc,DOC)||q1(doc,"main>form.ned[data-id]"))||name(got)!==name(list))return push?location.assign(href):location.reload();
 const put=()=>{if(n!==seq)return;
 for(const x of[...main.children])if(!x.matches(SIDE))x.remove();
 main.append(...[...q1(doc,"main").children].filter(x=>!x.matches(SIDE)));
 // 목록 칸: 읽은 줄 밖이라 끝에 따로 섰던 옛 노트는 빼고, 새 노트가 줄에 없으면 받은 화면의 그 줄을 붙인다
 const out=q1(list,"li.out");if(out&&!q1(out,"a[aria-current]"))out.remove();
 if(!q1(list,"ul.log a[aria-current]")&&q1(got,"li.out"))q1(list,"ul.log")?.append(q1(got,"li.out"));
 for(const a of list.querySelectorAll(".nlh a[href^='/item/'],p.more a[href^='/item/']"))a.setAttribute("href",a.getAttribute("href").replace(/^\/item\/\d+(\/edit)?/,href.split("?")[0]));
 const on=new Map([...doc.querySelectorAll("main>details.ntree a[aria-current]")].map(a=>[a.getAttribute("href"),a.getAttribute("aria-current")])),tree=q1(main,":scope>details.ntree");
 for(const a of tree?.querySelectorAll("a[href]")??[]){const v=on.get(a.getAttribute("href"));if(!v){a.removeAttribute("aria-current");continue}
  a.setAttribute("aria-current",v);for(let d=a.closest("details");d&&d!==tree;d=d.parentElement?.closest("details"))d.open=true}
 if(push){history.pushState(null,"",href);scrollTo(0,0)}at=here();document.title=doc.title;
 document.dispatchEvent(new Event("engram:reloaded"));document.dispatchEvent(new Event("engram:opened"))};
 await(plain?put():turn(put))};
document.addEventListener("click",e=>{if(!W.matches||e.defaultPrevented||e.button||e.metaKey||e.ctrlKey||e.shiftKey||e.altKey||(typeof dirty==="function"&&dirty()))return;
 const h=e.target?.closest?.("main>aside.nlist ul.log a[href^='/item/'],.dochead>a.nedit,form.ned[data-id] .nback")?.getAttribute("href");if(!idOf(h))return;e.preventDefault();if(h!==here())go(h,true)});
// 브라우저가 스스로 움직임을 보여 준 뒤로 가기(손가락으로 밀기)에는 더 얹지 않는다
addEventListener("popstate",e=>{if(here()!==at)go(here(),false,e.hasUAVisualTransition)})}catch{}})();
// 키보드 훑기(2026-12-20, 노트 1-6): 넓은 화면(1200px~)의 노트 틀(나무 | 목록 | 본문)을 키로 훑는다. 글 칸에 커서가 있거나, 창(빠른 열기 같은 dialog)이 열려 있거나, 꾸밈 키를 같이 누르면 먹지 않는다.
// j, k 는 어디서나, 위아래 화살표는 목록의 줄에 초점이 있을 때만 줄을 옮긴다(본문을 읽는 중에는 화살표가 평소처럼 스크롤이다). j, k 는 자리(code)로 본다: 한글 자판에서도 먹는다.
// 옮긴 줄은 그 줄을 누른 것과 같다(click): 노트 화면은 본문만 바꿔 끼우고(노트 1-5), /notes 는 미리 읽기 칸에 띄운다. 미리 읽기가 없는 /notes 에서는 초점만 옮기고 Enter 로 연다.
// 키를 누르고 있는 동안은 줄만 옮기고 뗄 때 한 번 받는다. Enter 는 읽는 칸(본문, 미리 읽기 칸)으로 초점을 옮긴다. 노트 화면에 쓰던 글이 있으면(dirty) 옮기지 않는다(누른 것처럼 쪽을 옮기면 그 글을 잃는다).
// 좌우 화살표는 나무 가지를 접고 편다: 나무에 초점이 있으면 그 가지, 아니면 지금 목록의 가지(없으면 노트가 사는 가지). 왼쪽은 펴진 것 가운데 가장 안쪽을 접고 오른쪽은 접힌 것 가운데 가장 바깥쪽을 편다.
// 가지 머리를 누른 것과 같아서 접고 편 것이 기기에 남는다(ntree).
(()=>{try{if(typeof matchMedia!=="function"||!document.querySelector?.("main>details.ntree"))return;
const W=matchMedia("(min-width:1200px)"),note=()=>document.querySelector("main>aside.nlist"),
rows=()=>[...(note()||document.querySelector("main")).querySelectorAll("ul.log a[href^='/item/']")].filter(a=>a.offsetParent),
live=()=>!!note()||document.body.classList.contains("np"),
read=()=>document.querySelector(note()?"main>.sheet.doc":"aside.npane");
let late=null;
const step=(d,held)=>{const all=rows(),f=all.indexOf(document.activeElement),a=all[(f<0?all.findIndex(x=>x.hasAttribute("aria-current")):f)+d];if(!a)return;
 a.focus();if(!live())return;if(held)late=a;else{late=null;a.click()}},
fold=open=>{const t=document.querySelector("main>details.ntree .ntr"),f=document.activeElement,a=t?.contains(f)?f:t?.querySelector("[aria-current=page]")||t?.querySelector("[aria-current=location]"),chain=[];
 for(let d=a?.closest("details[data-k]");d;d=d.parentElement.closest("details[data-k]"))chain.push(d);
 const d=open?chain.reverse().find(x=>!x.open):chain.find(x=>x.open),s=d?.querySelector(":scope>summary");if(!s)return false;
 if(d.contains(f)&&!s.contains(f))(s.querySelector("a")||s).focus();s.click();return true};
document.addEventListener("keydown",e=>{if(!W.matches||e.defaultPrevented||e.isComposing||e.metaKey||e.ctrlKey||e.altKey||e.shiftKey||e.target?.closest?.("input,textarea,select,[contenteditable],video,audio")||document.querySelector("dialog[open]"))return;
 const on=rows().includes(document.activeElement),d=e.code==="KeyJ"||on&&e.key==="ArrowDown"?1:e.code==="KeyK"||on&&e.key==="ArrowUp"?-1:0;
 if(d){if(note()&&typeof dirty==="function"&&dirty())return;e.preventDefault();return step(d,e.repeat)}
 if(e.key==="Enter"&&on&&live()){const r=read();if(!r)return;e.preventDefault();r.tabIndex=-1;r.focus({preventScroll:true})}
 else if((e.key==="ArrowLeft"||e.key==="ArrowRight")&&fold(e.key==="ArrowRight"))e.preventDefault()});
document.addEventListener("keyup",()=>{const a=late;late=null;if(a?.isConnected)a.click()})}catch{}})();
// 곁 칸(aside.rail, 2026-12-15): 넓은 화면(1200px 이상)에서 본문 옆 정보 칸을 「정보」 단추나 ⌘\ 로 접는다. 접은 것은 노트 편집기 옆 칸과 같은 이름(nside)으로 기기에 남는다. 넓은 화면에서는 목차를 펼쳐 둔다(창을 넓혀도). 더보기 메뉴가 없는 버전 관리 화면은 버전 목록이 곧 할 일이라 단추를 두지 않고 접지도 않는다.
// 왼쪽 틀(나무와 목록, 노트 1-3)이 서서 남은 폭이 본문과 정보 칸을 나란히 두기에 좁으면(motion.js 의 roomy), 손으로 접거나 편 적이 없는 기기에서는 접어 둔다.
(()=>{try{if(typeof matchMedia!=="function"||!document.querySelector?.("main .rail"))return;
const W=matchMedia("(min-width:1200px)"),
shut=()=>{let v=null;try{v=localStorage.getItem("nside")}catch{}return v==="0"||(v===null&&!!document.querySelector("main>aside.nlist")&&!roomy())},
paint=()=>{const m=document.querySelector(".dochead .dmenu");document.body.classList.toggle("rshut",shut()&&!!m);let b=document.querySelector(".rlt");
 if(m&&!b){b=document.createElement("button");b.setAttribute("type","button");b.className="rlt";b.textContent="정보";b.setAttribute("aria-controls","rail");m.before(b)}
 if(b)b.setAttribute("aria-expanded",String(!shut()));const t=document.querySelector(".rail details.toc");if(t&&W.matches)t.open=true},
flip=()=>{try{localStorage.setItem("nside",shut()?"1":"0")}catch{}paint()};
document.addEventListener("click",e=>{if(e.target?.closest?.(".rlt"))flip()});
document.addEventListener("keydown",e=>{if((e.metaKey||e.ctrlKey)&&e.code==="Backslash"&&W.matches&&!e.isComposing&&document.querySelector("main .rail")&&document.querySelector(".dochead .dmenu")){e.preventDefault();flip()}});
document.addEventListener("engram:reloaded",paint);W.addEventListener("change",paint);addEventListener("resize",paint);paint()}catch{}})();
// 노트 목록 미리 읽기(2026-12-15): 데스크톱(1200px 이상)의 /notes 에서 노트를 누르면 쪽을 옮기지 않고 목록 옆 칸(aside.npane)에 그 노트를 펼쳐 읽는다.
// 읽기만 한다(노트 화면을 받아 그린 본문만 옮긴다). 두 번 누르거나 칸의 「한 장으로」 로 한 장 화면에 간다. 「미리 읽기」 단추나 ⌘\ 로 끄면 예전처럼 누를 때 쪽을 옮기고, 끈 것은 기기에 남는다(npane).
// 골라서(누르거나 j, k 로) 읽은 노트는 연 기록을 남겨 「최근」 에 쌓인다(engram:opened 에 그 노트의 주소를 싣는다). 화면이 뜰 때 저절로 뜨는 첫 노트는 고른 것이 아니라 남기지 않는다.
(()=>{try{if(location.pathname!=="/notes"||typeof matchMedia!=="function"||typeof DOMParser!=="function")return;
const W=matchMedia("(min-width:1200px)"),off=()=>{try{return localStorage.getItem("npane")==="0"}catch{return false}},on=()=>W.matches&&!off(),
el=(tag,cls,text)=>{const x=document.createElement(tag);if(cls)x.className=cls;if(text!=null)x.textContent=text;return x},
idOf=a=>(/^\/item\/(\d{1,18})(?:\?|$)/.exec(a?.getAttribute("href")||"")||[])[1];
let pane=null,cur=null,seq=0;
const hrefOf=id=>[...document.querySelectorAll("main ul.log a")].find(a=>idOf(a)===id)?.getAttribute("href")||"/item/"+id,
mark=()=>{for(const a of document.querySelectorAll("main ul.log a"))if(cur&&idOf(a)===cur)a.setAttribute("aria-current","true");else a.removeAttribute("aria-current")},
// 처음 열 때는 읽을 글과 같은 칸(제목, 본문 세 문단)에 막대를 둔다. 읽던 글이 있으면 그 글을 옅게 둔 채 바꾼다
bones=()=>{const h=el("div","nph"),t=el("h2"),md=el("div","md");t.append(el("span","sk w2"));h.append(t,el("span","npfull"));h.lastChild.append(el("span","sk tl"));for(const n of[3,2,3]){const p=el("p");for(let k=1;k<=n;k++)p.append(el("span","sk w"+(k<n?4:n)));md.append(p)}pane.replaceChildren(h,md)},
show=async(id,picked)=>{cur=id;mark();const n=++seq;if(pane.firstChild)pane.setAttribute("aria-busy","true");else bones();let doc=null;
 try{const r=await fetch("/item/"+id,{headers:{Accept:"text/html"}});if(r.ok)doc=new DOMParser().parseFromString(await r.text(),"text/html")}catch{}
 if(n!==seq||!pane)return;pane.removeAttribute("aria-busy");
 const h=el("div","nph"),full=el("a","npfull","한 장으로"),md=el("div","md"),src=doc?.querySelector(".sheet.doc .md");
 full.href=hrefOf(id);full.title="한 장 화면으로 열기";h.append(el("h2",null,doc?.querySelector(".dochead h1")?.textContent||"열지 못했어요"),full);
 if(src&&!src.matches(".empty"))md.append(...document.importNode(src,true).childNodes);else md.append(el("p","m",doc?"본문이 없어요":"잠시 뒤 다시 눌러 주세요"));
 for(const i of md.querySelectorAll("input,button,select,textarea"))i.disabled=true;
 const box=pane,put=()=>{if(n!==seq)return;box.replaceChildren(h,md,...(doc?.querySelector("p.turn")?[el("p","m","긴 글이에요. 한 장 화면에서 이어 읽어요")]:[]));box.scrollTop=0};
 await(picked?turn(put):put());
 if(picked&&src&&typeof CustomEvent==="function")document.dispatchEvent(new CustomEvent("engram:opened",{detail:"/item/"+id}))},
paint=()=>{const use=on(),h=document.querySelector("main .head");document.body.classList.toggle("np",use);let b=document.querySelector(".npt");
 if(h&&!b){b=el("button","npt","미리 읽기");b.setAttribute("type","button");h.append(b)}if(b)b.setAttribute("aria-pressed",String(!off()));
 if(!use){pane?.remove();pane=null;cur=null;return mark()}
 if(!pane){pane=el("aside","npane");pane.setAttribute("aria-label","노트 읽기");document.querySelector("main").after(pane)}
 const as=[...document.querySelectorAll("main ul.log a")].filter(idOf),blank=()=>pane.replaceChildren(el("p","m","노트를 선택해 주세요"));
 if(cur){if(as.some(a=>idOf(a)===cur))return mark();cur=null;seq++;pane.removeAttribute("aria-busy");return blank()}if(as[0])show(idOf(as[0]));else blank()},
flip=()=>{try{localStorage.setItem("npane",off()?"1":"0")}catch{}paint()};
document.addEventListener("click",e=>{if(e.target?.closest?.(".npt"))return flip();if(!on()||e.defaultPrevented||e.button||e.metaKey||e.ctrlKey||e.shiftKey||e.altKey)return;
 const a=e.target?.closest?.("main ul.log a"),id=idOf(a);if(!id)return;e.preventDefault();if(e.detail>1)location.href=a.href;else show(id,true)});
document.addEventListener("keydown",e=>{if((e.metaKey||e.ctrlKey)&&e.code==="Backslash"&&W.matches&&!e.isComposing){e.preventDefault();flip()}});
document.addEventListener("engram:reloaded",paint);W.addEventListener("change",paint);paint()}catch{}})();
// 노트 목록 정렬·촘촘한 줄(2026-12-20): 고른 정렬(nsort)과 촘촘한 줄(ndense)은 이 기기에 남는다. 정렬 없이 /notes 를 열면 남겨 둔 정렬로 다시 연다(찾는 중에는 잘 맞는 순서 그대로 둔다).
(()=>{try{if(location.pathname!=="/notes"||typeof document.querySelector!=="function")return;
const get=k=>{try{return localStorage.getItem(k)}catch{return null}},put=(k,v)=>{try{v?localStorage.setItem(k,v):localStorage.removeItem(k)}catch{}},
u=new URL(location.href),s=get("nsort");
if(s&&!u.searchParams.has("sort")&&!u.searchParams.get("q")&&[...document.querySelectorAll(".nsort a[data-sort]")].some(a=>a.dataset.sort===s)){u.searchParams.set("sort",s);return location.replace(u.href)}
const paint=()=>{const on=get("ndense")==="1",at=document.querySelector(".nbar .nsort");document.body.classList.toggle("nd",on);let b=document.querySelector(".ndense");
 if(at&&!b){b=document.createElement("button");b.setAttribute("type","button");b.className="chip ndense";b.textContent="촘촘하게";at.after(b)}if(b)b.setAttribute("aria-pressed",String(on))};
document.addEventListener("click",e=>{const t=e.target;if(!t?.closest)return;
 const a=t.closest(".nsort a[data-sort]");if(a)return put("nsort",a.dataset.sort);
 if(t.closest(".ndense")){put("ndense",get("ndense")==="1"?"":"1");paint()}});
document.addEventListener("engram:reloaded",paint);paint()}catch{}})();
// 노트 목록의 「더보기」(2026-12-20): 쪽을 옮기지 않고, 그 링크의 화면을 받아 아직 없는 줄만 목록 끝에 덧붙이고 주소를 바꾼다(새로 고쳐도 같은 줄 수). 받지 못하면 보통 링크로 간다.
// /notes 의 목록과 노트 한 건 화면의 목록 칸(aside.nlist, 노트 1-4)이 같이 쓴다. 목록 칸 끝에 따로 선 지금 노트(li.out)는 새로 받은 줄에 제자리가 있을 수 있어 먼저 뺀다.
// ponytail: 덧붙일 때마다 그 링크의 화면 전체(많아야 1,000줄)를 받는다. 느려지면 서버가 다음 줄만 주는 길을 만든다.
(()=>{try{if(typeof DOMParser!=="function"||(location.pathname!=="/notes"&&!document.querySelector?.("main>aside.nlist")))return;
const key=li=>li.querySelector("a[href^='/item/']")?.getAttribute("href");
let busy=false;
document.addEventListener("click",async e=>{const m=e.target?.closest?.("main p.more a");if(!m)return;
 const at=m.closest("aside.nlist")?"main>aside.nlist ul.log":location.pathname==="/notes"?"main ul.log":null,ul=at&&document.querySelector(at);
 if(!ul||e.defaultPrevented||e.button||e.metaKey||e.ctrlKey||e.shiftKey||e.altKey)return;
 e.preventDefault();if(busy)return;busy=true;m.setAttribute("aria-busy","true");
 try{const r=await fetch(m.href,{headers:{Accept:"text/html"}});if(!r.ok)throw 0;
  const got=new DOMParser().parseFromString(await r.text(),"text/html").querySelector(at);if(!got)throw 0;
  ul.querySelector("li.out")?.remove();
  const have=new Set([...ul.children].map(key)),rows=[...got.children].filter(li=>!have.has(key(li))).map(li=>document.importNode(li,true)),tail=(got.closest("section")||got).nextElementSibling;
  ul.append(...rows);const p=m.closest("p.more");if(tail?.matches("p"))p.replaceWith(document.importNode(tail,true));else p.remove();
  history.replaceState(history.state,"",m.href);
  rows[0]?.querySelector("a[href^='/item/']")?.focus({preventScroll:true})}catch{location.href=m.href}
 busy=false})}catch{}})();
// 노트 나무(2026-12-20, 노트 1-1): /notes 와 노트 한 건 화면(노트 1-3)의 왼쪽 나무(details.ntree)는 서버가 그린다. 여기서는 기억만 한다.
// 가지를 손으로 접고 편 것은 이 기기에 남기고(ntree, 가지 이름 -> 0|1) 다음에 열 때 그대로 둔다. 지금 보는 가지를 품은 가지는 접어 뒀어도 펴서 보여 준다.
// 넓은 화면(1200px~)에서는 나무가 늘 펴져 있고 따로 스크롤한다. 그 스크롤 자리는 이 탭에 남겨(ntree-y) 가지를 눌러 다시 열려도 그 자리다. 좁은 화면에서는 나무가 한 단계다(아래 「폰 세 단계」).
(()=>{try{if(typeof matchMedia!=="function"||!document.querySelector?.("main>details.ntree"))return;
const W=matchMedia("(min-width:1200px)"),tree=()=>document.querySelector("main>details.ntree"),
load=()=>{try{const m=JSON.parse(localStorage.getItem("ntree")||"{}");return m&&typeof m==="object"?m:{}}catch{return{}}};
let y=0;try{y=+sessionStorage.getItem("ntree-y")||0}catch{}
const paint=()=>{const t=tree();if(!t)return;if(W.matches)t.open=true;const m=load();
 for(const d of t.querySelectorAll("details[data-k]")){const v=m[d.dataset.k];if(v===1)d.open=true;else if(v===0&&!d.querySelector("[aria-current]"))d.open=false}
 if(W.matches)t.scrollTop=y;if(!t.dataset.on){t.dataset.on="1";t.addEventListener("scroll",()=>{y=t.scrollTop},{passive:true})}};
document.addEventListener("click",e=>{const s=e.target?.closest?.("details.ntree summary");if(!s||e.target.closest("a"))return;
 const d=s.parentElement,k=d.dataset.k;if(!k)return;const m=load();m[k]=d.open?0:1;try{localStorage.setItem("ntree",JSON.stringify(m))}catch{}});
addEventListener("pagehide",()=>{try{sessionStorage.setItem("ntree-y",String(y))}catch{}});
document.addEventListener("engram:reloaded",paint);W.addEventListener("change",paint);paint()}catch{}})();
// 태그 가지(2026-12-21, 노트 3-2): 나무의 태그 가지 도구 줄(li.tgb, 서버는 「정리」 링크만 그린다)에 좁히기 칸과 「이름순」 단추를 단다. 읽기만 하는 화면에는 서버가 단추를 그리지 않아 여기서 단다.
// 이름순(ntsort=name)은 이 기기에 남는다. 이름순이거나 좁히는 동안에는 「그 밖」 의 줄을 꺼내 한 줄로 세우고(ul.tgf), 좁히는 동안에는 숨겨 둔 한 번 쓴 태그도 걸린다(ul.tgq).
// 칸을 비우고 많이 쓴 순으로 돌아가면 서버가 그린 자리로 되돌린다(줄마다 처음 자리를 기억한다: bar.rows 의 순서와 r.sub). 칸에서 Enter 는 걸린 첫 태그를 열고 Esc 는 칸을 비운다.
// 친 글자는 쓰던 글로 치지 않는다(칠 때마다 칸의 처음 값을 같이 맞춘다): dirty() 에 걸리면 좁혀 둔 동안 1분 새로 고침, j·k, 본문 바꿔 끼우기가 멈춘다. 대신 새로 고침이 나무를 갈아 끼우면 친 글자(kept)를 다시 넣고 다시 좁힌다.
// ⌘-클릭(Ctrl-클릭): 나무의 태그 줄을 누르면 그 태그 하나로 바꾸지 않고 지금 목록의 조건에 더한다(이미 든 태그면 뺀다). 노트 화면에서는 목록 칸이 보여 주는 목록(a.nall)의 조건이 바탕이다.
// 그래서 태그 줄은 ⌘-클릭으로 새 탭에 열리지 않는다(가운데 단추나 ⇧-클릭은 그대로다).
// 중첩 태그(노트 3-1): 아랫가지(li.tgc)는 윗가지 줄 밑에 접혀 있다. 이름은 링크의 태그 전체(요리/메인)로 본다. 이름순은 가지 안의 줄도 다시 세운다(bar.kids 가 처음 순서를 기억한다).
// 좁히는 동안에는 제 이름이나 밑의 줄이 걸린 줄만 남기고 가지를 펴 둔다. 칸을 비우면 접고 편 것이 치기 전으로 돌아간다(d.was).
(()=>{try{if(!document.querySelector?.("main>details.ntree"))return;
let kept="";
const az=()=>{try{return localStorage.getItem("ntsort")==="name"}catch{return false}},name=li=>li.tag??=new URLSearchParams(li.querySelector("a.tl")?.search).get("tag")||"",hit=(li,q)=>name(li).toLowerCase().includes(q),ab=(a,b)=>name(a).localeCompare(name(b),"ko"),
lay=bar=>{const ul=bar.parentElement,q=bar.firstChild.value.trim().toLowerCase(),by=az(),flat=by||!!q,more=ul.querySelector(":scope>li>details[data-k=tags-more]>ul"),
  rows=by?[...bar.rows].sort(ab):bar.rows,end=ul.querySelector(":scope>li:not(.tgr,.tgb)");
 for(const r of bar.all)r.hidden=!!q&&!hit(r,q)&&![...r.querySelectorAll("li.tgc")].some(k=>hit(k,q));
 for(const[u,o]of bar.kids){u.append(...(by?[...o].sort(ab):o));const d=u.parentElement;if(q){d.was??=d.open;d.open=true}else if(d.was!=null){d.open=d.was;d.was=null}}
 ul.classList.toggle("tgf",flat);ul.classList.toggle("tgq",!!q);
 const main=rows.filter(r=>flat||!r.sub);if(end)end.before(...main);else ul.append(...main);if(!flat)more?.append(...rows.filter(r=>r.sub));
 bar.children[1].setAttribute("aria-pressed",String(by))},
paint=()=>{const bar=document.querySelector(".ntr li.tgb");if(!bar)return;
 if(!bar.rows){const ul=bar.parentElement,i=document.createElement("input"),b=document.createElement("button");
  i.type="search";i.placeholder="좁히기";i.setAttribute("aria-label","태그 좁히기");i.autocomplete="off";b.setAttribute("type","button");b.textContent="이름순";b.title="태그를 이름순으로 세우기";i.value=i.defaultValue=kept;bar.prepend(i,b);
  bar.rows=[...ul.querySelectorAll("li.tgr:not(.tg1)"),...ul.querySelectorAll("li.tg1")];for(const r of bar.rows)r.sub=r.parentElement!==ul;
  bar.all=[...bar.rows,...ul.querySelectorAll("li.tgc")];bar.kids=[...ul.querySelectorAll("li:is(.tgr,.tgc)>details>ul")].map(u=>[u,[...u.children]])}
 lay(bar)};
document.addEventListener("input",e=>{const i=e.target,bar=i?.closest?.(".ntr li.tgb");if(!bar?.rows)return;kept=i.defaultValue=i.value;lay(bar)});
document.addEventListener("keydown",e=>{const i=e.target,bar=i?.closest?.(".ntr li.tgb");if(!bar?.rows||i.tagName!=="INPUT"||e.isComposing||!i.value)return;
 if(e.key==="Enter"){e.preventDefault();const q=i.value.trim().toLowerCase();[...bar.parentElement.querySelectorAll("li:is(.tgr,.tgc)")].find(r=>hit(r,q))?.querySelector("a.tl").click()}
 else if(e.key==="Escape"){e.preventDefault();kept=i.defaultValue=i.value="";lay(bar)}});
document.addEventListener("click",e=>{const t=e.target;if(!t?.closest)return;const b=t.closest(".ntr li.tgb>button");
 if(b){try{if(az())localStorage.removeItem("ntsort");else localStorage.setItem("ntsort","name")}catch{}return lay(b.parentElement)}
 if(e.defaultPrevented||e.button||!(e.metaKey||e.ctrlKey)||e.shiftKey||e.altKey)return;
 const a=t.closest(".ntr a.tl[href^='/notes?tag=']");if(!a)return;
 const tag=new URL(a.href).searchParams.get("tag"),u=new URL(document.querySelector("main>aside.nlist a.nall")?.href||location.href);if(u.pathname!=="/notes")return;
 const keep=[...u.searchParams].filter(([k,v])=>k!=="n"&&!(k==="tag"&&v===tag));if(!u.searchParams.getAll("tag").includes(tag))keep.push(["tag",tag]);
 e.preventDefault();const qs=new URLSearchParams(keep).toString();location.href="/notes"+(qs?"?"+qs:"")});
document.addEventListener("engram:reloaded",paint);paint()}catch{}})();
// 폰 세 단계(2026-12-20, 노트 1-7): 좁은 화면(1200px 아래)에서 노트는 나무 -> 목록 -> 노트로 들어간다. 서버는 셋을 다 그려 보내고 page.css 가 한 단계만 보인다.
// 나무 단계는 /notes 주소 끝의 #ntree 다. 목록 위 「< 목록 이름」(a.nup)이 그리로 가고, 나무의 가지를 누르면 그 목록이 열린다. 1분 새로 고침이 화면을 갈아 끼워도 남게 body 에 nt1 을 단다.
// 아래 탭 「노트」: 다른 화면에 있다가 누르면 이 탭에서 마지막에 보던 단계(nstep)로 돌아가고, 노트 안에서 누르면 나무로 간다. 보던 것이 없으면 나무다.
// [+](button.nplus): 접혀 있는 한 줄 남기기 칸(form.note[data-line])을 찾기 칸 아래 제자리에 편다(body.npl). 그 칸에 「편집기」 도 있다. [+] 를 다시 누르거나 칸 밖을 누르거나 Esc 로 닫는다.
// 넓은 화면(1200px~)도 같다(2026-12-21, 목록 머리 줄이기). 칸에 쓰던 글이 있으면 밖을 눌러도 닫지 않고, 쓰던 글이나 채울 제목(/notes?new=)을 들고 열린 화면은 편 채로 시작한다.
// 단추는 여기서 단다(읽기만 하는 화면에는 단추를 그리지 않는다). 화면을 갈아 끼우면 다시 단다. 자리는 머리 줄 오른쪽이다(떠 있으면 그 높이 줄의 수·날짜를 가린다): 좁은 화면은 머리 줄 앞, 넓은 화면은 제목 줄(.head) 안.
// 노트의 「< 목록 이름」(aside.nlist 의 a.nall): 바로 그 목록에서 온 노트면(document.referrer 가 같은 조건의 /notes) 새로 열지 않고 뒤로 간다. 보던 스크롤과 「더보기」 로 받은 줄이 그대로다.
(()=>{try{const B=document.body;if(typeof document.querySelector!=="function"||!B?.classList)return;
const W=typeof matchMedia==="function"?matchMedia("(min-width:1200px)"):null,line=()=>document.querySelector("form.note[data-line] textarea"),
inside=()=>location.pathname==="/notes"||!!document.querySelector("main>aside.nlist")&&!document.querySelector("main>form.ned"),
paint=()=>{const t=location.pathname==="/notes"?document.querySelector("main>details.ntree"):null,on=!!t&&location.hash==="#ntree";B.classList.toggle("nt1",on);if(on)t.open=true;
 if(inside())try{sessionStorage.setItem("nstep",location.pathname+location.search+location.hash)}catch{}
 let b=document.querySelector(".nplus");const m=document.querySelector("form.note[data-line]")?.closest("main");
 if(m&&!b){b=document.createElement("button");b.setAttribute("type","button");b.className="nplus";b.setAttribute("aria-label","새 노트");b.title="한 줄 남기기 | 편집기는 Option+N";b.innerHTML='<svg class="i" aria-hidden="true"><use href="#i-plus"/></svg>'}
 const h=m?.querySelector(":scope>.head"),to=W?.matches&&h||m;
 if(to&&b.parentElement!==to){if(to===h)h.append(b);else(m.querySelector(":scope>.nup")||h||m.firstElementChild).before(b)}
 b?.setAttribute("aria-expanded",String(B.classList.contains("npl")))},
plus=on=>{B.classList.toggle("npl",on);paint();if(on)line()?.focus()},
ripe=()=>{if(line()?.value.trim()&&!B.classList.contains("npl")){B.classList.add("npl");paint()}};
document.addEventListener("click",e=>{const t=e.target;if(!t?.closest)return;if(t.closest(".nplus"))return plus(!B.classList.contains("npl"));
 const up=t.closest("main>aside.nlist a.nall");
 if(up&&!e.defaultPrevented&&!e.button&&!e.metaKey&&!e.ctrlKey&&!e.shiftKey&&!e.altKey&&history.length>1&&typeof matchMedia==="function"&&matchMedia("(max-width:1199px)").matches){
  const key=u=>u.origin+u.pathname+"?"+[...u.searchParams].filter(p=>p[0]!=="n").map(p=>p.join("=")).sort().join("&");let from="";try{from=key(new URL(document.referrer))}catch{}
  if(from===key(new URL(up.href))){e.preventDefault();return history.back()}}
 if(B.classList.contains("npl")&&(t===B||t===document.documentElement||t.closest("main,nav"))&&!t.closest("form.note[data-line]")&&!line()?.value.trim())plus(false);
 if(!t.closest('.tabs>a[href="/notes"]')||e.defaultPrevented||e.button||e.metaKey||e.ctrlKey||e.shiftKey||e.altKey)return;
 let to=null;if(!inside())try{to=sessionStorage.getItem("nstep")}catch{}
 e.preventDefault();location.href=/^\/(notes|item\/\d{1,18})([?#]|$)/.test(to||"")?to:"/notes#ntree"});
document.addEventListener("keydown",e=>{if(e.key==="Escape"&&B.classList.contains("npl")&&!e.isComposing&&e.target?.getAttribute?.("aria-expanded")!=="true"){e.preventDefault();plus(false)}});
if(location.pathname==="/notes"&&new URLSearchParams(location.search).get("new")?.trim())B.classList.add("npl");
addEventListener("hashchange",paint);addEventListener("pageshow",ripe);W?.addEventListener("change",paint);document.addEventListener("engram:reloaded",paint);paint();ripe()}catch{}})();
// 대시보드 세 칸(2026-12-15): 데스크톱(1200px 이상)이면 오른쪽 칸의 「봇이 한 일」 과 왼쪽 아래의 「변경 기록」 을 셋째 칸(.third)으로 옮긴다. 서버가 그리는 것은 두 칸 그대로다.
// 옮긴 카드는 순서 끌기에서 빠진다(data-order 를 뗀다). 창이 다시 좁아지면 두 카드를 제자리로 돌려놓는다(화면을 새로 받지 않아 쓰던 칸이 그대로다). 봇 카드 자리는 숨은 표시(.bothome)로 기억한다.
(()=>{try{if(typeof matchMedia!=="function"||typeof document.querySelector!=="function")return;const W=matchMedia("(min-width:1200px)"),
lay=()=>{const g=document.querySelector("main .grid.daily"),side=g?.querySelector(":scope>.side");if(!side)return;const t=g.querySelector(":scope>.third");
 if(!W.matches){if(!t)return;const bot=t.querySelector(":scope>div:not(.card)"),ch=t.querySelector(":scope>.card.changes"),home=side.querySelector(":scope>.bothome");
  if(bot){bot.setAttribute("data-order","bot");if(home)home.replaceWith(bot);else side.append(bot)}if(ch)g.append(ch);return t.remove()}
 if(t)return;const bot=side.querySelector(':scope>[data-order="bot"]'),ch=g.querySelector(":scope>.card.changes");if(!bot&&!ch)return;
 const n=document.createElement("div");n.className="stack third";if(bot){const home=document.createElement("i");home.className="bothome";home.hidden=true;bot.before(home);bot.removeAttribute("data-order");n.append(bot)}if(ch)n.append(ch);g.append(n)};
document.addEventListener("engram:reloaded",lay);W.addEventListener("change",lay);lay()}catch{}})();
// 줄 아래 펼치는 칸(.panel)의 닫기와 복사 줄(.copyrow), 노트 공유 칸(.share). 공유는 /share/act 로 보낸다(주인 기기만, 서버가 막는다)
// 받는 링크(2026-12-14): 종류를 「받는 링크」로 고르면 칸 정의(.sform)가 열리고 노트 첫 표의 머리 줄로 채운다. 받은 줄은 본문 아래 .inbox 에
// 표로 보인다. 바깥 사람이 쓴 글이라 textContent 로만 넣는다. 「표에 넣기」가 끝나면 화면을 다시 읽어 노트의 표를 새로 그린다
// 틀로 받기(2026-12-15): 받는 링크의 「받을 곳」을 틀로 고르면 질문이 그 틀의 칸이 되고(칸 줄 대신 질문 목록만 보인다), 받은 줄 함의 단추가 「항목으로 넣기」가 된다
// 받은 줄 알림(2026-12-15): 오늘 화면의 한 줄(#inbox)로 왔으면 함을 그린 뒤 한 번만 그리로 내려간다(숨은 칸에는 브라우저가 못 간다)
// 읽는 링크의 의견 칸(2026-12-15): 만들 때 「글 끝에 의견 칸 두기」를 고르거나 목록의 「의견 받기」로 켠다(op comments). 받은 의견은 받는 링크와 같은 함에 모이고 「의견 닫기」(op close)로 끈다
// 자동 반영(2026-12-16): 읽는 링크 줄의 「자동 반영 켜기」·「끄기」(op auto). 켠 링크는 노트를 저장할 때마다 링크의 글이 따라 바뀐다. 확인창 없이 켠 뒤 한 줄로 알린다
// CSV 내려받기(2026-12-15): 받은 줄 함의 「CSV 내려받기」는 고른 줄이 있으면 그 줄만, 없으면 노트 표의 줄(머리 줄이 칸 이름과 같은 첫 표, 「표에 넣기」가 넣는 그 표)과
// 받은 줄 전부를 파일 하나로 낸다. 공유 칸 목록의 받는 링크 줄에도 같은 단추가 있다(함이 사라진 끝난 링크용). 화면에 이미 있는 글로만 만들고 서버에 새로 묻지 않는다(목록 단추만 op rows).
// 엑셀이 한글을 읽게 UTF-8 BOM 을 붙이고, = + - @ 로 시작하는 칸은(앞에 빈칸·줄 바꿈·BOM 이 있어도) 앞에 ' 를 붙여 수식으로 돌지 않게 한다(숫자만 있는 칸은 그대로)
(()=>{try{let told=null,went=0,got=new Map();const SAY={"view_only":"이 기기에서는 공유 링크를 다룰 수 없어요.",
"edit_off":"공유를 쓸 수 없는 설정이에요.",
"not_found":"공유할 수 있는 노트가 아니에요(원고 글이나 지운 노트는 안 돼요).",
"share_limit":"이 노트의 링크가 20개라 더 만들 수 없어요. 안 쓰는 링크의 공유를 중지해 주세요.",
"share_no_public":"바깥에서 여는 주소가 아직 설정되지 않아 링크를 만들 수 없어요. 설정이 끝나면 다시 열어 주세요.",
"share_too_many_images":"그림이 50장보다 많아 공유할 수 없어요.",
"share_sensitive":"민감 태그가 붙은 노트는 공유할 수 없어요.",
"bad_share_fields":"칸을 확인해 주세요. 이름은 서로 다르게 60자까지 쓸 수 있고 | 는 쓸 수 없어요. '선택' 칸에는 선택지를 두 개 이상 적어 주세요.",
"share_type_unfit":"이 양식으로는 받을 수 없어요. 칸이 19개를 넘거나, '제목'이라는 칸이 있거나, 필수 칸이 다른 항목을 가리켜요.",
"share_no_rows":"그 줄은 이미 넣었거나 버렸어요. 새로고침해 주세요.",
"version_conflict":"노트가 다른 곳에서 먼저 바뀌었어요. 새로고침한 뒤 다시 눌러 주세요.",
"api_timeout":"응답이 늦어요. 목록을 다시 열어 확인해 주세요.",
"":"Engram에 연결할 수 없어요. 잠시 뒤 다시 해 주세요."},
H={"X-Engram-Edit":"1","Content-Type":"application/json"},
FMT=[["text","글"],["longtext","긴 글"],["number","숫자"],["date","날짜"],["select","선택"]],
X='<svg class="i" aria-hidden="true"><use href="#i-x"/></svg>',
hex=()=>Array.from(crypto.getRandomValues(new Uint8Array(16)),b=>b.toString(16).padStart(2,"0")).join(""),
call=async b=>{try{const r=await fetch("/share/act",{method:"POST",cache:"no-store",headers:H,body:JSON.stringify(b)});return[r.status,await r.json().catch(()=>({}))]}catch{return[0,{}]}},
why=(j,code)=>SAY[j?.error||""]??(code?`처리하지 못했어요(${j?.error||code}).`:SAY[""]),
say=(p,t,note)=>{const s=p.querySelector(".said");if(s){s.textContent=t||"";s.classList.toggle("note",!!note)}},
el=(tag,cls,text)=>{const x=document.createElement(tag);if(cls)x.className=cls;if(text!=null)x.textContent=text;return x},
btn=(cls,text)=>{const b=el("button",cls,text);b.type="button";return b},
two=n=>String(n).padStart(2,"0"),
when=s=>{const d=new Date(s);return isNaN(d)?"":`${d.getMonth()+1}/${d.getDate()} ${two(d.getHours())}:${two(d.getMinutes())}`},
till=x=>x.expired?"끝난 링크":x.expires_at?`${when(x.expires_at)}까지`:"끝나지 않음",
state=x=>x.expired?"만료":x.closed_at?x.kind==="read"?"의견 닫음":"마감":"열림",
row=x=>{const li=el("li"),box=el("span","ib"),div=el("div"),acts=el("span","sacts"),form=x.kind==="form",cm=!form&&Array.isArray(x.fields),
 b=(cls,text)=>{const o=btn(cls,text);o.dataset.sid=x.id;return o},cut=b("bad scut","공유 중지");
 li.dataset.lv=x.expired?"stop":form&&x.closed_at?"warn":"ok";box.setAttribute("role","img");box.setAttribute("aria-label",x.expired?"만료":form&&x.closed_at?"마감":"열림");
 box.innerHTML='<svg class="i" aria-hidden="true"><use href="#i-link"/></svg>';
 div.append(el("b",0,(form?"받는 링크 | ":"")+(x.type?`양식 ${x.type} | `:"")+till(x)),el("small",0,`만든 때 ${when(x.created_at)}`+(x.refreshed_at?` | 다시 내보냄 ${when(x.refreshed_at)}`:"")+(x.images?` | 그림 ${x.images}장`:"")+` | ${+x.views||0}번 열림`+(form?` | ${x.received||0}줄 받음 | ${state(x)}`:(x.auto?x.stale?" | 자동 반영 실패":" | 자동 반영":x.stale?" | 노트가 바뀜":"")+(cm?` | 의견 ${x.received||0}개 받음`+(x.closed_at?" | 의견 닫음":""):""))));
 // 다시 내보내기는 읽는 링크만 한다(받는 링크는 본문 사본이 없다). 마감은 받는 링크만
 if(!x.expired){if(x.url){const c=b("scopy","링크 복사");c.dataset.url=x.url;acts.append(c)}if(!form){acts.append(b("sre","다시 내보내기"));const au=b("sauto",x.auto?"자동 반영 끄기":"자동 반영 켜기");if(x.auto)au.dataset.on=1;acts.append(au);if(cm&&!x.closed_at){const c=b("sclose","의견 닫기");c.dataset.cm=1;acts.append(c)}else acts.append(b("scm","의견 받기"))}else if(!x.closed_at)acts.append(b("sclose","마감"))}
 if(form)acts.append(b("scsv","CSV 내려받기"));
 if(x.pending)cut.dataset.pending=x.pending;acts.append(cut);li.append(box,div,acts);return li},
list=async p=>{const ul=p.querySelector(".slist");const[code,j]=await call({op:"list",item:+p.dataset.item});
 if(code!==200||!j.ok){say(p,why(j,code));return}const xs=Array.isArray(j.list)?j.list:[];ul.replaceChildren(...xs.map(row));ul.hidden=!xs.length;
 const mk=p.querySelector("button.smake");if(mk)mk.disabled=j.public===false;if(j.public===false)say(p,SAY.share_no_public)},
fld=name=>{const li=el("li"),n=el("input"),f=el("select"),o=el("input"),lb=el("label"),c=el("input"),x=btn("sfdel");
 n.type="text";n.name="fname";n.maxLength=60;n.placeholder="칸 이름";n.setAttribute("aria-label","칸 이름");n.value=name||"";
 f.name="ffmt";f.setAttribute("aria-label","칸 종류");for(const[v,t]of FMT){const op=el("option",0,t);op.value=v;f.append(op)}
 o.type="text";o.name="fopts";o.placeholder="선택지 | 쉼표로 구분";o.setAttribute("aria-label","선택지");o.hidden=true;
 c.type="checkbox";c.name="freq";lb.append(c,"필수");x.setAttribute("aria-label","칸 지우기");x.title="칸 지우기";x.innerHTML=X;li.append(n,f,lb,x,o);return li},
heads=()=>{const t=[...document.querySelectorAll(".sheet.doc table")].find(t=>!t.closest(".inbox"));
 return t?[...t.querySelectorAll("thead th")].map(h=>h.textContent.trim()).filter(Boolean).slice(0,20):[]},
kind=p=>{const form=p.querySelector("select[name=kind]")?.value==="form",ul=p.querySelector(".sflds");if(!ul)return;
 p.querySelector(".sform").hidden=!form;p.querySelector(".sread").hidden=form;const sc=p.querySelector(".scmt");if(sc)sc.hidden=form;p.querySelector("button.smake").textContent=form?"받는 링크 만들기":"링크 만들기";
 if(form&&!ul.children.length){const h=heads();ul.append(...(h.length?h:[""]).map(fld))}if(form)types(p)},
// 받을 곳 고르개에 노트·할 일 틀을 한 번 채운다. 틀을 고르면 칸 줄을 숨기고 그 틀로 받을 질문을 보인다
types=async p=>{const sel=p.querySelector("select[name=stype]");if(!sel||sel.dataset.got)return;sel.dataset.got=1;const[code,j]=await call({op:"types"});
 if(code!==200||!Array.isArray(j.list)){delete sel.dataset.got;return}for(const t of j.list){const o=el("option",0,`양식: ${t.name}`);o.value=t.name;o.dataset.q=["제목",...(t.fields||[])].join(", ");sel.append(o)}},
stype=p=>{const sel=p.querySelector("select[name=stype]"),q=p.querySelector(".stq"),on=!!sel.value;p.querySelector(".sflds").hidden=on;p.querySelector(".sfadd").hidden=on;
 q.hidden=!on;q.textContent=on?`질문: ${sel.selectedOptions[0].dataset.q}. 받은 줄은 '항목으로 넣기'를 누르면 이 양식의 항목이 돼요.`:""},
fields=p=>[...p.querySelectorAll(".sflds li")].map(li=>{const v=n=>li.querySelector(`[name=${n}]`),f={name:v("fname").value.trim(),format:v("ffmt").value};
 if(f.format==="select")f.options=[...new Set(v("fopts").value.split(",").map(s=>s.trim()).filter(Boolean))];if(v("freq").checked)f.required=true;return f}),
// 만든 링크 목록을 받은 뒤에 편다(길어도 0.3초). 먼저 펴면 줄이 나중에 들어와 아래가 한 번 더 밀린다
open=async p=>{say(p,"");kind(p);await Promise.race([list(p),new Promise(ok=>setTimeout(ok,300))]);p.hidden=false;unfold(p);p.querySelector("select")?.focus()},
make=async(p,btn)=>{const got=p.querySelector(".sgot"),days=+(p.querySelector("select[name=days]")?.value??7),form=p.querySelector("select[name=kind]")?.value==="form";
 const b={op:form?"form":"make",item:+p.dataset.item,days},ty=form&&p.querySelector("select[name=stype]")?.value;
 if(ty)b.type=ty;else if(form){b.fields=fields(p);const i=b.fields.findIndex(f=>!f.name);if(!b.fields.length||i>=0){say(p,"칸 이름을 적어 주세요.");p.querySelectorAll(".sflds [name=fname]")[i]?.focus();return}}
 // 답을 못 받고 다시 누르면 같은 열쇠로 보내 링크가 둘 생기지 않게 한다(화면 서버가 한 번만 만든다). 만들면 다음 누름은 새 열쇠
 p.rid||=hex();b.request_id=p.rid;btn.disabled=true;say(p,"만드는 중",true);const[code,j]=await call(b);
 if(code!==200||!j.ok){btn.disabled=false;say(p,why(j,code));return}
 p.rid=null;const inp=got.querySelector("input");inp.value=j.url||"";got.hidden=false;
 // 의견 칸을 골랐으면 만든 링크에 바로 켠다. 못 켰으면 링크는 남고, 목록의 「의견 받기」로 다시 켠다
 const cm=!form&&p.querySelector("input[name=cmt]")?.checked,on=cm&&(await call({op:"comments",id:+j.id}))[1].ok;btn.disabled=false; // 의견 칸까지 켠 뒤에 단추를 푼다(연타로 링크가 둘 생기지 않게)
 say(p,form?"받는 링크를 만들었어요. 복사해서 보내 주세요. 받은 줄은 본문 아래에 모여요.":on?"링크를 만들었어요. 복사해서 보내 주세요. 받은 의견은 본문 아래에 모여요.":cm?"링크는 만들었지만 의견 칸을 켜지 못했어요. 아래 목록의 '의견 받기'를 눌러 주세요.":"링크를 만들었어요. 복사해서 보내 주세요.",!cm||on);inp.focus();inp.select();list(p);if(form||on)load()},
cmt=async(p,btn)=>{btn.disabled=true;const[code,j]=await call({op:"comments",id:+btn.dataset.sid});
 if(code!==200||!j.ok){btn.disabled=false;say(p,why(j,code));return}await list(p);say(p,"의견 칸을 켰어요. 링크의 글 끝에 의견 칸이 보이고, 받은 의견은 본문 아래에 모여요.",true);load()},
sure=(btn,text)=>{if(btn.classList.contains("sure"))return true;btn.classList.add("sure");btn.textContent=text;return false},
cut=async(p,btn)=>{if(!sure(btn,btn.dataset.pending?`받은 줄 ${btn.dataset.pending}개도 지워져요. 한 번 더 누르면 공유를 중지해요`:"한 번 더 누르면 공유를 중지해요"))return;
 btn.disabled=true;const[code,j]=await call({op:"revoke",id:+btn.dataset.sid});
 if(code!==200||!j.ok){btn.disabled=false;say(p,why(j,code));return}say(p,"공유를 중지했어요. 이 링크는 더 이상 열리지 않아요.",true);list(p);load()},
// 의견 닫기(data-cm)는 다시 켤 수 있어 한 번에 닫는다
shut=async(p,btn,after)=>{if(!btn.dataset.cm&&!sure(btn,"한 번 더 누르면 마감해요"))return;
 btn.disabled=true;const[code,j]=await call({op:"close",id:+btn.dataset.sid});
 if(code!==200||!j.ok){btn.disabled=false;say(p,why(j,code));return}after()},
recopy=(p,btn)=>{const got=p.querySelector(".sgot");got.querySelector("input").value=btn.dataset.url;got.hidden=false;return copy(got.querySelector("button.ccopy"))},
auto=async(p,btn)=>{btn.disabled=true;const on=!btn.dataset.on,[code,j]=await call({op:"auto",id:+btn.dataset.sid,on});
 if(code!==200||!j.ok){btn.disabled=false;say(p,why(j,code));return}await list(p);say(p,on?"자동 반영을 켰어요. 노트를 수정하면 링크에도 바로 반영돼요.":"자동 반영을 껐어요. 링크에는 지금 글이 남아 있어요.",true)},
re=async(p,btn)=>{btn.disabled=true;const[code,j]=await call({op:"refresh",id:+btn.dataset.sid});
 if(code!==200||!j.ok){btn.disabled=false;say(p,why(j,code));return}await list(p);say(p,"다시 내보냈어요. 같은 링크에 지금 노트가 보여요.",true)},
copy=async btn=>{const inp=btn.closest(".copyrow")?.querySelector("input");if(!inp||!inp.value)return;let ok=false;
 try{await navigator.clipboard.writeText(inp.value);ok=true}catch{inp.focus();inp.select()}
 const p=btn.closest(".panel");if(p)say(p,ok?"복사했어요.":"글이 선택돼 있어요. 길게 눌러 복사해 주세요.",true)},
// 받은 줄 함. told 는 다음에 함을 그릴 때 보일 말({link, text, held})이다. 화면을 다시 읽어도 남는다
safe=v=>/^\s*[=+\-@]/.test(v)&&!/^[+-]?\d[\d.,]*$/.test(v)?"'"+v:v,
cell=v=>`"${safe(String(v??"")).replace(/"/g,'""')}"`,
kept=names=>{const t=[...document.querySelectorAll(".sheet.doc table")].find(t=>!t.closest(".inbox")&&JSON.stringify([...t.querySelectorAll("thead th")].map(h=>h.textContent.trim()))===JSON.stringify(names));
 return t?[...t.querySelectorAll("tbody tr")].map(tr=>[...tr.cells].map(c=>c.textContent.trim())):[]},
csv=(x,ids)=>{const fs=(Array.isArray(x.fields)?x.fields:[]).map(f=>f.name),pick=ids?.length?new Set(ids):null,fit=r=>fs.map((_,i)=>r[i]??""),
 old=pick||x.type?[]:kept(fs),rows=(x.rows||[]).filter(r=>!pick||pick.has(r.id)),n=old.length+rows.length;if(!n)return 0;
 const lines=[[...fs,"표에 넣음"],...old.map(r=>[...fit(r),"예"]),...rows.map(r=>[...fit(r.vals||[]),"아니오"])],a=el("a");
 a.href=URL.createObjectURL(new Blob(["\ufeff"+lines.map(r=>r.map(cell).join(",")+"\r\n").join("")],{type:"text/csv;charset=utf-8"}));
 a.download=`${(document.querySelector(".dochead h1")?.textContent.trim()||"노트").replace(/[\\/:*?"<>|\x00-\x1f]/g," ").slice(0,60)} 받은 줄.csv`;a.click();setTimeout(()=>URL.revokeObjectURL(a.href),1e4);return n},
csaid=n=>n?`${n}줄을 CSV 파일로 내려받았어요.`:"내려받을 줄이 없어요.",
down=async(p,btn)=>{const[code,j]=await call({op:"rows",item:+p.dataset.item}),x=code===200&&j.ok&&Array.isArray(j.list)&&j.list.find(x=>x.id===+btn.dataset.sid);
 if(!x){say(p,why(j,code));return}const n=csv(x);say(p,csaid(n),!!n)},
ver=id=>+(document.querySelector(`[data-id="${id}"][data-version]`)?.dataset.version||0),
picked=s=>[...s.querySelectorAll("tbody input:checked")].map(c=>+c.closest("tr").dataset.row),
mark=s=>{const n=picked(s).length,put=s.querySelector(".iput"),drop=s.querySelector(".idrop"),all=s.querySelector(".iall"),rows=s.querySelectorAll("tbody tr").length;
 if(put){const to=s.dataset.type?"항목으로":"표에";put.textContent=n?`선택한 ${n}줄 ${to} 넣기`:`모두 ${to} 넣기`}if(drop){drop.disabled=!n;drop.classList.remove("sure");drop.textContent=n?`선택한 ${n}줄 버리기`:"선택한 줄 버리기"}
 const cv=s.querySelector(".icsv");if(cv)cv.textContent=n?`선택한 ${n}줄 CSV 내려받기`:"CSV 내려받기";
 if(all){all.checked=n>0&&n===rows;all.indeterminate=n>0&&n<rows}},
sec=x=>{const s=el("section","ibx"),h=el("div","ihead"),fs=Array.isArray(x.fields)?x.fields:[],live=!x.expired&&!x.closed_at,cm=x.kind==="read";s.dataset.link=x.id;if(cm)s.dataset.cm=1;if(x.type)s.dataset.type=x.type;s.setAttribute("aria-label",cm?"받은 의견":"받은 줄");
 h.append(el("b",0,`${cm?"받은 의견":"받은 줄"} ${x.rows.length}`),el("span","m",cm?`읽는 링크 | ${till(x)} | 의견 ${x.received||0}개 받음 | ${state(x)}`:`받는 링크 | ${x.type?`양식 ${x.type} | `:""}${till(x)} | ${x.received||0}줄 받음 | ${state(x)}`));s.append(h);
 const acts=el("div","ibtn");
 if(x.rows.length){const wrap=el("div","scroll"),t=el("table"),hr=el("tr"),tb=el("tbody"),th=el("th","ck"),all=el("input","iall");
  all.type="checkbox";all.setAttribute("aria-label","모두 선택");th.append(all);hr.append(th,...fs.map(f=>el("th",0,f.name)));
  for(const r of x.rows){const tr=el("tr"),td=el("td","ck"),c=el("input");tr.dataset.row=r.id;c.type="checkbox";c.setAttribute("aria-label","이 줄 선택");td.append(c);
   tr.append(td,...fs.map((_,i)=>el("td",0,String(r.vals?.[i]??""))));tb.append(tr)}
  const head=el("thead");head.append(hr);t.append(head,tb);wrap.append(t);s.append(wrap);const d=btn("bad idrop","선택한 줄 버리기");d.disabled=true;acts.append(btn("pri iput",x.type?"모두 항목으로 넣기":"모두 표에 넣기"),d)}
 else s.append(el("p","m",cm?"아직 받은 의견이 없어요. 링크의 글 끝에서 보낸 의견이 여기에 보여요.":"아직 받은 줄이 없어요. 줄이 들어오면 여기에 보여요."));
 if(x.rows.length||!x.type&&kept(fs.map(f=>f.name)).length)acts.append(btn("icsv","CSV 내려받기"));
 if(live){const c=btn("iclose",cm?"의견 닫기":"마감");c.dataset.sid=x.id;if(cm)c.dataset.cm=1;acts.append(c)}
 const sd=el("p","said");sd.setAttribute("role","status");s.append(acts,sd);return s},
load=async()=>{const box=document.querySelector(".inbox[data-item]");if(!box)return;const t=told;told=null;const[code,j]=await call({op:"rows",item:+box.dataset.item});
 if(code!==200||!j.ok||!Array.isArray(j.list))return;const xs=j.list.filter(x=>Array.isArray(x.rows)&&(x.rows.length||!x.expired&&!x.closed_at));
 got=new Map(xs.map(x=>[x.id,x]));box.replaceChildren(...xs.map(sec));box.hidden=!xs.length;
 if(location.hash==="#inbox"&&xs.length&&!went){went=1;scrollTo(0,box.getBoundingClientRect().top+scrollY)}
 if(t){const s=box.querySelector(`.ibx[data-link="${t.link}"]`)||box.querySelector(".ibx");if(s){say(s,t.text,true);for(const id of t.held||[])s.querySelector(`tr[data-row="${id}"]`)?.classList.add("held")}
  else{const p=el("p","said note",t.text);p.setAttribute("role","status");box.replaceChildren(p);box.hidden=false}}},
again=async()=>{if(typeof reload==="function"){await reload();if(told)load()}else location.reload()},
// 틀로 받는 링크(data-type)는 노트를 고치지 않으니 판 번호를 보내지 않고, 넣은 뒤 함만 다시 그린다. 틀에 안 맞는 줄(failed)은 함에 남는다
put=async(s,btn)=>{const box=s.closest(".inbox"),rows=picked(s),ty=s.dataset.type,version=ty?0:ver(box.dataset.item);if(!ty&&!version){say(s,SAY.version_conflict);return}
 btn.disabled=true;say(s,ty?"항목으로 넣는 중":"표에 넣는 중",true);const[code,j]=await call({op:"accept",link:+s.dataset.link,...(ty?{}:{version}),...(rows.length?{rows}:{})});btn.disabled=false;
 if(code!==200||!j.ok){say(s,why(j,code));return}const held=Array.isArray(j.held)?j.held:[],n=+j.accepted||0,failed=Array.isArray(j.failed)?j.failed:[];
 if(ty){told={link:+s.dataset.link,text:[n?`${n}줄을 '${ty}' 항목으로 넣었어요.`:"",failed.length?`${failed.length}줄은 양식의 칸에 맞지 않아 넣지 못했어요. 값을 확인한 뒤 버려 주세요.`:"",held.length?`비밀번호나 키처럼 보이는 글이 있어 ${held.length}줄은 넣지 않았어요. 확인한 뒤 버려 주세요.`:""].filter(Boolean).join(" "),held:[...held.map(h=>h.id),...failed]};return load()}
 const text=(n?`${n}줄을 표에 넣었어요.`+(s.dataset.cm?" 다시 내보내면 링크의 글에도 보여요.":""):"")+(held.length?`${n?" ":""}비밀번호나 키처럼 보이는 글이 있어 ${held.length}줄은 넣지 않았어요. 확인한 뒤 버려 주세요.`:"");
 told={link:+s.dataset.link,text,held:held.map(h=>h.id)};if(n)return again();load()},
drop=async(s,btn)=>{const rows=picked(s);if(!rows.length||!sure(btn,`한 번 더 누르면 ${rows.length}줄을 버려요`))return;
 btn.disabled=true;const[code,j]=await call({op:"discard",link:+s.dataset.link,rows});
 if(code!==200||!j.ok){btn.disabled=false;say(s,why(j,code));return}told={link:+s.dataset.link,text:`${+j.discarded||0}줄을 버렸어요.`};load()};
document.addEventListener("click",e=>{const t=e.target;if(!t?.closest)return;
 const sh=t.closest("button.shr");if(sh){const d=sh.closest("details");if(d)d.open=false;const p=document.querySelector(".share");if(p)open(p);return}
 const px=t.closest("button.px");if(px){const pn=px.closest(".panel");if(pn)fold(pn,()=>{pn.hidden=true});return}
 const cp=t.closest("button.ccopy");if(cp)return copy(cp);
 const s=t.closest(".ibx");if(s){const ip=t.closest("button.iput");if(ip)return put(s,ip);const id=t.closest("button.idrop");if(id)return drop(s,id);
  const iv=t.closest("button.icsv");if(iv){const x=got.get(+s.dataset.link),n=x?csv(x,picked(s)):0;say(s,csaid(n),!!n);return}
  const ic=t.closest("button.iclose");if(ic)return shut(s,ic,()=>{told={link:+s.dataset.link,text:ic.dataset.cm?"의견 칸을 닫았어요. 받은 의견은 그대로 있어요.":"마감했어요. 이 링크로는 더 받지 않아요."};load();const sp=document.querySelector(".share");if(sp&&!sp.hidden)list(sp)});return}
 const p=t.closest(".share");if(!p)return;
 const mk=t.closest("button.smake");if(mk)return make(p,mk);
 const ag=t.closest("button.scopy");if(ag)return recopy(p,ag);
 const sr=t.closest("button.sre");if(sr)return re(p,sr);
 const sa=t.closest("button.sauto");if(sa)return auto(p,sa);
 const fa=t.closest("button.sfadd");if(fa){const ul=p.querySelector(".sflds");if(ul.children.length<20){const li=fld("");ul.append(li);li.querySelector("input").focus()}return}
 const fd=t.closest("button.sfdel");if(fd){fd.closest("li").remove();return}
 const cl=t.closest("button.sclose");if(cl)return shut(p,cl,()=>{say(p,cl.dataset.cm?"의견 칸을 닫았어요. 받은 의견은 그대로 있어요.":"마감했어요. 이 링크로는 더 받지 않아요.",true);list(p);load()});
 const cm=t.closest("button.scm");if(cm)return cmt(p,cm);
 const cv=t.closest("button.scsv");if(cv)return down(p,cv);
 const sc=t.closest("button.scut");if(sc)return cut(p,sc)});
document.addEventListener("change",e=>{const t=e.target;if(!t?.closest)return;
 const s=t.closest(".ibx");if(s){if(t.matches(".iall"))for(const c of s.querySelectorAll("tbody input[type=checkbox]"))c.checked=t.checked;return mark(s)}
 const p=t.closest(".share");if(!p)return;if(t.matches("select[name=kind]"))return kind(p);if(t.matches("select[name=stype]"))return stype(p);
 if(t.matches("select[name=ffmt]")){const o=t.closest("li").querySelector("[name=fopts]");o.hidden=t.value!=="select";if(!o.hidden)o.focus()}});
document.addEventListener("engram:reloaded",load);load()}catch{}})();
// 미연결 언급(2026-12-08): 노트 아래 접힌 "링크 없는 언급"을 열 때 /unlinked 로 읽는다. 줄마다 "연결"을 누르면 그 항목 본문에서
// 이 노트 이름을 링크 없이 적은 첫 자리를 [[이름]] 으로 바꾼다(mlink, 본 판과 다르면 막힘). 이으면 그 줄을 뺀다
(()=>{try{const SAY={"version_conflict":"그 항목이 다른 곳에서 먼저 바뀌었어요. 새로고침해서 다시 해 주세요.","no_mention":"그 항목에는 이제 링크 없이 적은 이름이 없어요. 새로고침해 주세요.","view_only":"이 기기에서는 보기만 돼요.","not_found":"그 항목이 지워졌어요. 새로고침해 주세요.","":"Engram에 연결할 수 없어요. 잠시 뒤 다시 해 주세요."},
H={"X-Engram-Edit":"1","Content-Type":"application/json"},
say=(d,t,calm)=>{const s=d.querySelector(".said");if(!s)return;s.classList.toggle("note",!!calm);s.textContent=t},
el=(tag,cls,text)=>{const x=document.createElement(tag);if(cls)x.className=cls;if(text!=null)x.textContent=text;return x},
load=async d=>{if(d.dataset.got)return;d.dataset.got="1";let j=null;
 try{const r=await fetch("/unlinked?id="+encodeURIComponent(d.dataset.id),{cache:"no-store"});if(r.ok)j=await r.json()}catch{}
 const wait=d.querySelector("ul.wait");if(wait)wait.remove();
 if(!j){d.dataset.got="";say(d,SAY[""]);return}
 const rows=Array.isArray(j.items)?j.items:[],ul=d.querySelector("ul");
 if(!rows.length){say(d,"링크 없이 이 이름을 적은 곳이 없어요",true);return}
 for(const x of rows){const li=el("li"),top=el("div","uhead"),a=el("a",null,x.title),b=el("button","ulink","연결");a.setAttribute("href",x.href);
  b.setAttribute("type","button");b.dataset.id=String(x.id);b.dataset.version=String(x.version);b.dataset.name=x.name;
  top.append(a,b);li.append(top);if(x.ctx)li.append(el("span","ctx",x.ctx));ul.append(li)}},
link=async(d,b)=>{if(b.disabled)return;b.disabled=true;let code=0,j={};
 try{const r=await fetch("/edit",{method:"POST",cache:"no-store",headers:H,body:JSON.stringify({op:"mlink",id:+b.dataset.id,version:+b.dataset.version,mention:b.dataset.name})});
  code=r.status;j=await r.json().catch(()=>({}))}catch{}
 if(code===200&&j.ok){const li=b.closest("li");if(li)li.remove();say(d,"연결했어요. 연결 목록에는 새로고침하면 보여요",true);return}
 b.disabled=false;say(d,Object.hasOwn(SAY,j.error)?SAY[j.error]:SAY[""])};
document.addEventListener("toggle",e=>{const d=e.target;if(d&&d.matches&&d.matches("details.umen")&&d.open)load(d)},true);
document.addEventListener("click",e=>{const b=e.target&&e.target.closest&&e.target.closest("button.ulink");const d=b&&b.closest("details.umen");if(d)link(d,b)})}catch{}})();
// 연결 좁히기(2026-12-21, 노트 7-1): 연결이 많아 종류별로 묶인 목록(item.rs link_rows) 위의 칸(input.lfind)에 글자를 치면 맞는 줄만 남긴다.
// 좁히는 동안은 맞는 줄이 있는 묶음만 펴서 보이고 묶음의 수를 「맞는 수/전체」로 적는다. 칸을 비우면 접고 편 것이 치기 전으로 돌아간다.
// 친 글자는 쓰던 글로 치지 않는다(defaultValue 를 같이 맞춰 1분 새로 고침과 j·k 를 막지 않는다). 화면을 갈아 끼워도 같은 주소면 다시 좁힌다.
// 칸은 이 스크립트가 html 에 lf 를 달아야 보인다(page.css). 스크립트가 꺼졌거나 이 파일을 안 싣는 화면(작업일지 한 건)에는 죽은 칸이 서지 않는다
(()=>{try{const norm=s=>s.normalize("NFC").toLowerCase(),was=new Map;let at="",v="";document.documentElement.classList.add("lf");
const run=i=>{const box=i.parentNode,t=norm(i.value.trim());let hit=0;i.defaultValue=i.value;
 if(t&&!v)for(const d of box.querySelectorAll("details.lgrp"))was.set(d.id,d.open);
 for(const d of box.querySelectorAll("details.lgrp")){const li=d.querySelectorAll(":scope>ul>li"),c=d.querySelector("summary>.m");let n=0;
  for(const x of li){const ok=!t||norm(x.textContent).includes(t);x.hidden=!ok;n+=ok}
  hit+=n;d.hidden=!n;if(c)c.textContent=t?`${n}/${li.length}`:li.length;if(t)d.open=true;else if(was.has(d.id))d.open=was.get(d.id)}
 if(!t)was.clear();const none=box.querySelector(".lnone");if(none)none.hidden=!!hit;at=location.pathname;v=t&&i.value};
document.addEventListener("input",e=>{if(e.target?.matches?.("input.lfind"))run(e.target)});
document.addEventListener("keydown",e=>{if(e.key==="Enter"&&e.target?.matches?.("input.lfind"))e.preventDefault()});
document.addEventListener("engram:reloaded",()=>{const i=document.querySelector("input.lfind");if(i&&!i.value&&v&&at===location.pathname){i.value=v;run(i)}else if(!i?.value){v="";was.clear()}})}catch{}})();
// 영역 고르는 칸(2027-01-01, pages/item.rs 의 area_panel): 「영역 추가」가 칩 줄 아래에 칸을 펴고 닫는다. 펴 둔 동안은 1분 새로 고침이 쉰다(refresh.js 의 .areas.open).
// 찾기 칸에 이름 일부를 치면 맞는 줄만 남고(띄어쓰기, 대소문자는 안 가림) 맞는 줄이 든 묶음은 펴진다. 비우면 접고 편 것이 치기 전으로 돌아간다.
// 키보드: 찾기 칸의 Enter 는 맞는 줄 가운데 안 붙은 첫 줄을 붙이고 칸을 비운다(빈 칸이면 아무것도 안 한다). 위아래 화살표는 보이는 줄 사이를 옮기고, Escape 는 닫고 「영역 추가」로 돌아간다.
// 마우스가 있는 기기에서만 펼 때 찾기 칸에 바로 들어간다(폰은 자판이 목록을 가리지 않게 목록부터 보인다). 친 글자는 쓰던 글로 치지 않는다(defaultValue)
(()=>{try{const norm=s=>s.normalize("NFC").toLowerCase().replace(/\s+/g,""),was=new WeakMap,
seen=x=>x.getClientRects().length>0&&!x.closest("details:not([open])>:not(summary)"),
lab=li=>{const b=li.querySelector("button.area");return b?b.getAttribute("aria-label")||b.textContent:""},
run=i=>{const p=i.closest(".apanel"),t=norm(i.value);let hit=0;i.defaultValue=i.value;
 for(const li of p.querySelectorAll(".alist>li")){const d=li.querySelector("details");
  if(!d){const ok=!t||norm(lab(li)).includes(t);li.hidden=!ok;hit+=ok;continue}
  let n=0;for(const x of d.querySelectorAll("li")){const ok=!t||norm(lab(x)).includes(t);x.hidden=!ok;n+=ok}
  li.hidden=!n;hit+=n;if(t){if(!was.has(d))was.set(d,d.open);d.open=true}else if(was.has(d)){d.open=was.get(d);was.delete(d)}}
 const none=p.querySelector(".anone");if(none)none.hidden=!!hit},
flip=(b,open)=>{const box=b.closest(".areas"),p=box?.querySelector(".apanel"),i=p?.querySelector("input.afind");if(!p)return;
 b.setAttribute("aria-expanded",String(open));box.classList.toggle("open",open);if(open){p.hidden=false;unfold(p)}else fold(p,()=>{p.hidden=true});
 if(!open&&i.value){i.value="";run(i)}if(open&&typeof matchMedia==="function"&&matchMedia("(hover:hover) and (pointer:fine)").matches)i.focus()},
rows=p=>[...p.querySelectorAll("input.afind,summary,button.area")].filter(seen);
document.addEventListener("click",e=>{const b=e.target?.closest?.("button.aadd");if(b)flip(b,b.getAttribute("aria-expanded")!=="true")});
document.addEventListener("input",e=>{if(e.target?.matches?.("input.afind"))run(e.target)});
// 붙잡기 단계에서 듣는다: 고치기 칸 안에서도 Enter 가 저장을, Escape 가 고치기 칸 닫기를 하지 않게 여기서 멈춘다
document.addEventListener("keydown",e=>{const p=e.target?.closest?.(".apanel");if(!p||e.isComposing||e.keyCode===229)return;const b=p.closest(".areas")?.querySelector("button.aadd");
 if(e.key==="Escape"){e.preventDefault();e.stopPropagation();if(b){flip(b,false);b.focus()}return}
 if(e.key==="Enter"&&e.target.matches("input.afind")){e.preventDefault();e.stopPropagation();
  if(!norm(e.target.value))return;const x=rows(p).find(x=>x.matches("button.area")&&x.getAttribute("aria-pressed")==="false"&&!x.disabled);if(x){x.click();e.target.value="";run(e.target)}return}
 if(e.key==="ArrowDown"||e.key==="ArrowUp"){const v=rows(p),n=v.indexOf(e.target);if(n<0)return;e.preventDefault();v[Math.max(0,Math.min(v.length-1,n+(e.key==="ArrowDown"?1:-1)))].focus()}},true)}catch{}})();
// 링크 미리보기(2026-12-08): 본문(.docbody, .md)의 /item/<번호> 링크에 마우스를 0.35초 두거나 키보드 초점이 가면 /peek 가 만든 칸을
// 링크 아래에 띄운다(넣는 HTML 은 서버가 이스케이프해 만든 조각뿐). 칸이나 링크를 떠나거나 Esc 면 닫는다. 터치 화면(hover:none)에서는
// 띄우지 않는다. 같은 항목은 이 쪽에서 한 번만 묻는다(got). 칸이 뜨기 전에 떠나면 기다리기를 바로 거둔다. 칸은 위아래 자리가 모자라도 화면 안에 묶는다
(()=>{try{if(!matchMedia("(hover:hover) and (pointer:fine)").matches)return;
const got=new Map(),WAIT=350;let box=null,on=null,wait=0,shut=0;
const target=x=>{const a=x instanceof Element?x.closest("a[href]"):null;if(!a||a.closest(".peek,textarea,[contenteditable]")||!a.closest(".docbody,.md"))return null;
 const m=/^\/item\/(\d{1,18})$/.exec(a.getAttribute("href"));return m?[a,m[1]]:null},
load=id=>{if(!got.has(id))got.set(id,fetch("/peek?id="+id,{cache:"no-store"}).then(r=>r.ok?r.json():null).catch(()=>null)
 .then(j=>{if(!j||typeof j.html!=="string"){got.delete(id);return null}return j.html}));return got.get(id)},
close=()=>{clearTimeout(wait);clearTimeout(shut);if(box){box.remove();box=null}if(on){on.removeAttribute("aria-describedby");on=null}},
place=a=>{const r=a.getBoundingClientRect(),w=box.offsetWidth,h=box.offsetHeight,vw=document.documentElement.clientWidth,vh=innerHeight;
 let y=r.bottom+6;if(y+h>vh-8&&r.top-h-6>=8)y=r.top-h-6;box.style.left=Math.max(8,Math.min(r.left,vw-w-8))+"px";box.style.top=Math.max(8,Math.min(y,vh-h-8))+"px"},
show=async(a,id)=>{const html=await load(id);if(!html||on!==a)return;if(box)box.remove();box=document.createElement("div");
 box.className="peek";box.id="peek";box.setAttribute("role","tooltip");box.innerHTML=html;document.body.append(box);a.setAttribute("aria-describedby","peek");place(a)},
start=(a,id)=>{clearTimeout(shut);if(on===a)return;close();on=a;wait=setTimeout(()=>show(a,id),WAIT)},
leave=to=>{if(to instanceof Node&&(box?.contains(to)||on?.contains(to)))return;if(!box)return close();clearTimeout(shut);shut=setTimeout(close,150)},
mine=x=>on&&(on.contains(x)||box?.contains(x));
document.addEventListener("pointerover",e=>{if(box?.contains(e.target)){clearTimeout(shut);return}const t=target(e.target);if(t)start(...t)});
document.addEventListener("pointerout",e=>{if(mine(e.target))leave(e.relatedTarget)});
document.addEventListener("focusin",e=>{if(box?.contains(e.target)){clearTimeout(shut);return}const t=target(e.target);if(t)start(...t)});
document.addEventListener("focusout",e=>{if(mine(e.target))leave(e.relatedTarget)});
document.addEventListener("keydown",e=>{if(e.key==="Escape"&&on)close()});
addEventListener("scroll",()=>{if(box&&on)place(on)},{passive:true})}catch{}})();
// 긴 노트의 절 주소(2026-12-09). 쪽으로 나뉜 항목 화면(쪽 넘김 줄 p.turn)에서 주소의 #절 이 지금 쪽에 없으면 /heads 의 「제목 id → 쪽」 표를 읽어
// 그 쪽(?part=)으로 옮겨 간다. 다른 노트에서 온 링크(/item/번호#절)와 같은 노트 안 목차 링크(#절) 둘 다다. 0 은 이어 붙여 보이는 노트라 쪽 없이 연다.
// 표에 없는 절(정말 없는 절)은 그대로 둔다. 제목 앞 이모지는 id 에서 빠졌다(2026-12-09, mdhtml heading_id·lead_emoji 와 같은 범위):
// 이모지가 붙은 옛 주소(#🧼-개인-위생)는 앞 이모지를 떼고 찾는다.
// ponytail: 뗀 id 가 화면 id(undo 등, mdhtml PAGE_IDS)와 같아 제목 id 가 -2 로 붙은 경우는 모른다(옛 주소가 제목으로 안 감, 지금 데이터 0건).
// 고치려면 뗀 id 로 찾은 것이 제목(h1~h6)이 아닐 때 id+"-2" 를 찾는다.
(()=>{if(!/^\/item\/[0-9]{1,18}$/.test(location.pathname))return;
const want=()=>{try{return decodeURIComponent(location.hash.slice(1))}catch{return""}},
e="[\\u{1F000}-\\u{1FAFF}\\u{2300}-\\u{23FF}\\u{2600}-\\u{2775}\\u{2794}-\\u{27BF}\\u{2B00}-\\u{2BFF}\\u{FE0E}\\u{FE0F}\\u{200D}\\u{20E3}\\u{E0020}-\\u{E007F}]",lead=new RegExp("^"+e+"(?:"+e+"|-)*","u"),
hop=()=>{const raw=want(),m=location.pathname.match(/^\/item\/([0-9]{1,18})$/);if(!m||!raw||document.getElementById(raw))return;
const id=raw.replace(lead,"")||raw,hash=id===raw?location.hash:"#"+encodeURIComponent(id);
if(id!==raw&&document.getElementById(id))return location.replace(hash);
if(!document.querySelector("p.turn"))return;
fetch("/heads?id="+m[1],{cache:"no-store"}).then(r=>r.ok?r.json():null).then(d=>{const p=d?.pages?.[id];if(!Number.isInteger(p)||want()!==raw)return;
const to=m[0]+(p?"?part="+p:"")+hash;if(to!==location.pathname+location.search+location.hash)location.replace(to)}).catch(()=>{})};
hop();addEventListener("hashchange",hop)})();
// 틀 화면(/types): form.tact 하나가 동작 하나다. /types/act 로 보내고(주인 기기만, 서버가 막는다) 되면 화면을 다시 읽는다
(()=>{try{const SAY={"bad_request":"이름을 확인해 주세요. 비었거나, 너무 길거나, 이미 있는 이름이에요.","version_conflict":"다른 곳에서 먼저 바뀌었어요. 새로고침한 뒤 다시 해 주세요.","invalid_type":"이 양식은 그렇게 바꿀 수 없어요.","invalid_props":"이 양식을 쓰는 항목과 맞지 않아 바꾸지 않았어요. 필수 칸은 쓰는 항목이 없을 때만 추가할 수 있어요.","type_in_use":"이 양식을 쓰는 항목과 맞지 않아 바꾸지 않았어요.","view_only":"이 기기에서는 보기만 돼요.","api_timeout":"응답이 늦어요. 새로고침해 주세요."},
FIELD={"body":"본문 양식은 4만 자까지예요.","options":"선택 종류는 선택지를 하나 이상 적고, 다른 종류는 선택지를 비워 주세요.","option":"이미 있는 선택지이거나 추가할 수 없는 칸이에요."},
H={"X-Engram-Edit":"1","Content-Type":"application/json"};
document.addEventListener("submit",async e=>{const f=e.target;if(!f?.matches?.("form.tact"))return;e.preventDefault();if(f.busy)return;f.busy=1;
 const d=f.dataset,b={op:d.op},s=f.querySelector(".said");if(d.type){b.type=d.type;b.version=+d.version}if(d.prop)b.prop=d.prop;
 for(const x of f.querySelectorAll("[name]")){if(x.type==="checkbox"){if(x.checked)b[x.name]=true}else if(x.name==="options"){const o=x.value.split(",").map(v=>v.trim()).filter(Boolean);if(o.length)b.options=o}else b[x.name]=x.value.trim()}
 let c=0,j={};try{const r=await fetch("/types/act",{method:"POST",cache:"no-store",headers:H,body:JSON.stringify(b)});c=r.status;j=await r.json().catch(()=>({}))}catch{}
 f.busy=0;if(c===200&&j.ok){location.reload();return}
 if(s){s.textContent=(j.error==="bad_request"&&FIELD[j.field])||SAY[j.error]||"저장하지 못했어요. 잠시 뒤에 다시 해 주세요.";scrollBy(0,s.getBoundingClientRect().top-innerHeight/2)}})}catch{}})();
// 기억 화면(/memory, 2026-12-19): 수락은 태그에서 확인필요만 떼는 노트 고치기(iset), 버리기는 휴지통(drop)이다. 판 번호는 줄(data-version)에 있다.
// 「이 기억 대체하며 수락」은 대체 연결(supersede: 제안 → 옛 기억)을 먼저 남기고 수락한다. 연결만 남고 수락이 실패해도 옛 기억은 그대로 나간다(확인된 기억의 연결만 가린다).
// 「모두 고르기」는 하나씩 볼 제안(data-solo: 봇이 짐작했거나 지시처럼 보이는 글)을 건드리지 않는다. 직접 고른 것은 그대로 수락된다.
// 「고른 것 수락」은 고른 제안을 하나씩 같은 길로 보낸다. 다른 곳에서 먼저 바뀐 줄은 건너뛰고 수를 알린다. 끝나면 화면을 다시 읽는다
(()=>{try{const H={"X-Engram-Edit":"1","Content-Type":"application/json"},TRIAGE="확인필요",
SAY={view_only:"이 기기에서는 보기만 돼요.",edit_off:"수정 기능이 꺼져 있어요.",not_found:"그 기억이 지워졌어요. 새로고침해 주세요.",api_timeout:"서버가 늦어요. 잠시 뒤에 다시 해 주세요.","":"저장하지 못했어요. 잠시 뒤에 다시 해 주세요."},
post=async b=>{try{const r=await fetch("/edit",{method:"POST",cache:"no-store",headers:H,body:JSON.stringify(b)});return[r.status,await r.json().catch(()=>({}))]}catch{return[0,{}]}},
said=(box,t,calm)=>{const s=box?.querySelector(".said");if(s){s.textContent=t;s.classList.toggle("note",!!calm)}},
why=(c,j)=>SAY[c===504?"api_timeout":j.error??""]??SAY[""],
again=async()=>typeof reload==="function"?reload():location.reload(),
accept=async li=>{const tags=JSON.parse(li.dataset.tags||"[]").filter(t=>t!==TRIAGE);return post({op:"iset",id:+li.dataset.id,version:+li.dataset.version,tag_list:tags})},
many=async(box,rows)=>{if(box.busy)return;if(!rows.length)return said(box,"수락할 제안을 먼저 선택해 주세요.");box.busy=1;box.setAttribute("aria-busy","true");let n=0,skip=0,stop=null;
 for(const li of rows){const[c,j]=await accept(li);if(c===200)n++;else if(j.error==="version_conflict")skip++;else{stop=why(c,j);break}}
 box.busy=0;box.setAttribute("aria-busy","false");const t=[n&&`${n}개를 수락했어요.`,skip&&`${skip}개는 다른 곳에서 먼저 바뀌어 건너뛰었어요.`,stop].filter(Boolean).join(" ");
 if(n)await again();said(document.querySelector(".mem .mbulk")||document.querySelector(".mem .mtools")||box,t,!skip&&!stop)},
copy=async b=>{const t=document.querySelector(".mcopy textarea"),box=b.closest(".mtools");if(!t)return;let ok=false;
 try{await navigator.clipboard.writeText(t.value);ok=true}catch{const d=t.closest("details");if(d)d.open=true;t.focus();t.select();try{ok=document.execCommand("copy")}catch{}}
 said(box,ok?"복사했어요. 봇 대화 첫머리나 Gem 지시문에 붙여 넣어요.":"글을 선택해 두었어요. 길게 눌러 복사해 주세요.",ok)};
document.addEventListener("click",async e=>{const b=e.target.closest?.("button");if(!b||!b.closest(".mem"))return;const li=b.closest("li.mem");
 if(b.matches(".mcp"))return copy(b);
 if(b.matches(".mall")){const ps=[...document.querySelectorAll(".mem li.prop:not([data-solo]) input.mpick")],on=ps.some(x=>!x.checked);ps.forEach(x=>x.checked=on);return}
 if(b.matches(".maccs"))return many(b.closest(".mbulk"),[...document.querySelectorAll(".mem li.prop input.mpick:checked")].map(x=>x.closest("li")));
 if(!li||b.disabled)return;b.disabled=true;const box=b.closest(".macts,.msups"),keep=b.matches(".macc,.msup");
 let[c,j]=b.matches(".msup")?await post({op:"supersede",from:+li.dataset.id,to:+b.dataset.to}):[200,{}];
 if(c===200)[c,j]=keep?await accept(li):await post({op:"drop",id:+li.dataset.id,version:+li.dataset.version});
 if(c===200){await ended(li,b,!keep);return again()}b.disabled=false;said(box,j.error==="version_conflict"?"다른 곳에서 먼저 바뀌었어요. 새로고침해 주세요.":why(c,j))})}catch{}})();
