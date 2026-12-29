// 원고 화면(/write). 서랍(차례, 정보·자료·AI 패널), 스냅샷 칸(지금 글 저장, 좁은 창에서 줄 아래로 펼치기, 비교 화면의 되돌리기), 자료 칸(시트 펼치기, 이 글에 잇기·끊기, 자료집 잇기·만들기), 카드 끌어 차례 바꾸기와 장 안으로 넣기(띠 사이로도 끈다), 「옮기기」 창(나무를 읽은 화면은 wlist.js), 새 글, 제안 올리기, 제안 비교(고른 조각 넣기, 거절), 지적(문장 찾아 선택, 고침·넘김), 쓰는 동안 글자 수.
// 본문과 정보 칸 고치기는 edit.js 의 칸(form.iedit, op 는 ms-set)이 한다. q, all, reload 는 refresh.js 의 것이다.
(()=>{const SAY={view_only:"이 기기에서는 보기만 돼요.",no_worker:"맡은 AI가 없어요. AI 담당에서 정해 주세요.",too_many:"기다리는 일이 많아요. 끝난 뒤 다시 해 주세요.",not_owner:"주인 기기에서만 맡길 수 있어요.",version_conflict:"다른 곳에서 먼저 바뀌었어요. 새로 불러왔으니 확인하고 다시 해 주세요.",secret:"비밀번호나 API 키처럼 보이는 내용이라 저장하지 않았어요.",
bad_request:"글이 비었거나 너무 길어요. 수정해서 다시 해 주세요.",not_a_note:"원고 글이 아니에요. 새로 고침해서 확인해 주세요.",not_found:"그 글이 지워졌어요. 새로 고침해서 확인해 주세요.",
proposal_same:"지금 글과 같아서 제안할 것이 없어요.",
stale:"글이 그사이 바뀌어서 반영하지 않았어요. 본문은 그대로예요.",
invalid_change:"선택한 곳을 반영해도 지금 글과 같아요.",
link_cycle:"자기 하위로는 옮길 수 없어요.",
invalid_props:"양식 '원고 글'에 없는 칸이나 값이에요. 회차를 쓰려면 양식에 회차 칸을 먼저 추가해야 해요.",
nowhere:"옮길 곳이 없어요. 장을 먼저 만들어 주세요.",
invalid_link:"연결할 수 없는 글이에요. 새로 고침해서 확인해 주세요.",
invalid_type:"양식 '자료집'을 준비하지 못했어요. 새로 고침해서 다시 해 주세요.",
lost:"본문에서 그 문장을 찾지 못했어요. 글이 바뀌었을 수 있어요.",
linked_not:"자료집은 만들었지만 연결하지 못했어요. '자료집 연결'에서 선택해서 연결해 주세요.",
source_key_reused:"앞서 보낸 내용이 이미 저장됐을 수 있어 다시 저장하지 않았어요. 확인한 뒤 다시 보내면 새로 저장해요.","":"하지 못했어요. 잠시 뒤 다시 해 주세요."},
call=async b=>{try{const r=await fetch("/edit",{method:"POST",cache:"no-store",body:JSON.stringify(b),headers:{"X-Engram-Edit":"1","Content-Type":"application/json"}});return[r.status,await r.json().catch(()=>({}))]}catch{return[0,{}]}},
say=(box,k)=>{const s=box&&q(box,".said");if(s)s.textContent=k==null?"":SAY[k]??SAY[""]},
hex=()=>Array.from(crypto.getRandomValues(new Uint8Array(16)),b=>b.toString(16).padStart(2,"0")).join(""),
// 서랍은 body 에 적어 둔다. 1분 새로 고침이 main 을 갈아 끼워도 열린 채로 남는다. 가림막(.write::before)을 누르면 닫는다.
// 열면 초점이 서랍 머리로 들어가고, 닫으면 연 단추로 돌아간다
PANE={bind:".wbind",ai:".wai",lib:".wlib",info:".winfo",snap:".wsnap",ref:".wref"},
// 누른 직후에만 body 에 data-wmove 를 잠깐 붙인다. CSS 가 그동안만 옅게 나타나는 움직임을 준다(write.css)
moved=k=>{const b=document.body;b.dataset.wmove=k;clearTimeout(moved.t);moved.t=setTimeout(()=>delete b.dataset.wmove,400)},
drawer=k=>{const b=document.body,was=b.dataset.wopen;if(k){b.dataset.wopen=k;q(document,PANE[k]+" .wclose")?.focus({preventScroll:true})}else{delete b.dataset.wopen;if(was)q(document,`.wbar button[data-wopen="${was}"]`)?.focus({preventScroll:true})}},
// 그 글의 가장 새 판. 칸을 저장하면 form.iedit 의 판이 먼저 오른다
waiting=()=>{const o=[];try{for(let i=0;i<localStorage.length;i++){const k=localStorage.key(i);if(!k?.startsWith("engram:draft:out:"))continue;const d=JSON.parse(localStorage.getItem(k)??"null");if(d?.b?.op==="ms-add"&&d.k?.startsWith(location.pathname+"|"))o.push(d.b)}}catch{}return o},
version=id=>Math.max(...all(`[data-version]`).filter(x=>!x.dataset.id||x.dataset.id===String(id)).map(x=>+x.dataset.version||0)),
add=async f=>{const t=q(f,"[name=title]"),v=t.value.trim();if(!v||f.busy)return;f.busy=1;f.rid||=hex();say(f);
// 새 회차의 번호는 화면에 보이는 회차(차례, 카드) 가운데 가장 큰 번호의 다음이다. 틀리면 정보 칸에서 고친다
// 연결을 기다리는 새 회차(edit.js 의 보낼 목록)의 번호도 센다. 끊긴 동안 둘을 더해도 번호가 겹치지 않는다
const syn=q(f,"[name=synopsis]").value.trim(),role=q(f,"[name=role]").value,ep=role==="episode"&&String(Math.max(0,...all("[data-ep]").map(x=>+x.dataset.ep||0),...waiting().map(x=>+x.episode_no||0))+1),
body={op:"ms-add",request_id:f.rid,parent:+f.dataset.parent,title:v,role,...(syn&&{synopsis:syn}),...(ep&&{episode_no:ep})},[c,b]=await call(body);f.busy=0;
// 맥에 닿지 않으면 edit.js 가 보낼 목록에 두고 연결되면 같은 request_id 로 보낸다
const out={f,b:body,v,vals:{title:v,synopsis:syn,role}};if(!c&&(document.dispatchEvent(new CustomEvent("engram:out",{detail:out})),out.took))return;
if(c!==200){if(b.error==="source_key_reused")f.rid=null;return say(f,b.error??"")}f.rid=null;f.reset();const at=f.dataset.parent;await reload();q(document,`form.wadd[data-parent="${at}"] [name=title]`)?.focus()},
// 빈 원고의 「첫 장면 쓰기」: 장 「1장」과 그 안의 장면 「첫 장면」을 만들고 그 장면의 본문으로 간다. 장만 만들고 멈추면 새로 고친 화면에 장이 남는다
first=async b=>{const box=b.closest(".wfirst");if(box.busy)return;box.busy=1;b.disabled=true;say(box);
const add=async(parent,title,role)=>{const[c,r]=await call({op:"ms-add",request_id:hex(),parent,title,role});return c===200&&r.item?.id?r.item.id:(say(box,r.error??""),null)};
const ch=await add(+box.dataset.root,"1장","chapter"),sc=ch&&await add(ch,"첫 장면","scene");
if(sc){location.href=`/write/${box.dataset.root}?at=${sc}&view=text`;return}box.busy=0;b.disabled=false;if(ch)await reload()},
propose=async f=>{const t=q(f,"[name=text]"),v=t.value.trim();if(!v||f.busy)return;f.busy=1;say(f);const memo=q(f,"[name=note]").value.trim(),id=+f.dataset.id;
const[c,b]=await call({op:"ms-propose",id,version:version(id),text:v,field:f.dataset.field,note:[f.dataset.job,memo].filter(Boolean).join(" | ")});f.busy=0;
if(c!==200){if(b.error==="version_conflict")reload();return say(f,b.error==="invalid_change"?"proposal_same":b.error??"")}f.reset();await reload()},
job=b=>{const a=b.closest(".wai");for(const x of a.querySelectorAll("[data-ai]"))x.matches("button")?x.setAttribute("aria-pressed",String(x===b)):x.hidden=x.dataset.ai!==b.dataset.ai;
const f=q(a,"form.wprop"),fl=b.dataset.field==="flag";q(a,"details.wup").hidden=fl;if(fl)return;f.dataset.field=b.dataset.field;f.dataset.job=b.textContent;q(f,"[name=text]").placeholder=b.dataset.field==="synopsis"?"봇이 준 줄거리를 붙여 넣어요":"봇이 준 글 전체를 붙여 넣어요"},
// 지적(073). 문장을 누르면 본문 칸을 열어 그 문장을 선택하고 보이는 곳으로 옮긴다(좁은 창은 서랍을 닫는다). 그사이 본문에서 사라졌으면 알린다.
// 자리는 같은 모양의 숨은 상자에 앞 글을 넣어 잰다. 「고침」「넘김」「다시 열기」는 표시만 바꾼다(ms-finding). 본문은 사람이 직접 고친다
spot=async b=>{const box=b.closest(".wfinds"),t=q(document,"form.iedit.doc textarea[name=body]");say(box);if(!t)return say(box,"lost");if(document.body.dataset.wopen)drawer("");
if(t.hidden)t.previousElementSibling.click();for(let i=0;t.hidden&&i<40;i++)await new Promise(r=>setTimeout(r,25));const s=b.dataset.quote,o=t.value.indexOf(s);if(t.hidden||o<0)return say(box,"lost");
t.focus({preventScroll:true});t.setSelectionRange(o,o+s.length);const d=document.createElement("div"),m=document.createElement("span"),cs=getComputedStyle(t);
for(const k of["boxSizing","width","paddingTop","paddingRight","paddingBottom","paddingLeft","borderTopWidth","borderRightWidth","borderBottomWidth","borderLeftWidth","borderStyle","fontFamily","fontSize","fontWeight","lineHeight","letterSpacing","wordSpacing","tabSize","overflowWrap","wordBreak"])d.style[k]=cs[k];
Object.assign(d.style,{position:"absolute",visibility:"hidden",top:"0",left:"-9999px",whiteSpace:"pre-wrap"});d.textContent=t.value.slice(0,o);m.textContent="\u200b";d.append(m);document.body.append(d);const y=m.offsetTop;d.remove();
t.scrollTop=Math.max(0,y-t.clientHeight/3);const top=t.getBoundingClientRect().top+y-t.scrollTop;if(top<innerHeight*.15||top>innerHeight*.7)scrollBy(0,top-innerHeight/3)},
fmark=async b=>{const box=b.closest(".wfinds");if(box.busy)return;box.busy=1;say(box);const[c,r]=await call({op:"ms-finding",id:+box.dataset.id,finding:+b.closest(".wfind").dataset.finding,mark:b.dataset.fmark});box.busy=0;
if(c!==200)return say(box,r.error??"");await reload()},
// 「맡기기」: /ai 에서 정한 원고 담당에게 이 글의 고른 일(다듬기·이어 쓰기·장면 요약·일관성 검사)을 맡긴다. 맥의 engram-agent jobs 가 집어 제안이나 지적으로 올린다
arun=async b=>{const box=b.closest(".wrun");if(box.busy)return;box.busy=1;b.disabled=true;say(box);const k=q(box,"select.wrunk")?.value;const[c,r]=await call({op:"aijob",scene:+box.dataset.scene,...(k&&{job:k})});box.busy=0;
if(c!==200){b.disabled=false;return say(box,r.error??"")}await reload()},
// 맡긴 일이 기다리거나 도는 동안(단추가 꺼진 동안) 10초마다 제안·지적과 「맡기기」 칸만 새로 받는다. 쓰는 중이면 1분 새로 고침이 쉬어서, 이게 없으면 화면이 그대로 멈춰 보인다
live=async()=>{if(document.hidden||!q(document,".wrunb[disabled]"))return;const d=await page().catch(()=>null);if(!d)return;for(const s of[".wlive",".wprops",".wproph"]){const n=q(d,s),o=q(document,s);if(n&&o)o.replaceWith(n)}},
copy=async b=>{const p=q(b.closest(".wask"),"pre:not([hidden])");try{await navigator.clipboard.writeText(p.textContent);b.innerHTML='<svg class="i" aria-hidden="true"><use href="#i-check"/></svg>'}catch{getSelection().selectAllChildren(p);b.textContent="선택해 두었어요"}setTimeout(()=>b.innerHTML='<svg class="i" aria-hidden="true"><use href="#i-copy"/></svg>',2000)},
// 쓰는 동안의 글자 수. 공백 포함은 줄바꿈만 빼고, 공백 빼고는 빈 글자를 모두 뺀다(manuscript.chars_sp, chars 와 같은 셈). 새로 읽으면 DB 가 센 값이 온다
size=s=>[...s].length.toLocaleString("en-US"),
tick=t=>{const f=t.closest("form"),sp=q(f,".wsp");if(!sp)return;const v=t.value,n=v.replace(/[\n\r]/g,"");sp.textContent=size(n);const ns=q(f,".wns");if(ns)ns.textContent=size(v.replace(/\s/g,""));
const m=q(f,".wprog");if(m){m.value=[...n].length;m.classList.toggle("full",m.value>=m.max)}
// 오늘 쓴 양(072). data-off 는 (이 글이 오늘 쓴 양 − 읽을 때의 글자 수), data-rest 는 다른 글이 오늘 쓴 양이다
const wd=q(f,".wday");if(wd){const d=[...n].length+ +wd.dataset.off;wd.textContent=(d>0?"+":"")+d.toLocaleString("en-US");const wa=q(f,".wdall");if(wa)wa.textContent=Math.max(0,+wa.dataset.rest+d).toLocaleString("en-US")}},
// 비교 화면. 「넣기」는 고른 조각 번호만 보낸다(ms-accept). API 가 스냅샷을 먼저 남기고 넣는다. 본문을 바로 덮는 길은 없다.
// 판이 다르거나 이미 닫힌 제안이면 아무것도 넣지 않고 새로 읽는다(서버가 지금 글과 까닭을 다시 그린다). 고르는 동안은 .comparing 이라 1분 새로 고침이 쉰다
picks=s=>[...s.querySelectorAll("input[data-n]")],
tally=()=>{const s=q(document,".wcmp"),b=s&&q(s,"button.cin");if(!b)return;const a=picks(s),n=a.filter(x=>x.checked).length;b.disabled=!n;b.textContent=n===a.length?"모두 반영":n?`선택한 ${n}곳 반영`:"반영할 곳을 선택해 주세요"},
decide=async(b,op)=>{const s=b.closest(".wcmp");if(s.busy)return;s.busy=1;say(s);const id=+s.dataset.id,
[c,r]=await call({op,id,proposal:+s.dataset.proposal,...(op==="ms-accept"&&{version:version(id),pieces:picks(s).filter(x=>x.checked).map(x=>+x.dataset.n)})});
if(c===200)return location.replace(s.dataset.back);s.busy=0;if(r.error!=="version_conflict"&&r.error!=="proposal_closed")return say(s,r.error??"");
await reload();say(q(document,".wcmp"),r.error==="version_conflict"?"stale":null)},
// 스냅샷. 「지금 글 저장」은 본문을 두고 스냅샷만 남긴다(ms-snap). 「되돌리기」는 API 가 지금 글을 스냅샷으로 먼저 남기고 본문을 바꾼다(ms-restore).
// 그사이 글이 바뀌었으면 아무것도 바꾸지 않고 새로 읽어 지금 글과 다시 비교해 보인다.
// 좁은 창(1199px 이하)은 본문 아래 「스냅샷」 단추가 그 줄 아래로 목록을 펼친다. 펼친 것은 body 에 적어 1분 새로 고침 뒤에도 남는다
// 누름 한 번에 열쇠 하나(request_id). 답을 못 받아 다시 누르면 같은 열쇠라 화면 서버가 스냅샷을 하나만 만든다. 이름을 바꾸면 새 열쇠다
snap=async f=>{if(f.busy)return;f.busy=1;say(f);const v=q(f,"[name=note]").value.trim();if(f.rv!==v)f.rid=null;f.rv=v;f.rid??=hex();
const[c,b]=await call({op:"ms-snap",id:+f.dataset.id,request_id:f.rid,...(v&&{note:v})});f.busy=0;if(c!==200)return say(f,b.error??"");f.rid=null;f.reset();await reload()},
restore=async b=>{const s=b.closest(".wcmp");if(s.busy)return;s.busy=1;say(s);const id=+s.dataset.id,[c,r]=await call({op:"ms-restore",id,version:version(id),snapshot:+s.dataset.snapshot});
if(c===200)return location.replace(s.dataset.back);s.busy=0;if(r.error!=="version_conflict")return say(s,r.error??"");await reload();say(q(document,".wcmp"),"version_conflict")},
// 스냅샷 이름 바꾸기. 연필을 누르면 그 줄 아래에 칸이 펴지고(다시 누르면 닫힌다) 저장하면 이름만 바뀐다(ms-snap-name, 비우면 이름 없는 스냅샷).
// 「이름 있는 것만」은 기기에 남는다. 비교 대상을 바꾸면 그 주소로 간다(지금 글이면 with 가 없다)
ren=b=>{const li=b.closest("li"),old=q(li,"form.wsrenf");if(old)return old.remove();const mk=(t,o)=>Object.assign(document.createElement(t),o),f=mk("form",{className:"wsrenf fields"}),
i=mk("input",{type:"text",name:"label",maxLength:200,value:b.dataset.label,placeholder:"이름"}),p=mk("p",{className:"said"});f.dataset.snapshot=b.dataset.snapshot;
i.setAttribute("aria-label","스냅샷 이름");p.setAttribute("role","status");f.append(i,mk("button",{type:"submit",textContent:"저장"}),p);li.append(f);i.focus();i.select()},
rename=async f=>{if(f.busy)return;f.busy=1;say(f);const v=q(f,"[name=label]").value.trim(),[c,b]=await call({op:"ms-snap-name",id:+f.closest(".wsnap").dataset.id,snapshot:+f.dataset.snapshot,...(v&&{note:v})});
f.busy=0;if(c!==200)return say(f,b.error??"");f.remove();await reload()},
named=on=>{try{if(on==null)on=localStorage.getItem("wnamed")==="1";else localStorage.setItem("wnamed",on?"1":"0")}catch{}for(const x of all(".wnamed input"))x.checked=!!on},
unfold=(on,k="snap")=>{const b=document.body,d="w"+k;if(on!=null){if(on)b.dataset[d]="1";else delete b.dataset[d]}for(const x of all(`button.w${k}t`))x.setAttribute("aria-expanded",String(d in b.dataset));if(on)q(document,PANE[k])?.scrollIntoView({block:"nearest"})},
// 참조 칸. 고른 글(주소의 ref)은 다른 글로 가도 남는다: 원고 화면 안의 링크를 누를 때 ref 가 없으면 실어 준다(참조 칸 안의 링크는 제 ref 를 가진다).
// 「글 고르기」의 찾기 칸은 제목에 그 말이 든 줄만 남긴다
carry=a=>{const r=new URLSearchParams(location.search).get("ref");if(!r||a.closest(".wref")||a.hasAttribute("download"))return;const u=new URL(a.href,location.href);
if(u.origin!==location.origin||u.pathname!==location.pathname||u.searchParams.has("ref")||u.searchParams.get("view")==="list"||u.searchParams.get("view")==="read"||!u.searchParams.has("at"))return;u.searchParams.set("ref",r);a.href=u.pathname+u.search},
sift=i=>{const t=i.value.trim().toLowerCase();for(const li of i.closest("details").querySelectorAll("li"))li.hidden=!!t&&!li.textContent.toLowerCase().includes(t)},
// 차례 저장. 끈 카드의 다음 카드 앞에 둔다(없으면 맨 뒤). 형제 번호가 다 차면 API 가 알아서 다시 매긴다
place=async li=>{const ul=li.parentNode,next=li.nextElementSibling,[c,b]=await call({op:"ms-move",id:+li.dataset.ms,parent:+ul.dataset.parent,...(next?.dataset.ms&&{before:+next.dataset.ms})});
await reload();if(c!==200)say(q(document,"form.wadd"),b.error??"")},
// 다른 그릇 안으로. 장 카드 위에 끌어 놓았을 때다. 그 그릇의 맨 뒤에 넣는다
tuck=async(li,to)=>{const[c,b]=await call({op:"ms-move",id:+li.dataset.ms,parent:+to.dataset.ms});await reload();if(c!==200)say(q(document,"form.wadd"),b.error??"")},
// 「옮기기」 창. 끌기가 어려운 폰과 아이패드, 키보드의 길이다. 옮길 글 자신과 그 아래(data-path 에 그 글이 든 곳), 지금 든 곳은 고를 수 없다. 처음에는 원고 맨 위보다 장·폴더가 골라져 있다.
// 열려 있는 동안은 dialog[open] 이라 1분 새로 고침이 쉰다(refresh.js 의 busy)
// 원고 나무를 읽은 화면의 창(.wfind, 옮길 곳 찾기와 여러 개 옮기기)은 wlist.js 가 맡는다. 아래는 그 읽기가 없는 API 에서 쓰는 예전 창이다
mvopen=b=>{const d=q(document,"dialog.wmove");if(!d)return;const id=b.dataset.ms,s=q(d,"select"),t=q(b.closest(".wcard")||document,b.closest(".wcard")?"b":".dochead h1")?.textContent;
if(d.matches(".wfind"))return wlMove.open([id],b.dataset.parent,t);d.dataset.id=id;say(d);q(d,"h2").textContent=t?`'${t}' 옮기기`:"옮기기";for(const o of s.options)o.disabled=o.value===b.dataset.parent||o.dataset.path.split(" ").includes(id);
const ok=[...s.options].filter(o=>!o.disabled),to=ok.find(o=>o.index)||ok[0];if(to)s.value=to.value;else say(d,"nowhere");q(d,"[type=submit]").disabled=!to;d.showModal()},
// 오른쪽 패널에서 정보·자료·AI 가운데 무엇을 볼지는 body 에 적고 기기에 남긴다(1분 새로 고침과 다른 글로 가도 그대로다). 이 화면에 없는 칸이면 AI 를 보인다
side=k=>{if(k&&k!==(document.body.dataset.wside||"ai"))moved("tab");try{k?localStorage.setItem("wside",k):k=localStorage.getItem("wside")}catch{}k=(k==="lib"||k==="info"||k==="snap"||k==="ref")&&q(document,PANE[k])?k:"ai";const b=document.body;if(k!=="ai")b.dataset.wside=k;else delete b.dataset.wside;
for(const x of all("button[data-wside]"))x.setAttribute("aria-pressed",String(x.dataset.wside===k))},
// 「잇기」는 지금 연 글에서 시트로(ms-link, 종류는 시트의 역할이 정한다), 「끊기」와 「이 원고에서 떼기」는 그 연결을 지운다(unlink). 시트와 자료집은 그대로다
tie=async b=>{const a=b.closest(".wlib");if(a.busy)return;a.busy=1;say(a);const[c,r]=await call(b.dataset.cut?{op:"unlink",link:+b.dataset.cut}:{op:"ms-link",from:+a.dataset.at,to:+b.dataset.tie,kind:b.dataset.as});a.busy=0;
if(c!==200)return say(a,r.error??"");await reload()},
// 자료집을 이 원고에 잇는다(원고 → 자료집 bookmark). 새 자료집은 틀 「자료집」의 프로젝트로 만든 뒤 잇는다
join=async(f,to)=>{const[c,r]=await call({op:"ms-link",from:+f.closest(".wlib").dataset.root,to:+to,kind:"bookmark"});if(c!==200)return r.error??"";f.reset();await reload();return null},
joinlib=async f=>{const v=q(f,"select").value;if(!v||f.busy)return;f.busy=1;say(f);const bad=await join(f,v);f.busy=0;if(bad!=null)say(f,bad)},
newlib=async f=>{const v=q(f,"[name=pname]").value.trim();if(!v||f.busy)return;f.busy=1;f.rid||=hex();say(f);const[c,b]=await call({op:"pnew",request_id:f.rid,pname:v,subkind:"project",type:"자료집"});
if(c!==200){f.busy=0;if(b.error==="source_key_reused")f.rid=null;return say(f,b.error??"")}f.rid=null;const bad=await join(f,b.item.id);f.busy=0;if(bad!=null){say(f,"linked_not");await reload()}},
// 시트를 펼치면 그 본문만 읽어 온다(이 화면 주소에 sheet 를 붙이면 서버가 그 칸을 채워 그린다). 새로 고침 뒤에도 펼쳐 둔 시트는 다시 채운다
peek=async d=>{const id=d.id;if(!d.open||q(d,".wshb").childNodes.length||d.busy)return;d.busy=1;let got=null;
try{const u=new URL(location.href);u.searchParams.set("sheet",d.dataset.sheet);const r=await fetch(u,{cache:"no-store"});got=r.ok&&new DOMParser().parseFromString(await r.text(),"text/html").getElementById(id)?.querySelector(".wshb")}catch{}
d.busy=0;const box=document.getElementById(id)?.querySelector(".wshb");if(!box||box.childNodes.length)return;if(got?.childNodes.length)box.replaceChildren(...[...got.childNodes].map(n=>document.importNode(n,true)));else box.textContent="불러오지 못했어요. 접었다 펴면 다시 불러와요."},
mvgo=async d=>{if(d.matches(".wfind"))return wlMove.go(d);if(d.busy)return;d.busy=1;say(d);const[c,b]=await call({op:"ms-move",id:+d.dataset.id,parent:+q(d,"select").value});d.busy=0;if(c!==200)return say(d,b.error??"");d.close();await reload()};
// 끌기. 마우스는 카드 어디서나(6px 넘게 움직이면), 손가락은 손잡이에서만 시작한다(카드 위 손가락은 화면 넘기기다).
// 끄는 동안 .dragging 이라 1분 새로 고침이 쉰다(refresh.js 의 busy)
self.wms={call,say,moved};let drag=null,skip=0;
const mid=r=>[r.left+r.width/2,r.top+r.height/2],sibs=(ul,li)=>[...ul.children].filter(c=>c!==li&&c.matches(".wcard")),slot=ul=>[...ul.children].find(c=>c.matches(".wnew"))??null,
// 맨 위 판. 띠 안의 카드에서는 그 띠가 놓인 판이다
board=li=>{const ul=li.parentNode;return ul.closest(".wband")?.parentNode??ul},
// 카드는 가리킨 곳의 띠 안으로 들어가고, 띠 밖이면 맨 위 판에 놓인다. 띠 자신은 맨 위 판에서 차례만 바꾼다
over=(li,x,y)=>{const top=board(li),band=li.matches(".wband")?null:sibs(top,li).find(c=>{const r=c.getBoundingClientRect();return c.matches(".wband")&&x>=r.left&&x<=r.right&&y>=r.top&&y<=r.bottom}),
ul=band?q(band,".wcards"):top,cards=sibs(ul,li),rs=cards.map(c=>c.getBoundingClientRect()),wide=getComputedStyle(ul).gridTemplateColumns.split(" ").length>1;
// 한 줄(좁은 화면)은 세로 가운데, 격자는 같은 줄에서 가로 가운데를 넘으면 그 앞이다. 띠는 온 줄이라 세로 가운데만 본다.
// 그릇(장, data-holds) 카드는 가운데 절반이 「안으로」이고 앞쪽 4분의 1 만 그 앞이다. 안으로 놓을 카드에는 .into 가 붙는다
let before=null,into=null;for(const[i,r]of rs.entries()){const[cx,cy]=mid(r);if(cards[i].matches(".wband")){if(y<cy){before=cards[i];break}continue}
const f="holds"in cards[i].dataset?(wide?(x-r.left)/r.width:(y-r.top)/r.height):null;
if(f!=null&&f>=.25&&f<=.75&&x>=r.left&&x<=r.right&&y>=r.top&&y<=r.bottom){into=cards[i];break}
if(f!=null?(wide?(y<r.top||(y<r.bottom&&f<.25)):f<.25):wide?(y<r.top||(y<r.bottom&&x<cx)):y<cy){before=cards[i];break}}
for(const c of top.querySelectorAll(".wcard.into"))if(c!==into)c.classList.remove("into");into?.classList.add("into");if(into)return;
before??=slot(ul);if((li.parentNode!==ul||li.nextElementSibling!==before)&&Date.now()>=(drag?.cool??0)){const from=li.parentNode,d=flip([...sibs(ul,li),...(from!==ul?sibs(from,li):[])],()=>ul.insertBefore(li,before));if(drag&&d){drag.cool=Date.now()+d;setTimeout(()=>{if(drag?.on&&drag.li===li)over(li,drag.cx,drag.cy)},d+20)}}},
// 끄는 동안 화면 위아래 가장자리(56px)에 닿으면 그쪽으로 넘긴다. 손잡이는 손가락으로 화면을 넘기지 못해(touch-action:none) 긴 판의 다른 띠에 닿는 길이다
roll=()=>{if(!drag?.on)return;const m=56,y=drag.cy,v=y<m?y-m:y>innerHeight-m?y-innerHeight+m:0;if(v){scrollBy(0,v/3);over(drag.li,drag.cx,y)}requestAnimationFrame(roll)};
addEventListener("pointerdown",e=>{const li=e.target.closest?.(".wcard");if(!li||e.button||e.target.closest(".wmv,.wnew"))return;const grip=e.target.closest(".grip");if(e.pointerType!=="mouse"&&!grip)return;
drag={li,x:e.clientX,y:e.clientY,id:e.pointerId,home:li.parentNode,was:li.nextElementSibling,on:false};if(grip){e.preventDefault();grip.setPointerCapture?.(e.pointerId)}});
addEventListener("pointermove",e=>{if(!drag||e.pointerId!==drag.id)return;drag.cx=e.clientX;drag.cy=e.clientY;if(!drag.on){if(Math.hypot(e.clientX-drag.x,e.clientY-drag.y)<6)return;drag.on=true;drag.li.classList.add("dragging");getSelection().removeAllRanges();requestAnimationFrame(roll)}
e.preventDefault();over(drag.li,e.clientX,e.clientY)},{passive:false});
const drop=e=>{if(!drag||e.pointerId!==drag.id)return;const d=drag;drag=null;if(!d.on)return;d.li.classList.remove("dragging");landed(d.li);skip=Date.now();
const to=q(document,".wcard.into");to?.classList.remove("into");
if(e.type==="pointercancel"||to){d.home.insertBefore(d.li,d.was);if(!to)return}if(to)tuck(d.li,to);else if(d.li.parentNode!==d.home||d.li.nextElementSibling!==d.was)place(d.li)};
addEventListener("pointerup",drop);addEventListener("pointercancel",drop);setInterval(live,10000);
// 글자 고르기로 끌기가 시작되지 않게 하고, 끈 뒤에 따라오는 누름은 버린다
addEventListener("dragstart",e=>{if(e.target.closest?.(".wcard"))e.preventDefault()});
addEventListener("click",e=>{if(e.target.closest?.(".wcard")&&Date.now()-skip<400){e.preventDefault();e.stopPropagation();return}
const m=e.target.closest?.("button.wmv");if(m)return mvopen(m);if(e.target.closest?.("button.wmove-x")||e.target.matches?.("dialog.wmove"))return q(document,"dialog.wmove").close();
if(e.target.matches?.(".write")&&document.body.dataset.wopen)return drawer("");const ws=e.target.closest?.("button[data-wside]");if(ws)return side(ws.dataset.wside);const lk=e.target.closest?.("button.wlk,button.wloff");if(lk)return tie(lk);const o=e.target.closest?.("button[data-wopen]");if(o)return drawer(document.body.dataset.wopen===o.dataset.wopen?"":o.dataset.wopen);
const sn=e.target.closest?.("button.wsnapt");if(sn)return unfold(!("wsnap"in document.body.dataset));const rf=e.target.closest?.("button.wreft");if(rf)return unfold(!("wref"in document.body.dataset),"ref");const rs=e.target.closest?.("button.crest");if(rs)return restore(rs);const rn=e.target.closest?.("button.wsren");if(rn)return ren(rn);
const d=e.target.closest?.("button.cin,button.crej");if(d)return decide(d,d.matches(".cin")?"ms-accept":"ms-reject");const fq=e.target.closest?.("button.wfq");if(fq)return spot(fq);const fm=e.target.closest?.("button[data-fmark]");if(fm)return fmark(fm);const ar=e.target.closest?.("button.wrunb");if(ar)return arun(ar);const j=e.target.closest?.("button[data-ai]");if(j)return job(j);const c=e.target.closest?.("button.wcopy");if(c)return copy(c);const wf=e.target.closest?.("button[data-wfirst]");if(wf)return first(wf)},true);
addEventListener("keydown",e=>{if(e.key==="Escape"&&document.body.dataset.wopen)return drawer("");const g=e.target.closest?.(".grip");if(!g)return;
const li=g.closest(".wcard"),back=e.key==="ArrowLeft"||e.key==="ArrowUp",fwd=e.key==="ArrowRight"||e.key==="ArrowDown";if(!back&&!fwd)return;e.preventDefault();
const to=back?li.previousElementSibling:li.nextElementSibling;if(to?.matches(".wcard"))li.parentNode.insertBefore(li,back?to:to.nextElementSibling);
// 띠의 첫 카드에서 앞으로, 끝 카드에서 뒤로 가면 이웃 띠로 넘어간다(앞 띠의 맨 뒤, 뒤 띠의 맨 앞)
else{const b=li.parentNode.closest(".wband"),nb=b&&(back?b.previousElementSibling:b.nextElementSibling);if(!nb?.matches(".wband"))return;const ul=q(nb,".wcards");ul.insertBefore(li,back?slot(ul):ul.firstElementChild)}
place(li).then(()=>q(document,`.wcard[data-ms="${li.dataset.ms}"] .grip`)?.focus())});
addEventListener("change",e=>{const t=e.target;if(t.matches?.(".wcmp input[data-n]"))tally();else if(t.matches?.(".cwith select"))location.href=t.dataset.href+(t.value?"&with="+t.value:"");else if(t.matches?.(".wnamed input"))named(t.checked)});addEventListener("input",e=>{if(e.target.matches?.(".write form.iedit textarea[name=body]"))tick(e.target);else if(e.target.matches?.("input.wrefq"))sift(e.target)});addEventListener("click",e=>{const a=e.target.closest?.(".write a[href]");if(a)carry(a)},true);addEventListener("pageshow",tally);
// 라벨 색. 틀에 둔 색(data-wl)은 인라인 style 이 막혀 있어(CSP) 여기서 --wl 로 칠한다. 1분 새로 고침 뒤에도 다시 칠한다
const paint=()=>all("[data-wl]").forEach(x=>x.style.setProperty("--wl",x.dataset.wl));paint();addEventListener("pageshow",paint);document.addEventListener("engram:reloaded",paint);
// 접었다 편 시트는 「읽지 못했어요」를 지우고 다시 읽는다. toggle 은 위로 올라오지 않아 잡는 단계에서 듣는다
addEventListener("toggle",e=>{const d=e.target;if(!d.matches?.(".wsheets>li>details"))return;if(!d.open){const b=q(d,".wshb");if(!b.children.length)b.textContent="";return}peek(d)},true);
const again=()=>{side();unfold();unfold(null,"ref");named();all(".wsheets>li>details[open]").forEach(peek)};again();addEventListener("pageshow",again);document.addEventListener("engram:reloaded",again);
addEventListener("submit",e=>{const f=e.target;if(f.matches?.("form.wsnapf")){e.preventDefault();return snap(f)}if(f.matches?.("form.wsrenf")){e.preventDefault();return rename(f)}if(f.matches?.("form.wljoin")){e.preventDefault();return joinlib(f)}if(f.matches?.("form.wlnew")){e.preventDefault();return newlib(f)}if(f.matches?.("form.wadd")){e.preventDefault();add(f)}else if(f.matches?.("form.wprop")){e.preventDefault();propose(f)}else if(f.matches?.("dialog.wmove form")){e.preventDefault();mvgo(f.closest("dialog"))}});})();
// 집중 모드와 본문 명조(2026-11-26). 글을 쓰는 화면(가운데에 본문 칸이 있을 때)의 윗줄에 단추 둘을 둔다.
// 집중은 메뉴·차례·패널을 가리고 본문만 남긴다. 「집중 끝내기」나 Esc 로 나온다. 명조는 기기에 남는다.
(()=>{try{const B=document.body,serif=()=>{try{return localStorage.getItem("wserif")==="1"}catch{return false}},
mk=(cls,word)=>{const b=document.createElement("button");b.setAttribute("type","button");b.className=cls;b.textContent=word;return b},
paint=()=>{B.classList.toggle("wserif",serif());const bar=document.querySelector(".wbar");
 if(!bar||!document.querySelector(".wmid form.iedit.doc")){bar?.querySelectorAll(".wzen,.wmj").forEach(x=>x.remove());return B.classList.remove("wfocus")}
 if(!bar.querySelector(".wzen"))bar.append(mk("wzen","집중"),mk("wmj","명조"));
 bar.querySelector(".wmj").setAttribute("aria-pressed",String(serif()));
 const z=bar.querySelector(".wzen"),on=B.classList.contains("wfocus");z.setAttribute("aria-pressed",String(on));z.textContent=on?"집중 끝내기":"집중"},
zen=on=>{B.dataset.wmove=on?"zen":"unzen";clearTimeout(zen.t);zen.t=setTimeout(()=>delete B.dataset.wmove,400);B.classList.toggle("wfocus",on);paint()};
document.addEventListener("click",e=>{const t=e.target?.closest?.(".wzen,.wmj");if(!t)return;
 if(t.classList.contains("wzen"))return zen(!B.classList.contains("wfocus"));try{localStorage.setItem("wserif",serif()?"0":"1")}catch{}paint()});
addEventListener("keydown",e=>{if(e.key==="Escape"&&B.classList.contains("wfocus")&&!B.dataset.wopen&&!e.defaultPrevented)zen(false)});
paint();addEventListener("pageshow",paint);document.addEventListener("engram:reloaded",paint)}catch{}})();
