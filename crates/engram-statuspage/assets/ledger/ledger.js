// 장부 화면(/ledger…)의 동작. 모든 쓰기는 POST /ledger/act 하나로 보낸다(화면 서버가 칸을 거르고 소유자 토큰으로 API 에 넘긴다).
// 성공하면 새로 고침해서 서버가 그린 화면을 다시 본다. 브라우저 대화 상자(alert·confirm·prompt)는 쓰지 않는다.
(()=>{
const SAY={
 ledger_moved:"회계를 새 서버로 옮겼어요. 새로고침해 주세요.",
 version_conflict:"다른 곳에서 먼저 바뀌었어요. 새로고침해 주세요.",
 not_found:"거래를 찾지 못했어요. 새로고침해 주세요.",
 period_locked:"마감한 달이에요. 마감을 취소하거나 열린 달에 넣어 주세요.",
 unknown_account:"그 계정이 없어요. 다시 선택해 주세요.",
 unknown_entity:"선택한 개인/사업 항목이 없어요. 다시 선택해 주세요.",
 unbalanced:"차변과 대변 합이 맞지 않아요.",
 txn_closed:"이미 취소했거나 수정한 거래예요. 새로고침해 주세요.",
 txn_posted:"이미 확정한 거래예요. 새로고침해 주세요.",
 not_draft:"임시 저장이 아니에요. 새로고침해 주세요.",
 not_posted:"확정한 거래만 수정할 수 있어요.",
 not_waiting:"이미 처리된 항목이 섞여 있어요. 새로고침해 주세요.",
 run_changed:"묶음 안의 거래가 그 뒤에 바뀌어서 한 번에 취소할 수 없어요. 거래를 하나씩 취소해 주세요.",
 not_simple:"줄이 셋 이상인 거래가 섞여 있어요. 그 거래는 하나씩 수정해 주세요.",
 gateway_rule:"결제 통로 이름(토스페이 등)으로는 규칙을 만들 수 없어요. 가게 이름을 넣어 주세요.",
 not_locked:"마감한 달이 아니에요.",
 already_locked:"이미 마감한 달이에요.",
 lock_blocked:"마감하기 전에 임시 저장과 검토할 내역을 정리해 주세요.",
 no_vat_account:"부가세 계정이 없어요. 부가세 칸을 비우고 저장해 주세요.",
 vat_taken:"부가세 줄이 이미 있어요.",
 account_type:"통장, 카드 계정만 맞출 수 있어요.",
 not_a_project:"그 프로젝트를 찾지 못했어요.",
 invalid_change:"입력한 값이 맞지 않아요. 금액과 계정을 확인해 주세요.",
 bad_request:"입력한 값이 맞지 않아요. 확인해 주세요.",
 view_only:"이 기기에서는 보기만 돼요.",
 edit_off:"수정 기능이 꺼져 있어요. 설정을 확인해 주세요.",
 not_owner:"소유자 기기에서만 할 수 있어요.",
 forbidden:"회계 기록을 수정할 권한이 없어요. 소유자 토큰을 확인해 주세요.",
 unauthorized:"회계 기록을 수정할 권한이 없어요. 소유자 토큰을 확인해 주세요.",
 api_timeout:"저장됐을 수 있어요. 새로고침해서 확인해 주세요.",
 internal:"저장됐을 수 있어요. 새로고침해서 확인해 주세요.",
 account_taken:"같은 이름의 계정이 이미 있어요. 목록에서 선택해 주세요.",
 ledger_started:"계정이 이미 있어요. 새로고침해 주세요.",
 entity_taken:"같은 이름의 개인/사업이 이미 있어요.",
 account_in_use:"거래가 있는 계정은 종류를 바꿀 수 없어요.",
 unknown_instrument:"결제수단을 먼저 통장이나 카드에 연결해 주세요.",
 no_category:"분류를 선택해 주세요.",
 already_matched:"그 거래는 이미 다른 받은 내역과 연결돼 있어요. 새로고침해 주세요.",
 not_migrated:"확인 못 함은 시트에서 가져온 거래에만 쓸 수 있어요.",
 api_down:"Engram에 연결할 수 없어요. 잠시 뒤 다시 해 주세요.",
 "":"Engram에 연결할 수 없어요. 잠시 뒤 다시 해 주세요."};
const FIELD={kind:"종류",rows:"선택한 내역",label:"결제수단",name:"이름",type:"종류",institution:"기관",holder:"명의",pattern:"거래처 키워드",items:"묶음",amount:"금액",date:"날짜",account:"통장/카드",category:"분류",vat:"세액",reason:"사유",balance:"잔액",as_of:"날짜",lines:"줄",memo:"메모",counterparty:"거래처",ids:"선택한 거래",expect:"건수",run:"묶음",side:"방향"};
const HOLD=".MIGRATE.HOLD",KEEP="engram.ledger.last";
const $=(s,r=document)=>r.querySelector(s),$$=(s,r=document)=>[...r.querySelectorAll(s)];
const num=s=>{const t=String(s||"").replace(/[,\s원]/g,"");return /^-?\d{1,15}$/.test(t)?Number(t):null};
const fmt=n=>n.toLocaleString("ko-KR");
const say=(box,t,note)=>{const m=box&&(box.querySelector(".msg")||box.closest(".lsheet")?.querySelector(":scope>.msg"));if(m){m.textContent=t||"";m.classList.toggle("note",!!note)}};
const why=(j,code)=>{const e=j?.error||"";if(e==="bad_request"&&j?.field&&FIELD[j.field])return`${FIELD[j.field]} 값을 확인해 주세요.`;return SAY[e]||(code?`처리하지 못했어요(${e||code}).`:SAY[""])};
const call=async b=>{try{const r=await fetch("/ledger/act",{method:"POST",cache:"no-store",headers:{"X-Engram-Edit":"1","Content-Type":"application/json"},body:JSON.stringify(b)});return[r.status,await r.json().catch(()=>({}))]}catch{return[0,{}]}};
// 확정하거나 삭제해 목록에서 빠지는 줄(busy)은 단추가 톡 차고 잠깐 머문 뒤 접힌다(motion.js 의 ended, fold). 연달아 누르면 마지막 줄이 접힌 뒤 한 번만 새로 고친다
const LEAVES=["post","discard","review","redo","reclass","inbox-accept","inbox-skip"];
let hit=null,flying=0;document.addEventListener("click",e=>{hit=e.target.closest?.("button")||null},true);
// 버튼·폼을 잠그고 보낸다. 성공하면 새로 고침
const run=async(box,b,busy)=>{const btns=$$("button,input,select",box),pressed=hit;btns.forEach(x=>x.disabled=true);busy?.classList.add("busy");say(box,"저장 중",true);flying++;
 const[code,j]=await call(b),done=()=>{if(--flying<1)location.reload()};
 if(code===200&&j.ok){say(box,"저장했어요.",true);if(busy&&LEAVES.includes(b.op)){busy.classList.remove("busy");await ended(busy,pressed,b.op==="discard"||b.as==="ignored");fold(busy,done,1)}else done();return j}
 flying--;btns.forEach(x=>x.disabled=false);busy?.classList.remove("busy");say(box,why(j,code));return null};
const today=k=>{const d=new Date();d.setDate(d.getDate()+k);return`${d.getFullYear()}-${String(d.getMonth()+1).padStart(2,"0")}-${String(d.getDate()).padStart(2,"0")}`};
const keep={get(){try{return JSON.parse(localStorage.getItem(KEEP)||"{}")||{}}catch{return{}}},set(v){try{localStorage.setItem(KEEP,JSON.stringify(v))}catch{}}};
const picks=el=>{try{return JSON.parse(el.closest("[data-picks]")?.dataset.picks||"{}")}catch{return{}}};
const rowOf=el=>el.closest("[data-id]");

// 금액 칸: 칸을 떠나면 세 자리마다 쉼표
document.addEventListener("focusout",e=>{const t=e.target;if(!(t instanceof HTMLInputElement)||t.getAttribute("inputmode")!=="numeric"||t.name==="date"||t.name==="as_of")return;const n=num(t.value);if(n!==null)t.value=fmt(n)});

// ── 적기(가계부식) ──
const add=$("form.ladd");
if(add){
 const cat=add.elements.category,acc=add.elements.account,ent=add.elements.entity,catLabel=cat.closest("label").firstChild,vat=$(".lvat",add);
 const SHOW={out:["expense"],in:["income"],move:["asset","liability","equity"]};
 const dir=()=>add.querySelector("input[name=dir]:checked")?.value||"out";
 const sync=()=>{const d=dir(),ok=SHOW[d];
  for(const g of $$("optgroup",cat)){const on=[...g.children].some(o=>ok.includes(o.dataset.type));g.hidden=!on;g.disabled=!on}
  if(cat.selectedOptions[0]?.parentElement?.disabled)cat.value="";
  catLabel.textContent=d==="move"?"받는 통장/카드":"분류";vat.hidden=d==="move";if(d==="move")vat.open=false};
 // 입력 한 번에 열쇠 하나(request_id). 저장이 끊겨 다시 눌러도 같은 거래 하나로 남는다. 칸을 고치면 새 열쇠.
 let rid=null;add.addEventListener("input",()=>{rid=null});
 add.addEventListener("change",e=>{rid=null;if(e.target.name==="dir")sync()});
 const last=keep.get();if(last.account&&[...acc.options].some(o=>o.value===last.account))acc.value=last.account;if(last.entity!==undefined&&[...ent.options].some(o=>o.value===last.entity))ent.value=last.entity;
 sync();
 for(const g of $$("button[data-go=ladd]"))g.addEventListener("click",()=>{add.scrollIntoView({block:"start"});add.elements.amount.focus({preventScroll:true})});
 add.addEventListener("click",e=>{const b=e.target.closest("button");if(!b||b.type==="submit")return;rid=null;
  if(b.dataset.day!==undefined){add.elements.date.value=today(Number(b.dataset.day));return}
  if(b.hasAttribute("data-vat")){const a=num(add.elements.amount.value);if(a)add.elements.vat.value=fmt(Math.round(Math.abs(a)/11));else say(add,"금액을 먼저 입력해 주세요.")}});
 add.addEventListener("submit",async e=>{e.preventDefault();const f=add.elements,d=dir(),a=num(f.amount.value);
  if(!a||a<0){say(add,"금액을 입력해 주세요.");f.amount.focus();return}
  if(!/^\d{4}-\d{2}-\d{2}$/.test(f.date.value)){say(add,"날짜를 YYYY-MM-DD 로 입력해 주세요.");f.date.focus();return}
  if(!acc.value||!cat.value){say(add,d==="move"?"보내는 통장/카드와 받는 통장/카드를 선택해 주세요.":"통장/카드와 분류를 선택해 주세요.");return}
  if(acc.value===cat.value){say(add,"같은 계정끼리는 옮길 수 없어요.");return}
  const b={op:"add",date:f.date.value,account:acc.value,category:cat.value,amount:d==="in"?a:-a,entity:ent.value||null,memo:f.memo.value.trim()||null,counterparty:f.counterparty.value.trim()||null};
  const v=d==="move"?null:num(f.vat.value);if(v){if(v>=a){say(add,"세액은 금액보다 작아야 해요.");return}b.vat=v}
  if(e.submitter?.name==="draft")b.draft=true;
  b.request_id=rid??=Array.from(crypto.getRandomValues(new Uint8Array(16)),x=>x.toString(16).padStart(2,"0")).join("");
  keep.set({account:acc.value,entity:ent.value});
  await run(add,b)});
}

// ── 고치기 편집(줄 단위) ──
const opts=(accounts,on)=>{const by={};for(const[c,n,t]of accounts){if(c.endsWith(HOLD)&&c!==on)continue;(by[t]=by[t]||[]).push([c,n])}
 const names={asset:"자산",liability:"부채",equity:"자본",income:"수입",expense:"지출"};
 return Object.entries(by).map(([t,xs])=>{const g=document.createElement("optgroup");g.label=names[t]||t;for(const[c,n]of xs){const o=new Option(c.endsWith(HOLD)?`${n}(가져오기 보류, 바꿔 주세요)`:n,c,false,c===on);g.append(o)}return g})};
const lineRow=(p,l)=>{const row=document.createElement("div");row.className="lrow";
 const a=document.createElement("label");a.textContent="계정";const s=document.createElement("select");s.name="account";s.required=true;s.append(new Option("선택",""),...opts(p.accounts||[],l.account),newOpt());a.append(s);
 const m=document.createElement("label");m.textContent="금액(차변 +, 대변 -)";const i=document.createElement("input");i.name="amount";i.setAttribute("inputmode","numeric");i.value=l.amount?fmt(l.amount):"";m.append(i);
 const en=document.createElement("label");en.textContent="개인/사업";const es=document.createElement("select");es.name="entity";es.append(new Option("선택 안 함",""),...(p.entities||[]).map(([c,n])=>new Option(n,c,false,c===l.entity)));en.append(es);
 if(l.project_id)row.dataset.project=l.project_id;
 row.append(a,m,en);return row};
const fixSum=box=>{const xs=$$(".lrow input[name=amount]",box).map(i=>num(i.value));const line=$(".lsumline",box);
 if(xs.some(x=>x===null||x===0)){line.textContent="금액을 모두 입력해 주세요(0 은 안 돼요).";line.classList.add("bad");return false}
 const s=xs.reduce((a,b)=>a+b,0);line.textContent=s===0?"합계 0, 일치해요.":`합계 ${fmt(s)}, 0 이 되어야 해요.`;line.classList.toggle("bad",s!==0);return s===0};
const openFix=host=>{const old=$(".lfix",host);if(old){fold(old,()=>old.remove());return}
 const p=picks(host);let lines=[];try{lines=JSON.parse(host.dataset.lines||"[]")}catch{}
 const box=document.createElement("div");box.className="lfix";
 const rows=document.createElement("div");rows.className="lrows";for(const l of lines)rows.append(lineRow(p,l));
 const sum=document.createElement("p");sum.className="lsumline";
 const acts=document.createElement("p");acts.className="acts";
 const more=document.createElement("button");more.type="button";more.textContent="줄 추가";
 const save=document.createElement("button");save.type="button";save.className="pri";save.textContent="수정 후 확정";
 const shut=document.createElement("button");shut.type="button";shut.textContent="닫기";
 const msg=document.createElement("p");msg.className="msg";msg.setAttribute("role","status");
 acts.append(save,more,shut);box.append(rows,sum,acts,msg);
 const at=$(".lacts",host)||$(".acts",host);(at||host).after(box);fixSum(box);unfold(box);
 box.addEventListener("input",()=>fixSum(box));
 more.onclick=()=>{const l=lineRow(p,{});rows.append(l);fixSum(box);unfold(l)};
 shut.onclick=()=>fold(box,()=>box.remove());
 save.onclick=async()=>{if(!fixSum(box))return;
  const out=[];for(const r of $$(".lrow",box)){const a=r.querySelector("select[name=account]").value;if(!a){say(box,"계정을 모두 선택해 주세요.");return}if(a.endsWith(HOLD)){say(box,"가져오기 보류 계정을 다른 계정으로 바꿔 주세요.");return}
   const l={account:a,amount:num(r.querySelector("input[name=amount]").value)},en=r.querySelector("select[name=entity]").value;if(en)l.entity=en;if(r.dataset.project)l.project_id=Number(r.dataset.project);out.push(l)}
  if(out.length<2){say(box,"줄이 둘 이상이어야 해요.");return}
  await run(box,{op:"redo",id:Number(host.dataset.id),expected_version:Number(host.dataset.ver),lines:out,reason:"검토에서 고침"},host.closest(".ltx"))}};

// ── 거래처 묶음: 한 번에 고치기·모두 맞아요, 규칙 빼기 ──
const group=async(b,act)=>{const g=b.closest(".lgrp"),f=$(".lgform",g);let items=[];try{items=JSON.parse(g.dataset.items||"[]")}catch{}
 if(!items.length){say(f,"묶음에 거래가 없어요. 새로고침해 주세요.");return}
 const body={op:"reclass",items:items.slice(0,500)};
 if(act==="grp-unv")body.unverified=true;
 if(act==="grp-fix"){const a=$("select[name=account]",f).value,en=$("select[name=entity]",f).value;
  if(!a){say(f,"분류를 선택해 주세요.");return}
  body.account=a;if(en!=="=")body.entity=en;
  if($("input[name=save]",f).checked){const pt=$("input[name=pattern]",f).value.trim();if(!pt){say(f,"거래처 키워드를 입력해 주세요.");return}body.pattern=pt}}
 return run(f,body,g)};
// ── 받은 내역: 한 번에 확정·묶음 취소, 결제수단 연결, 분류 짝짓기, 줄 하나 확정·제외·같은 거래 ──
const rowKey=li=>{try{return JSON.parse(li.dataset.row||"null")}catch{return null}};
const inbox=(b,act)=>{
 if(act==="inb-auto"){const sec=b.closest("section");return run(sec,{op:"inbox-auto",expect:Number(b.dataset.expect)})}
 if(act==="inb-undo"){const li=b.closest("li");return run(li,{op:"inbox-undo",run:Number(li.dataset.run)})}
 if(act==="inst"||act==="inb-map"){const li=b.closest("li"),a=$("select[name=account]",li).value;
  if(!a){say(li,act==="inst"?"통장이나 카드를 선택해 주세요.":"분류를 선택해 주세요.");return}
  return run(li,act==="inst"?{op:"instrument",label:li.dataset.label,account:a}:{op:"category-map",label:li.dataset.label,side:li.dataset.side,account:a})}
 const li=b.closest(".rowfix"),k=rowKey(li),f=$(".rb",li);if(!k)return;
 if(act==="inb-skip")return run(f,{op:"inbox-skip",rows:[k],as:"ignored",reason:"화면에서 제외"},li);
 if(act==="inb-same")return run(f,{op:"inbox-skip",rows:[k],as:"matched",txn:Number(li.dataset.same)},li);
 const a=$("select[name=account]",f).value;if(!a){say(f,"분류를 선택해 주세요.");return}
 const body={op:"inbox-accept",rows:[k],category:a,entity:$("select[name=entity]",f).value};
 if($("input[name=save]",f).checked){const pt=$("input[name=pattern]",f).value.trim();if(!pt){say(f,"거래처 키워드를 입력해 주세요.");return}body.pattern=pt}
 return run(f,body,li)};
document.addEventListener("click",e=>{const b=e.target.closest("button[data-act]");if(!b)return;const act=b.dataset.act;
 if(act==="grp-fix"||act==="grp-ok"||act==="grp-unv"){e.stopImmediatePropagation();group(b,act);return}
 if(act==="unv"){e.stopImmediatePropagation();const h=rowOf(b);run(h,{op:"reclass",items:[{id:Number(h.dataset.id),version:Number(h.dataset.ver)}],unverified:true},b.closest(".ltx"));return}
 if(act.startsWith("inb-")||act==="inst"){e.stopImmediatePropagation();inbox(b,act);return}
 if(act==="rule-drop"){e.stopImmediatePropagation();const li=b.closest("li");run(b.closest("section"),{op:"rule",pattern:li.dataset.pattern,side:li.dataset.side,archived:true})}},true);

// ── 버튼(검토·거래·마감) ──
document.addEventListener("click",async e=>{const b=e.target.closest("button[data-act]");if(!b||!b.closest(".lsheet"))return;
 const act=b.dataset.act,host=rowOf(b),id=host?Number(host.dataset.id):null,ver=host?Number(host.dataset.ver):null,box=host||b.closest("section,.lsheet"),busy=b.closest(".ltx");
 switch(act){
  case"ok":return run(box,{op:"review",id,expected_version:ver,review:"confirmed"},busy);
  case"recheck":return run(box,{op:"review",id,expected_version:ver,review:"needs_review"},busy);
  case"post":return run(box,{op:"post",ids:[id]},busy);
  case"discard":return run(box,{op:"discard",id,expected_version:ver,reason:"화면에서 버림"},busy);
  case"fix":return openFix(host);
  case"post-picked":case"post-all":{const sec=b.closest("section");const ids=$$("input[name=pick]",sec).filter(x=>act==="post-all"||x.checked).map(x=>Number(x.value));
   if(!ids.length){say(sec.closest(".lsheet"),"확정할 임시 저장을 선택해 주세요.");return}
   return run(sec.closest(".lsheet"),{op:"post",ids:ids.slice(0,500)})}
  case"receipt-drop":return run(box,{op:"receipt-drop",txn_id:id,file_id:Number(b.dataset.file)});
  case"lock":{const m=b.closest("[data-month]");return run(b.closest("section"),{op:"lock",month:m.dataset.month})}
  case"starter":return run(b.closest("section"),{op:"starter"});
 }});

// ── 폼: 거래 취소, 잠금 풀기, 잔액 맞추기 ──
document.addEventListener("submit",async e=>{const f=e.target;
 if(f.matches("form.lvoid")){e.preventDefault();const h=rowOf(f),r=f.elements.reason.value.trim();if(!r){say(h,"취소 사유를 입력해 주세요.");return}
  return run(h,{op:"void",id:Number(h.dataset.id),expected_version:Number(h.dataset.ver),reason:r})}
 if(f.matches("form.lunlock")){e.preventDefault();const r=f.elements.reason.value.trim();if(!r){say(f.closest("section"),"마감 취소 사유를 입력해 주세요.");return}
  return run(f.closest("section"),{op:"unlock",month:f.dataset.month,reason:r})}
 if(f.matches("form.lopen")){e.preventDefault();const d=f.elements.as_of.value,v=num(f.elements.balance.value);
  if(!/^\d{4}-\d{2}-\d{2}$/.test(d)){say(f,"날짜를 YYYY-MM-DD 로 입력해 주세요.");return}
  if(v===null){say(f,"잔액을 입력해 주세요.");return}
  return run(f,{op:"opening",account:f.dataset.account,as_of:d,balance:v})}});

// ── 영수증 붙이기: /file 로 올린 뒤 거래에 붙인다 ──
const MAX=10485760;
document.addEventListener("change",async e=>{const i=e.target;if(!(i instanceof HTMLInputElement)||i.name!=="receipt"||!i.files?.length)return;
 const h=rowOf(i),f=i.files[0];
 if(!f.size){say(h,"빈 파일은 첨부할 수 없어요.");return}if(f.size>MAX){say(h,"파일이 너무 커요(한 개 10MB까지).");return}
 say(h,"올리는 중",true);i.disabled=true;
 try{const r=await fetch("/file",{method:"POST",cache:"no-store",headers:{"X-Engram-Edit":"1","Content-Type":"application/octet-stream","X-Engram-Name":encodeURIComponent(f.name||"영수증"),"X-Engram-Type":f.type||""},body:f}),j=await r.json().catch(()=>null);
  if(r.ok&&j?.id){i.disabled=false;return run(h,{op:"receipt",txn_id:Number(h.dataset.id),file_id:Number(j.id)})}
  say(h,why(j,r.status))}catch{say(h,SAY[""])}
 i.disabled=false;i.value=""});
// ── 계정: 계정 화면(추가·수정·보관)과 고르기 칸의 「새 계정 추가」 ──
const NEW="__new",KINDS=[["expense","지출"],["income","수입"],["asset","자산(통장, 현금)"],["liability","부채(카드, 대출)"],["equity","자본"]];
const GROUP={expense:"지출",income:"수입",asset:"자산",liability:"부채",equity:"자본"};
function newOpt(){return new Option("새 계정 추가",NEW)}
const el=(tag,props={},...kids)=>{const x=Object.assign(document.createElement(tag),props);x.append(...kids);return x};
const field=(label,input)=>el("label",{},label,input);
const kindSel=(name,on,only)=>{const s=el("select",{name});for(const[t,n]of KINDS)if(!only||only.includes(t))s.append(new Option(n,t,false,t===on));return s};
const accSels=()=>$$(".lsheet select[name=account],.lsheet form.ladd select[name=category]");
// 이 칸이 받는 종류. 결제수단 연결은 통장·카드만(카드면 부채 먼저), 적기 칸은 방향에 따라, 나머지는 모두
const kindsOf=s=>{const all=KINDS.map(k=>k[0]),f=s.closest("form.ladd"),inst=s.closest(".linst:not(.lmaps) li");
 if(inst)return/카드/.test(inst.dataset.label||"")?["liability","asset"]:["asset","liability"];
 if(!f)return all;
 if(s.name==="account")return["asset","liability"];
 const d=$("input[name=dir]:checked",f)?.value||"out";return d==="in"?["income"]:d==="move"?["asset","liability","equity"]:["expense"]};
const putOption=(s,a,pick)=>{const label=GROUP[a.type]||a.type;let g=$$("optgroup",s).find(x=>x.label===label);
 if(!g){g=el("optgroup",{label});s.insertBefore(g,[...s.options].find(o=>o.value===NEW)||null)}
 const o=new Option(a.name,a.code);o.dataset.type=a.type;g.append(o);if(pick)s.value=a.code};
for(const s of accSels())if(![...s.options].some(o=>o.value===NEW))s.append(newOpt());
document.addEventListener("focusin",e=>{const s=e.target;if(s instanceof HTMLSelectElement&&s.value!==NEW)s.dataset.prev=s.value});
document.addEventListener("change",e=>{const s=e.target;if(!(s instanceof HTMLSelectElement)||s.value!==NEW)return;
 s.value=s.dataset.prev||"";const at=s.closest(".lrow")||s.closest("label");
 if(at.nextElementSibling?.classList.contains("lnewacc")){at.nextElementSibling.querySelector("input").focus();return}
 const only=kindsOf(s),grp=s.closest("[data-side]"),on=grp?.dataset.side==="in"&&only.includes("income")?"income":only[0];
 const nm=el("input",{name:"acc_name",maxLength:80,required:true}),ty=kindSel("acc_type",on,only);
 const ok=el("button",{type:"button",className:"pri",textContent:"추가"}),no=el("button",{type:"button",textContent:"취소"});
 const box=el("div",{className:"lnewacc"},field("새 계정 이름",nm),field("종류",ty),el("p",{className:"acts"},ok,no),el("p",{className:"msg",role:"status"}));
 at.after(box);unfold(box);nm.focus();
 no.onclick=()=>{fold(box,()=>box.remove());s.focus()};
 const add=async()=>{if(ok.disabled)return;const name=nm.value.trim();if(!name){say(box,"이름을 입력해 주세요.");nm.focus();return}
  ok.disabled=no.disabled=true;say(box,"저장 중",true);
  const[code,j]=await call({op:"account",new:true,name,type:ty.value});
  if(!(code===200&&j.ok&&j.out?.code)){ok.disabled=no.disabled=false;
   // 같은 종류·같은 이름이 이미 있으면 이 칸 목록에서 그 계정을 바로 고른다. 목록에 없으면 어느 종류인지 알려 준다
   const same=j?.error==="account_taken"&&[...s.options].find(o=>o.value&&o.value!==NEW&&o.text.trim().toLowerCase()===name.toLowerCase()&&(!o.dataset.type||o.dataset.type===ty.value));
   if(same){s.value=same.value;box.remove();s.dispatchEvent(new Event("change",{bubbles:true}));s.focus();return}
   say(box,j?.error==="account_taken"?`같은 이름의 ${GROUP[ty.value]||""} 계정이 이미 있어요. 계정 화면에서 종류나 이름을 바꿔 주세요.`:why(j,code));return}
  const a={code:j.out.code,name:j.out.name,type:j.out.type};
  for(const x of accSels())if((!x.closest(".linst:not(.lmaps)")||kindsOf(x).includes(a.type))&&(x===s||(!x.closest("form.ladd")&&!x.closest(".laccounts"))||$$("optgroup",x).some(g=>g.label===GROUP[a.type])))putOption(x,a,x===s);
  for(const h of $$("[data-picks]")){try{const p=JSON.parse(h.dataset.picks||"{}");(p.accounts=p.accounts||[]).push([a.code,a.name,a.type]);h.dataset.picks=JSON.stringify(p)}catch{}}
  box.remove();s.dispatchEvent(new Event("change",{bubbles:true}));s.focus()};
 ok.onclick=add;nm.addEventListener("keydown",k=>{if(k.key==="Enter"&&!k.isComposing){k.preventDefault();add()}})});

// 계정 화면
const accNew=$("form.laccnew");
if(accNew)accNew.addEventListener("submit",e=>{e.preventDefault();const f=accNew.elements,name=f.name.value.trim();
 if(!name){say(accNew,"이름을 입력해 주세요.");f.name.focus();return}
 run(accNew,{op:"account",new:true,name,type:f.type.value,institution:f.institution.value.trim()||null})});
const entNew=$("form.lentnew");
if(entNew)entNew.addEventListener("submit",e=>{e.preventDefault();const f=entNew.elements,name=f.name.value.trim();
 if(!name){say(entNew,"이름을 입력해 주세요.");f.name.focus();return}
 run(entNew,{op:"entity",name,kind:f.kind.value})});
const accOf=li=>{try{return JSON.parse(li.dataset.acc||"{}")}catch{return{}}};
document.addEventListener("click",e=>{const b=e.target.closest("button[data-act^=acc-]");if(!b)return;const li=b.closest(".lacc"),a=accOf(li);
 if(b.dataset.act!=="acc-edit")return;const old=$("form.laccf",li);if(old){fold(old,()=>old.remove());return}
 const used=Number(a.lines)>0,ty=kindSel("type",a.type);ty.disabled=used;
 const save=el("button",{type:"submit",className:"pri",textContent:"저장"}),arc=el("button",{type:"button",textContent:a.archived?"보관 해제":"보관"}),shut=el("button",{type:"button",textContent:"닫기"});
 const note=(used?"거래가 있어 종류는 바꿀 수 없어요. ":"")+(a.archived?"보관 해제를 누르면 선택 목록에 다시 나와요.":"보관하면 선택 목록과 잔액 화면에서 빠져요. 거래 기록은 남아요.");
 const f=el("form",{className:"laccf"},field("이름",el("input",{name:"name",maxLength:80,required:true,value:a.name||""})),field("종류",ty),
  field("기관",el("input",{name:"institution",maxLength:80,value:a.institution||""})),field("명의",el("input",{name:"holder",maxLength:40,value:a.holder||""})),
  el("p",{className:"sub",textContent:note}),el("p",{className:"acts"},save,arc,shut),el("p",{className:"msg",role:"status"}));
 f.setAttribute("autocomplete","off");li.append(f);unfold(f);f.elements.name.focus();
 shut.onclick=()=>fold(f,()=>f.remove());
 arc.onclick=()=>run(f,{op:"account",code:a.code,name:a.name,type:a.type,archived:!a.archived},li);
 f.addEventListener("submit",ev=>{ev.preventDefault();const x=f.elements,name=x.name.value.trim();if(!name){say(f,"이름을 입력해 주세요.");return}
  run(f,{op:"account",code:a.code,name,type:ty.value,institution:x.institution.value.trim(),holder:x.holder.value.trim()},li)})});
})();
