// 캔버스: 영역이나 프로젝트 하나의 화이트보드(설계 #4113). 위는 생각 공간, 아래는 하위 프로젝트마다 가로 줄.
// 사람이 놓은 카드는 그 자리에 남고, 놓은 적 없는 카드만 화면이 세운다. 선은 판에서 그은 것만 그린다.
// 끌기는 다른 틀에 놓을 때만 묻고 프로젝트를 옮기고, 연결은 카드 가장자리 점으로만 한다. 한 동작에 두 결과를 싣지 않는다.
(()=>{
const root=document.getElementById("cv");if(!root)return;
const q=s=>root.querySelector(s);
const esc=s=>String(s==null?"":s).replace(/[&<>"]/g,m=>({"&":"&amp;","<":"&lt;",">":"&gt;",'"':"&quot;"}[m]));
const board=q("#cvboard"),world=q("#cvworld"),paths=q("#cvpaths"),side=q("#cvside"),pane=q("#cvpane"),toast=q("#cvtoast"),ghost=q("#cvghost"),fresh=q("#cvnew"),freshBox=q("#cvnewbox");
const CW=190,CH=84,PAD=20,HEAD=46,LABEL=34,GAP=30,ZMIN=.3,ZMAX=1.6;
// 폰(판 너비 768px 미만): 처음 열 때 카드 글자가 읽히는 배율(60%)을 지킨다. 판 양옆 여백은 12px 씩
const PHONE_W=768,PHONE_K=.6,FIT_PAD=24;
const SKIN=4,SPREAD=4,SLOTS=121,CROWD=3,BEND=48,TAKEN=200,DX=[1,0,-1,0],DY=[0,1,0,-1];
const WHY={view_only:"이 기기에서는 수정할 수 없어요",version_conflict:"다른 곳에서 바뀌어 새로 불러왔어요",link_cycle:"서로의 하위로는 넣을 수 없어요",down:"저장하지 못했어요. 연결을 확인해 주세요"};
// 손가락도 마우스와 같이 고친다. 다른 점은 셋: 카드는 길게 누르거나 이미 고른 카드일 때만 끌린다(그냥 밀면 판이 움직인다),
// 두 손가락으로 벌리고 오므려 키우고 줄이며, 두 번 누르기는 화면이 직접 센다(아이폰은 dblclick 을 보내지 않는다).
const HOLD=350,TAP2=350;
let TRACK=8,GX=16,GY=16;   // 카드 사이 틈의 가운데가 선이 다니는 길이다. 연결이 많으면 틈이 넓어진다
let D=JSON.parse(document.getElementById("cvdata").textContent),secs=[],routes=new Map(),sel=null,act=null,lit=null,touched=false,stale=null;
let chain=Promise.resolve(),toastT,findT,pickT,found=[];
const V={x:0,y:0,k:1},undo=[],pool=new Map(),ROOT=D.board.root.id;
const RELOAD="/canvas.json?id="+ROOT;

const card=id=>D.board.cards.find(c=>c.id===id);
// 판에 그리는 선: 사람이 판에서 그은 것(via=canvas)만. 이관 묶음의 related, 본문 언급, 봇 연결은 오른쪽 칸 '연결' 목록에만 나온다
const drawn=()=>D.board.links.filter(l=>(l.props||{}).via==="canvas");
const kid=id=>D.board.children.find(k=>k.id===id);
const inside=(r,x,y)=>x>=r.x&&x<=r.x+r.w&&y>=r.y&&y<=r.y+r.h;
const secAt=(x,y)=>secs.find(s=>inside(s,x,y));
const short=d=>d?d.slice(5).replace("-","/").replace(/^0/,"").replace("/0","/"):"";
const TODAY=(()=>{const d=new Date(),z=n=>String(n).padStart(2,"0");return `${d.getFullYear()}-${z(d.getMonth()+1)}-${z(d.getDate())}`})();
const openTask=c=>c.kind==="task"&&c.status!=="done"&&c.status!=="cancelled";
const isBlocked=c=>c.status==="blocked"||c.stage==="blocked";
const isLate=c=>openTask(c)&&!!c.day&&c.day<TODAY;
const kindName=c=>c.kind==="task"?(c.status==="done"?"완료한 일":"할 일"):(c.tags&&c.tags[0])||"노트";
const homeName=id=>id===ROOT?D.board.root.name:kid(id)?kid(id).name:"";
const rid=()=>[...crypto.getRandomValues(new Uint8Array(16))].map(b=>b.toString(16).padStart(2,"0")).join("");
// 딸린 글은 세로줄로 잇지 않고 칸마다 따로 둔다. 사이는 canvas.css 가 띄운다.
const bits=a=>a.filter(Boolean).map(x=>`<span>${esc(x)}</span>`).join("");
const counts=p=>bits([p.open&&"할 일 "+p.open,p.notes&&"노트 "+p.notes,p.done&&"완료 "+p.done]);
const kidCounts=k=>bits(["할 일 "+(k.open||0),k.notes&&"노트 "+k.notes,k.done&&"완료 "+k.done]);
const kidLead=k=>bits([k.stage,k.due&&"마감 "+short(k.due)]);

async function post(body){
 let r;
 try{r=await fetch("/edit",{method:"POST",headers:{"Content-Type":"application/json","X-Engram-Edit":"1"},body:JSON.stringify(body)})}
 catch{throw new Error("down")}
 const out=await r.json().catch(()=>({}));
 if(!r.ok)throw new Error(out.error||"failed");
 return out;
}
async function load(){
 const r=await fetch(RELOAD);
 if(!r.ok)throw new Error("down");
 const next=await r.json();
 // 끄는 중에 자료를 갈면 손에 든 카드가 옛 자료의 것이라 놓을 때 깨진다. 손을 뗄 때 간다
 if(act)stale=next;else{D=next;paint()}
}
// 옆 칸에서 고친 칸 하나를 보낸다. 버전은 보낼 때 읽는다(앞선 저장이 올린 버전을 따라간다).
// 다른 곳에서 먼저 바뀌었으면 새로 받아, 같은 칸이 그대로일 때만 한 번 더 보낸다. 친 글을 버리지도, 남의 수정을 덮지도 않는다
async function setCell(id,k,v){
 const was=card(id)[k]??null,send=()=>{const c=card(id);return post({op:c.kind==="task"?"set":"iset",id,version:c.version,[k]:v})};
 try{await send()}catch(e){
  if(e.message!=="version_conflict")throw e;
  await load();const c=card(id);if(!c||(c[k]??null)!==was)throw e;
  await send();
 }
}
const toProject=(id,kind,version,pid)=>post({op:kind==="task"?"set":"iset",id,version,project_id:pid});
const onArea=pid=>pid===ROOT&&D.board.root.subkind==="area";   // 영역은 사는 곳이 아니라 붙이는 것이다
const lives=c=>c.lives===undefined?c.project_id:c.lives;
const homes=()=>D.places.filter(p=>p.subkind!=="area");
// 카드 위 줄: 상태 칩(막힘, 기한 지남), 종류, 사는 곳 칩, 오른쪽 끝에 날짜.
const cardTop=c=>(isBlocked(c)?'<span class="state blocked">막힘</span>':"")+(isLate(c)?'<span class="state">기한 지남</span>':"")+`<span>${esc(kindName(c))}</span>`
 +(c.lives_name?`<span class="pj">${esc(c.lives_name)}</span>`:"")+(c.day?`<span class="d">${esc(short(c.day))}</span>`:"");
function run(msg,work,inverse){
 chain=chain.then(async()=>{
  try{
   await work();await load();
   if(inverse){undo.push(inverse);if(undo.length>50)undo.shift()}
   if(msg)say(msg,!!inverse);
  }catch(e){say(WHY[e.message]||"저장하지 못했어요");await load().catch(()=>paint())}
 });
 return chain;
}
function back(){const f=undo.pop();if(f)run("되돌렸어요",f)}
// 프로젝트를 옮기는 것처럼 실제 자료가 바뀌는 놓기는 한 번 묻는다. 답이 없으면 안 옮기고 판을 다시 그린다.
let asked=null;
function ask(msg,yes){
 asked=yes;toast.innerHTML=esc(msg)+' <button type="button" id="cvyes">옮기기</button> <button type="button" id="cvno">취소</button>';
 toast.hidden=false;clearTimeout(toastT);toastT=setTimeout(()=>{if(asked){asked=null;toast.hidden=true;paint()}},8000);
}
function say(msg,canUndo){
 asked=null;
 toast.innerHTML=esc(msg)+(canUndo?' <button type="button" id="cvundo">되돌리기</button>':"");
 toast.hidden=false;clearTimeout(toastT);toastT=setTimeout(()=>{toast.hidden=true},8000);
}

// 화이트보드(설계 #4113): 위는 생각 공간, 아래는 프로젝트마다 가로 줄(스윔레인). 틀은 옮기지 않고 위에서 아래로 쌓는다.
// 영역 판: 영역 자체의 항목은 생각 공간, 하위 프로젝트(손주 포함)의 항목은 그 줄. 프로젝트 판: 메모는 생각 공간, 할 일은 그 프로젝트 줄.
// 사람이 놓은 카드는 틀 왼쪽 위에서 잰 저장된 자리(spots 의 c<id>)에 선다. 시스템은 그 자리를 바꾸지 않는다.
// 놓은 적 없는 카드: 생각 공간은 왼쪽 위부터 격자, 줄은 그 줄에서 가장 오른쪽 카드 다음(줄 끝)에 붙는다.
// 끝낸 지 7일 넘은 일은 그 틀의 '끝낸 것 N'으로 접힌다(자리 열쇠는 남아 펴면 돌아온다). 움직이지 않는 하위(active=false)는 '나머지 N'으로 접힌다.
// 틀의 크기는 저장하지 않고 안의 카드를 다 감싸게 계산한다.
const spotOf=c=>(D.board.spots||{})["c"+c.id];
const WEEK=7*864e5,THINK_COLS=4;
const DONE_OPEN=new Set(),WOKE=new Set();let REST_OPEN=false;   // WOKE: 이번에 쓰거나 끌어 놓아 깨운 조용한 하위
const isOld=c=>c.status==="done"&&!!c.done_at&&Date.now()-Date.parse(c.done_at)>WEEK;
let NEWKIND="note";
const newKind=k=>{NEWKIND=k;for(const b of freshBox.querySelectorAll("[data-newkind]"))b.setAttribute("aria-pressed",b.dataset.newkind===k);
 q("#cvnewday").hidden=k!=="task";q("#cvnewto").textContent=`'${homeName(+fresh.dataset.home)}'에 ${k==="task"?"할 일":"메모"}로 저장돼요`};
const isArea=()=>D.board.root.subkind==="area"||D.board.children.length>0;
const frameFor=(kind,pid)=>isArea()?(pid===ROOT?"think":"k"+pid):(kind==="task"?"k"+ROOT:"think");
function layout(){
 const B=D.board,r=B.root,area=isArea();
 const frameOf=c=>frameFor(c.kind,c.project_id);
 const awake=k=>k.active!==false||WOKE.has(k.id),live=B.children.filter(awake),quiet=B.children.filter(k=>!awake(k));
 const think={key:"think",home:r.id,title:"생각 공간",lead:"",counts:"",more:0,project:r.id,cards:[]};
 const lanes=area?live.map(k=>({key:"k"+k.id,home:k.id,kid:k,lane:k.id,title:k.name,lead:kidLead(k),counts:kidCounts(k),more:k.more||0,project:k.id,cards:[]}))
  :[{key:"k"+r.id,home:r.id,lane:r.id,title:r.name,lead:"",counts:counts(r),more:r.more||0,project:r.id,cards:[]}];
 // '나머지'를 펴면 조용한 하위도 머리만 있는 줄로 선다. 카드를 끌어 놓을 자리가 된다
 const rest=REST_OPEN?quiet.map(k=>({key:"k"+k.id,home:k.id,kid:k,lane:k.id,title:k.name,lead:kidLead(k),counts:kidCounts(k),more:0,project:k.id,cards:[],quiet:true})):[];
 secs=[think,...lanes,...rest];
 const byKey=new Map(secs.map(f=>[f.key,f]));
 for(const f of secs){f.folded=[];f.old=0}
 for(const c of B.cards){
  const f=byKey.get(frameOf(c));if(!f||f.quiet)continue;   // 접힌 하위의 카드는 그리지 않는다
  if(isOld(c))f.old++;
  if(isOld(c)&&!DONE_OPEN.has(f.key))f.folded.push(c);else f.cards.push(c);
 }
 D.board.cards.forEach(c=>{c.x=c.y=undefined});
 const bw=board.getBoundingClientRect().width||1200;
 // 처음 열면 줄이 판 너비에 맞는다(fit 이 100%). 폰은 줄 너비를 카드 두 장으로 줄여, 처음 배율이 PHONE_K 아래로 내려가지 않게 한다
 const width=Math.max(bw<PHONE_W?Math.round((bw-FIT_PAD)/PHONE_K):900,bw-48);
 TRACK=8+Math.min(8,D.board.links.length>>3);GX=GY=TRACK*2;
 let y=0;REST.y=null;
 for(const f of secs){
  const put=f.cards.filter(spotOf),loose=f.cards.filter(c=>!spotOf(c)).sort((a,b)=>a.id-b.id);   // 들어온 차례: 새 일은 늘 줄 끝, 끝내도 제자리
  const top=HEAD;
  for(const c of put){const[px,py]=spotOf(c);c.x=px;c.y=py}
  const right=Math.max(0,...put.map(c=>c.x+CW)),low=Math.max(0,...put.map(c=>c.y+CH));
  if(f.key==="think"){
   const y0=put.length?Math.max(top,low+GY):top;
   const cols=Math.max(1,Math.min(THINK_COLS,Math.floor((width-2*PAD+GX)/(CW+GX))));   // 판 너비가 900 이상이면 늘 THINK_COLS, 폰은 두 장
   loose.forEach((c,k)=>{c.x=PAD+(k%cols)*(CW+GX);c.y=y0+Math.floor(k/cols)*(CH+GY)});
  }else{
   // 줄 끝에 붙되 판 너비를 넘으면 줄 안에서 다음 줄로 내려간다(줄이 옆으로 끝없이 늘지 않게)
   let x0=Math.max(PAD,right+GX),y=top;
   if(put.length&&x0+CW>width-PAD){x0=PAD;y=Math.max(top,low+GY)}
   let x=x0;
   for(const c of loose){if(x>x0&&x+CW>width-PAD){x=x0;y+=CH+GY}c.x=x;c.y=y;x+=CW+GX}
  }
  const all=f.cards;
  f.w=Math.max(width,PAD+Math.max(0,...all.map(c=>c.x+CW)));
  f.h=f.quiet?HEAD+40:Math.max(top+CH,...all.map(c=>c.y+CH))+PAD;   // 접힌 줄도 쓰고 놓을 자리가 있다
  if(f.key==="think")f.h=Math.max(f.h,HEAD+CH+PAD);
  if(f.quiet&&REST.y==null){REST.y=y;y+=REST_H+GAP}
  f.x=0;f.y=y;y+=f.h+GAP;
  for(const c of all){c.x+=f.x;c.y+=f.y}
 }
 const W=Math.max(...secs.map(f=>f.w));for(const f of secs)f.w=W;
 // '나머지 N' 줄: 조용한 하위의 수. 누르면 머리만 있는 줄로 펴진다
 REST.n=quiet.length;if(REST.y==null)REST.y=y;
 D.board.cards=B.cards;
}
const REST={n:0,y:null},REST_H=40;
// 카드를 틀 안에 놓은 자리. 틀의 머리와 왼쪽 여백 안쪽으로 당기고 10px 에 맞춘다.
const spotIn=(s,x,y)=>[Math.min(100000,Math.max(PAD,Math.round((x-s.x)/10)*10)),Math.min(100000,Math.max(HEAD,Math.round((y-s.y)/10)*10))];
const homeSec=c=>secs.find(s=>s.cards.includes(c));
// 자리 하나를 쓰고 되돌린다. at 이 없으면 그 카드의 자리를 지운다.
const putSpot=(id,at)=>post({op:"spot",id:ROOT,spots:at?{["c"+id]:at}:{},drop:at?[]:["c"+id]});
function heapPush(h,c,s){h.push([c,s]);for(let i=h.length-1,p;i&&h[p=(i-1)>>1][0]>h[i][0];i=p)[h[p],h[i]]=[h[i],h[p]]}
function heapPop(h){
 const top=h[0],end=h.pop();
 if(h.length){h[0]=end;for(let i=0;;){let m=i;for(const k of[2*i+1,2*i+2])if(k<h.length&&h[k][0]<h[m][0])m=k;if(m===i)break;[h[m],h[i]]=[h[i],h[m]];i=m}}
 return top;
}
const ports=b=>[.5,.25,.75].flatMap(t=>{const x=Math.round(b.x+b.w*t),y=Math.round(b.y+b.h*t);return[[b.x+b.w,y,0],[x,b.y+b.h,1],[b.x,y,2],[x,b.y,3]]}).map(([x,y,d],k)=>({x,y,d,k,sx:x+DX[d]*TRACK,sy:y+DY[d]*TRACK}));
function smooth(pts){
 const near=(p,q,r)=>{const n=Math.hypot(p.x-q.x,p.y-q.y)||1;return`${q.x+(p.x-q.x)*r/n},${q.y+(p.y-q.y)*r/n}`};
 let d=`M${pts[0].x},${pts[0].y}`;
 for(let k=1;k+1<pts.length;k++){
  const a=pts[k-1],b=pts[k],c=pts[k+1],r=Math.min(8,Math.hypot(a.x-b.x,a.y-b.y)/2,Math.hypot(c.x-b.x,c.y-b.y)/2);
  d+=` L${near(a,b,r)} Q${b.x},${b.y} ${near(c,b,r)}`;
 }
 const e=pts[pts.length-1];
 return d+` L${e.x},${e.y}`;
}
// 카드와 구역 제목 둘레의 빈 길을 격자로 삼아 짧고 덜 꺾이는 길을 찾는다. 카드 사이 틈의 가운데를 지나므로 카드에 닿지 않는다.
// ponytail: 같은 길을 겹쳐 달리는 것만 막는다. 직각으로 엇갈리는 것은 남고, 줄이려면 엇갈림에도 비용을 매긴다.
// ponytail: 카드 126개에 연결 60개쯤 되면 길이 모자라 겹쳐 달릴 수 있다. 그런 판이 생기면 구역을 여러 줄로 놓는다.
function route(){
 routes=new Map();
 const jobs=drawn().map(l=>({id:l.id,from:l.from,to:l.to,a:boxOf(l.from),b:boxOf(l.to)})).filter(j=>j.a&&j.b);
 if(!jobs.length)return;
 const solid=[...secs.flatMap(s=>s.cards.map(c=>({x:c.x,y:c.y,w:CW,h:c.h||CH}))),...secs.map(s=>({x:s.x,y:s.y,w:s.w,h:LABEL}))];
 const X=new Set,Y=new Set;
 for(const r of solid){X.add(r.x-TRACK);X.add(r.x+r.w+TRACK);Y.add(r.y-TRACK);Y.add(r.y+r.h+TRACK)}
 for(const j of jobs)for(const p of[...ports(j.a),...ports(j.b)]){X.add(p.sx);Y.add(p.sy)}
 const xs=[...X].sort((a,b)=>a-b),ys=[...Y].sort((a,b)=>a-b),W=xs.length,H=ys.length;
 const ix=new Map(xs.map((v,k)=>[v,k])),iy=new Map(ys.map((v,k)=>[v,k])),node=(x,y)=>ix.get(x)+iy.get(y)*W;
 const shut=new Uint8Array(W*H);   // 1: 오른쪽 길이 막힘, 2: 아래쪽 길이 막힘
 for(const r of solid){
  const x0=r.x-SKIN,x1=r.x+r.w+SKIN,y0=r.y-SKIN,y1=r.y+r.h+SKIN;
  for(let j=0;j<H;j++)if(ys[j]>y0&&ys[j]<y1)for(let i=0;i+1<W;i++)if(xs[i]<x1&&xs[i+1]>x0)shut[i+j*W]|=1;
  for(let i=0;i<W;i++)if(xs[i]>x0&&xs[i]<x1)for(let j=0;j+1<H;j++)if(ys[j]<y1&&ys[j+1]>y0)shut[i+j*W]|=2;
 }
 const step=(n,d)=>{
  const i=n%W,j=(n-i)/W;
  if(d===0)return i+1<W&&!(shut[n]&1)?n+1:-1;
  if(d===1)return j+1<H&&!(shut[n]&2)?n+W:-1;
  if(d===2)return i&&!(shut[n-1]&1)?n-1:-1;
  return j&&!(shut[n-W]&2)?n-W:-1;
 };
 const road=(n,d)=>d===0?n*2:d===1?n*2+1:d===2?(n-1)*2:(n-W)*2+1,far=(n,m)=>Math.abs(xs[n%W]-xs[m%W])+Math.abs(ys[(n-n%W)/W]-ys[(m-m%W)/W]);
 const used=new Uint16Array(W*H*2),taken=new Map(),load=(id,p)=>(taken.get(id+"/"+p.k)||0)*TAKEN+(p.k>3?2:0),take=(id,p)=>taken.set(id+"/"+p.k,(taken.get(id+"/"+p.k)||0)+1);
 const lines=[];
 for(const j of jobs){
  const best=new Float64Array(W*H*4).fill(Infinity),back=new Int32Array(W*H*4).fill(-1),heap=[],ends=new Map(ports(j.b).map(p=>[node(p.sx,p.sy),p])),starts=new Map();
  for(const p of ports(j.a)){const s=node(p.sx,p.sy)*4+p.d,c=load(j.from,p);best[s]=c;starts.set(s,p);heapPush(heap,c,s)}
  let last=null,top=Infinity;
  while(heap.length){
   const[c,s]=heapPop(heap);
   if(c>=top)break;
   if(c>best[s])continue;
   const n=s>>2,dir=s&3,e=ends.get(n);
   if(e){const t=c+((e.d+2)%4===dir?0:BEND)+load(j.to,e);if(t<top){top=t;last={s,p:e}}}
   for(let d=0;d<4;d++){
    const m=d===(dir+2)%4?-1:step(n,d);if(m<0)continue;
    const t=c+far(n,m)*(1+CROWD*used[road(n,d)])+(d===dir?0:BEND),u=m*4+d;
    if(t<best[u]){best[u]=t;back[u]=s;heapPush(heap,t,u)}
   }
  }
  if(!last)continue;
  const trail=[];for(let s=last.s;s>=0;s=back[s])trail.unshift(s);
  for(let k=1;k<trail.length;k++)used[road(trail[k-1]>>2,trail[k]&3)]++;
  const first=starts.get(trail[0]);take(j.from,first);take(j.to,last.p);
  const pts=[{x:first.x,y:first.y},...trail.map(s=>{const n=s>>2;return{x:xs[n%W],y:ys[(n-n%W)/W]}}),{x:last.p.x,y:last.p.y}];
  lines.push({id:j.id,pts:pts.filter((p,k)=>!k||k===pts.length-1||(pts[k-1].x===p.x)!==(p.x===pts[k+1].x))});
 }
 // 같은 길을 달리게 된 선은 빈자리를 재서 나란히 벌린다. 카드에 붙은 첫 토막과 끝 토막은 움직이지 않는다.
 const runs=[],kept=[];
 for(const{pts}of lines)for(let k=0;k+1<pts.length;k++){
  const a=pts[k],b=pts[k+1],v=a.x===b.x,u=v?a.y:a.x,w=v?b.y:b.x;
  runs.push({pts,k,v,at:v?a.x:a.y,lo:Math.min(u,w),hi:Math.max(u,w),fix:!k||k+2===pts.length});
 }
 runs.sort((a,b)=>b.fix-a.fix||(b.hi-b.lo)-(a.hi-a.lo));
 const free=(r,at)=>!kept.some(o=>o.v===r.v&&Math.abs(o.at-at)<SPREAD&&r.lo<o.hi&&o.lo<r.hi)&&!solid.some(b=>{
  const[p,q,u,w]=r.v?[b.x,b.x+b.w,b.y,b.y+b.h]:[b.y,b.y+b.h,b.x,b.x+b.w];
  return Math.max(at,r.at)>p-SKIN&&Math.min(at,r.at)<q+SKIN&&r.lo<w&&r.hi>u;   // 옮기며 지나는 자리까지 잰다
 });
 for(const r of runs){
  let at=r.at;
  if(!r.fix)for(let n=0;n<SLOTS;n++){const c=r.at+(n%2?1:-1)*Math.ceil(n/2);if(free(r,c)){at=c;break}}
  for(const p of[r.pts[r.k],r.pts[r.k+1]])if(r.v)p.x=at;else p.y=at;
  kept.push({...r,at});
 }
 for(const{id,pts}of lines)routes.set(id,smooth(pts));
}
function view(){
 world.style.transform=`translate(${V.x}px,${V.y}px) scale(${V.k})`;world.style.setProperty("--k",V.k);
 q("#cvzv").textContent=Math.round(V.k*100)+"%";
 board.style.backgroundPosition=`${V.x}px ${V.y}px`;board.style.backgroundSize=`${24*V.k}px ${24*V.k}px`;
}
function toWorld(cx,cy){const r=board.getBoundingClientRect();return{x:(cx-r.left-V.x)/V.k,y:(cy-r.top-V.y)/V.k}}
// 처음에는 폭에 맞춘다(세로로 긴 프로젝트는 휠로 내린다). '전체 보기'는 높이까지 맞춘다.
// 왼쪽에 붙이는 것은 고치는 칸이 오른쪽 빈자리에 뜨게 하려는 것이다.
function fit(whole){
 if(!secs.length)return;
 const x1=Math.max(...secs.map(s=>s.x+s.w)),y1=Math.max(...secs.map(s=>s.y+s.h)),r=board.getBoundingClientRect();
 if(r.width<120||r.height<120)return;
 const phone=r.width<PHONE_W,pad=phone?FIT_PAD:48;
 // 폰에서 사람이 놓은 카드 때문에 줄이 넓어져도 처음 배율은 PHONE_K 아래로 가지 않는다(오른쪽은 밀어서 본다). '전체 보기'는 그대로 다 맞춘다
 const k=Math.max(phone&&!whole?PHONE_K:ZMIN,Math.min(1,(r.width-pad)/x1,whole?(r.height-80)/y1:1));
 V.k=k;V.x=V.y=pad/2;view();
}
function zoomAt(px,py,nk){touched=true;nk=Math.min(ZMAX,Math.max(ZMIN,nk));V.x=px-(px-V.x)*nk/V.k;V.y=py-(py-V.y)*nk/V.k;V.k=nk;view()}

function node(key,make){let n=pool.get(key);if(!n){n=make();pool.set(key,n);world.append(n)}n.dataset.live="1";return n}
const div=(k,v)=>()=>{const d=document.createElement("div");d.dataset[k]=v;return d};
function headHtml(s){
 const lead=s.lead?`<span class="lead">${s.lead}</span>`:"";
 const counts=s.counts?`<small>${s.counts}</small>`:"";
 const more=s.more?`<a class="more" href="/project/${s.project}">외 ${s.more}개</a>`:"";
 const fold=s.old?`<button type="button" class="cvfold" data-done-of="${s.key}" aria-expanded="${DONE_OPEN.has(s.key)}">완료한 것 ${s.old} ${DONE_OPEN.has(s.key)?'<svg class="i" aria-hidden="true"><use href="#i-chevron-down"/></svg>':'<svg class="i" aria-hidden="true"><use href="#i-chevron-right"/></svg>'}</button>`:"";
 return `<div class="head${s.lead?" meta":""}"><b>${esc(s.title)}</b>${lead}${counts}${more}${fold}</div>`;
}
function paintBoard(){
 layout();
 for(const s of secs){
  const n=node("s"+s.key,div("sec",s.key));
  n.className="sec"+(s.key==="think"?" think":" swim")+(s.quiet?" quiet":"")+(sel&&sel.t==="sec"&&sel.id===s.home&&s.kid?" on":"");
  n.style.left=s.x+"px";n.style.top=s.y+"px";n.style.width=s.w+"px";n.style.height=s.h+"px";
  if(s.lane!=null)n.dataset.lane=s.lane;
  n.innerHTML=`${headHtml(s)}${s.cards.length?"":`<div class="none">${s.quiet?"두 번 눌러 쓰거나 카드를 놓으면 펼쳐져요":s.key==="think"?"빈 곳을 두 번 눌러 메모를 써요":"카드를 끌어다 놓거나 두 번 눌러 써요"}</div>`}`;
 }
 const rb=node("rest",div("rest","1"));rb.hidden=!REST.n;
 rb.className="cvrestrow";rb.style.left="0px";rb.style.top=REST.y+"px";
 rb.innerHTML=`<button type="button" id="cvrest" aria-expanded="${REST_OPEN}">나머지 ${REST.n} ${REST_OPEN?'<svg class="i" aria-hidden="true"><use href="#i-chevron-down"/></svg>':'<svg class="i" aria-hidden="true"><use href="#i-chevron-right"/></svg>'}</button>`;
 for(const c of D.board.cards){
  if(c.x==null)continue;   // 접힌 카드는 그리지 않는다
  const n=node("c"+c.id,div("card",c.id));
  const tone=(isBlocked(c)?" st-blocked":"")+(isLate(c)?" late":"");
  n.className=`card ${c.status==="done"?"done":c.kind}`+(sel&&sel.t==="card"&&sel.id===c.id?" on":"")+tone;
  n.tabIndex=0;n.setAttribute("role","button");n.setAttribute("aria-label",`${kindName(c)}: ${c.title}${isBlocked(c)?" 막힘":""}${isLate(c)?" 기한 지남":""}`);
  n.style.left=c.x+"px";n.style.top=c.y+"px";
  const chk=c.kind==="task"?`<button type="button" class="cvchk" data-check aria-pressed="${c.status==="done"}" aria-label="${c.status==="done"?"다시 열기":"완료"}"></button>`:"";
  n.innerHTML=`${chk}<small>${cardTop(c)}</small><b>${esc(c.title)}</b><i class="h t"></i><i class="h r"></i><i class="h b"></i><i class="h l"></i>`;
 }
 for(const[k,n]of pool){if(n.dataset.live)delete n.dataset.live;else{n.remove();pool.delete(k)}}
 route();drawArrows();
}
function boxOf(id){const s=secs.find(x=>x.kid&&x.home===id);if(s)return s;const c=card(id);return c&&c.x!=null&&{x:c.x,y:c.y,w:CW,h:CH}}   // 접힌 카드는 그리지 않아 상자가 없다
function curve(a,b){
 const ca={x:a.x+a.w/2,y:a.y+a.h/2},cb={x:b.x+b.w/2,y:b.y+b.h/2},dx=cb.x-ca.x,dy=cb.y-ca.y;
 const flat=Math.abs(dx)/(a.w+b.w||1)>=Math.abs(dy)/(a.h+b.h||1);
 const s=flat?{x:dx>0?a.x+a.w:a.x,y:ca.y}:{x:ca.x,y:dy>0?a.y+a.h:a.y},e=flat?{x:dx>0?b.x:b.x+b.w,y:cb.y}:{x:cb.x,y:dy>0?b.y:b.y+b.h};
 const c=Math.max(36,(flat?Math.abs(e.x-s.x):Math.abs(e.y-s.y))/2);
 const c1=flat?`${s.x+(dx>0?c:-c)},${s.y}`:`${s.x},${s.y+(dy>0?c:-c)}`,c2=flat?`${e.x-(dx>0?c:-c)},${e.y}`:`${e.x},${e.y-(dy>0?c:-c)}`;
 return`M${s.x},${s.y} C${c1} ${c2} ${e.x},${e.y}`;
}
function drawArrows(){
 let h="";
 for(const l of drawn()){
  const a=boxOf(l.from),b=boxOf(l.to);if(!a||!b)continue;
  const mine=id=>id===act.id;
  const held=act&&act.type==="card"&&act.moved&&(mine(l.from)||mine(l.to));   // 끄는 동안의 선은 놓으면 다시 찾는다
  const d=held||!routes.has(l.id)?curve(a,b):routes.get(l.id),weak=l.kind==="mention",head=!weak&&l.kind!=="related";   // 관련은 양쪽이 같은 뜻이라 머리를 그리지 않는다
  h+=`<path class="a${weak?" weak":""}${sel&&sel.t==="link"&&sel.id===l.id?" on":""}" d="${d}"${head?' marker-end="url(#cvhead)"':""}/><path class="hit" data-link="${l.id}" d="${d}"/>`;
 }
 if(act&&act.type==="link"){const a=boxOf(act.from);if(a)h+=`<path class="a draft" d="${curve(a,{x:act.wx,y:act.wy,w:0,h:0})}"/>`}
 paths.innerHTML=h;
}
const rowHtml=r=>`<div class="row${sel&&sel.t==="card"&&sel.id===r.id?" on":""}" data-row="${r.id}" data-kind="${esc(r.kind||"task")}" data-version="${r.version||""}" data-title="${esc(r.title)}"><i class="${esc(r.kind||"task")}"></i><div><b>${esc(r.title)}</b><small>${esc(short(r.day))}</small></div></div>`;
function paintLib(){
 const term=q("#cvq").value.trim();
 const hit=term?homes().filter(p=>p.id!==ROOT&&!kid(p.id)&&p.name.includes(term)).slice(0,8):[];
 q("#cvrows").innerHTML=`<h2>인박스 할 일 ${D.inbox.length}</h2>${D.inbox.map(rowHtml).join("")||'<p class="hint">비었어요.</p>'}<div class="gap"></div><h2>프로젝트 없는 작업일지 ${D.logs.length}</h2>${D.logs.map(rowHtml).join("")||'<p class="hint">비었어요.</p>'}`;
 q("#cvfound").innerHTML=hit.map(p=>`<div class="row" data-pull="${p.id}" data-title="${esc(p.name)}"><i class="project"></i><div><b>${esc(p.name)}</b><small>끌어서 여기 하위로 넣기</small></div></div>`).join("")+found.filter(r=>!card(r.id)).map(rowHtml).join("");
 q("#cvnames").innerHTML=homes().map(p=>`<option value="${esc(p.name)}">`).join("");
}
// 카드마다 아직 안 남긴 작업일지 글. 다른 카드, 연결, 프로젝트 칸으로 갔다 와도 남는다(창을 새로 열면 사라진다)
const drafts=new Map();
function stashLog(){const n=q("#cvLog"),id=+pane.dataset.shown;if(!n||!id)return;if(n.value)drafts.set(id,n.value);else drafts.delete(id)}
function paintSide(){
 stashLog();
 side.hidden=!sel;if(!sel)return;
 if(sel.t==="link"){
  const l=D.board.links.find(x=>x.id===sel.id);if(!l){sel=null;return paintSide()}
  const title=v=>kid(v)?kid(v).name:card(v)?card(v).title:"";
  pane.innerHTML=`<div class="ph">${bits(["연결",l.label])}</div><h3>${esc(title(l.from))}</h3><p class="hint"><svg class="i" aria-hidden="true"><use href="#i-arrow-down"/></svg></p><h3>${esc(title(l.to))}</h3>${l.kind==="mention"?'<p class="hint">본문에 쓴 언급이라 본문을 수정하면 사라져요.</p>':'<div class="btns"><button type="button" data-do="cutsel">연결 끊기</button></div>'}`;return;
 }
 if(sel.t==="sec"){
  const k=kid(sel.id);if(!k){sel=null;return paintSide()}
  const mine=D.board.cards.filter(c=>c.project_id===k.id);
  pane.innerHTML=`<div class="ph">${kidLead(k)}</div><h3>${esc(k.name)}</h3>${mine.map(c=>`<div class="lk"><i class="${c.status==="done"?"done":c.kind}"></i><a data-open="${c.id}">${esc(c.title)}</a></div>`).join("")||'<p class="hint">아직 아무것도 없어요.</p>'}
  <a class="solid" href="/canvas/${k.id}">이 프로젝트의 캔버스 열기 ></a><a class="solid" href="/project/${k.id}">프로젝트 페이지 열기 ></a><button type="button" class="solid" data-do="free">하위에서 빼기</button>`;return;
 }
 const c=card(sel.id);if(!c){sel=null;return paintSide()}
 const links=D.board.links.filter(l=>l.from===c.id||l.to===c.id);
 // 같은 카드를 다시 그릴 때는 쓰던 작업일지와 포커스를 옮긴다. 저장할 때마다 칸을 통째로 갈기 때문이다
 const same=+pane.dataset.shown===c.id,log=drafts.get(c.id)||"",at=same&&pane.contains(document.activeElement)?document.activeElement.id:"";
 pane.dataset.shown=c.id;
 pane.innerHTML=`<div class="ph">${esc(kindName(c))}</div>
 <label>제목<input id="cvTitle" value="${esc(c.title)}"></label>
 <label>날짜<span class="dayrow"><input id="cvDay" type="date" value="${esc(c.day||"")}">${c.day?'<button type="button" data-do="noday" title="날짜 지우기" aria-label="날짜 지우기">지우기</button>':""}</span></label>
 <label>프로젝트<input id="cvPlace" list="cvnames" placeholder="인박스" value="${esc(homeName(c.project_id))}"></label>
 <div id="cvbody"></div>
 <div class="sec2">연결 ${links.length}</div>
 ${links.map(l=>{const v=l.from===c.id?l.to:l.from,o=card(v),cut=l.kind==="mention"?"":`<button type="button" data-do="cut" data-link="${l.id}" title="연결 끊기" aria-label="연결 끊기"><svg class="i" aria-hidden="true"><use href="#i-x"/></svg></button>`;
  return`<div class="lk"><i class="${o?(o.status==="done"?"done":o.kind):"project"}"></i><a ${o?`data-open="${v}"`:`data-opens="${v}"`}>${esc(o?o.title:kid(v)?kid(v).name:"")}</a>${cut}</div>`}).join("")}
 ${c.kind==="task"?'<label>작업일지<textarea id="cvLog" placeholder="한 줄 남기기"></textarea></label><button type="button" class="solid" data-do="log">남기기</button>':""}
 <div class="btns">${c.kind==="task"?(c.status==="done"?'<button type="button" data-do="reopen">다시 열기</button>':'<button type="button" data-do="done">완료</button>'):""}<button type="button" data-do="drop">${c.kind==="task"?"취소":"삭제"}</button></div>
 <a class="solid" href="/item/${c.id}">페이지 열기 ></a>`;
 if(log)q("#cvLog").value=log;
 if(at)q("#"+at)?.focus();
 showBody(c.id);
}
async function showBody(id){
 const r=await fetch("/canvas.json?item="+id).catch(()=>null);if(!r||!r.ok)return;
 const b=await r.json(),n=q("#cvbody");
 if(n&&sel&&sel.t==="card"&&sel.id===id)n.textContent=b.body+(b.cut?"...":"");
}
// 묻는 중에 판을 다시 그리면 카드가 제자리로 돌아간다. 그때는 물음도 거둔다. 안 그러면 돌아간 카드를 '옮기기'가 옮겨 버린다.
function paint(){if(asked){asked=null;toast.hidden=true}paintBoard();paintLib();paintSide()}
function pick(s){sel=s;paint();reveal()}
// 칸은 판 위에 뜬다. 고른 것을 가리면 판을 밀고, 닫으면 손대지 않은 판은 제자리로 돌린다.
// 1000px 이하에서는 칸이 아래에서 올라온다(오른쪽 칸 표준). 그때는 판을 위로 민다
const sheet=()=>side.offsetWidth>=root.clientWidth-1;
function reveal(){
 if(!sel){if(!touched)fit();return}
 const b=sel.t!=="link"&&boxOf(sel.id);if(!b)return;
 if(sheet()){const hid=V.y+(b.y+b.h)*V.k+16-(board.clientHeight-side.offsetHeight);if(hid>0){V.y-=hid;view()}return}
 const hid=V.x+(b.x+b.w)*V.k+16-(board.clientWidth-side.offsetWidth);
 if(hid>0){V.x-=hid;view()}
}

// at 은 옮겨 간 틀 안의 자리다. 판 밖(인박스)으로 나가면 자리를 지운다. 되돌리면 프로젝트와 자리가 함께 돌아온다.
function moveCard(c,pid,name,at){
 const{id,kind,version}=c,from=lives(c),was=spotOf(c);sel=sel&&sel.t==="card"&&sel.id===id&&pid==null?null:sel;
 const spot=async()=>{if(at||was)await putSpot(id,at)},unspot=async()=>{if(at||was)await putSpot(id,was)};
 if(onArea(pid)){let made=null;return run("이동 -> "+name,async()=>{if(from!=null)await toProject(id,kind,version,null);made=(await post({op:"area",from:id,to:pid})).link;await spot()},
  async()=>{await post({op:"unlink",link:made});if(from!=null)await toProject(id,kind,version+1,from);await unspot()})}
 if(pid==null&&c.area_link)return run("이동 -> "+name,async()=>{await post({op:"unlink",link:c.area_link});await spot()},async()=>{await post({op:"area",from:id,to:c.area_to||ROOT});await unspot()});
 run("이동 -> "+name,async()=>{await toProject(id,kind,version,pid);await spot()},async()=>{await toProject(id,kind,version+1,from);await unspot()});
}
async function versionOf(id,given){
 if(given)return given;
 const r=await fetch("/canvas.json?item="+id);
 if(!r.ok)throw new Error("down");
 return(await r.json()).version;
}
side.addEventListener("click",e=>{
 const o=e.target.closest("[data-open]");if(o)return pick({t:"card",id:+o.dataset.open});
 const os=e.target.closest("[data-opens]");if(os)return pick({t:"sec",id:+os.dataset.opens});
 const b=e.target.closest("[data-do]");if(!b)return;
 const d=b.dataset.do,c=sel&&sel.t==="card"?card(sel.id):null,id=c&&c.id;
 if(d==="close")return pick(null);
 if(d==="done")run("완료했어요",()=>post({op:"done",id,version:c.version}),()=>post({op:"reopen",id,version:card(id).version}));
 if(d==="reopen")run("다시 열었어요",()=>post({op:"reopen",id,version:c.version}),()=>post({op:"done",id,version:card(id).version}));
 if(d==="drop"){const version=c.version,kind=c.kind;sel=null;run(kind==="task"?"취소했어요":"삭제했어요",()=>post({op:"drop",id,version}),()=>post({op:kind==="task"?"reopen":"restore",id,version:version+1}))}
 if(d==="log"){const v=q("#cvLog").value.trim();if(v)run("작업일지를 남겼어요",async()=>{await post({op:"log",id,request_id:rid(),log:v});drafts.delete(id);const x=q("#cvLog");if(x&&sel&&sel.id===id)x.value=""})}
 if(d==="noday"&&c&&c.day)run("날짜를 지웠어요",()=>setCell(id,"day",null));
 if(d==="free"){const k=kid(sel.id);sel=null;run("하위에서 뺐어요. 프로젝트는 그대로예요",()=>post({op:"unlink",link:k.parent_link}),()=>post({op:"adopt",id:k.id,parent:ROOT}))}
 if(d==="cut"||d==="cutsel"){const l=D.board.links.find(x=>x.id===(d==="cut"?+b.dataset.link:sel.id));if(d==="cutsel")sel=null;run("연결을 끊었어요",()=>post({op:"unlink",link:l.id}),()=>post({op:"link",from:l.from,to:l.to}))}
});
side.addEventListener("change",e=>{
 const c=sel&&sel.t==="card"&&card(sel.id);if(!c)return;
 const t=e.target,id=c.id;
 if(t.id==="cvTitle"&&t.value.trim()){const v=t.value.trim();run("제목을 수정했어요",()=>setCell(id,"title",v))}
 if(t.id==="cvDay"){const v=t.value||null;run("날짜를 수정했어요",()=>setCell(id,"day",v))}
 if(t.id==="cvPlace"){
  const v=t.value.trim(),p=homes().find(x=>x.name===v);if(v&&!p)return;
  moveCard(c,p?p.id:null,p?p.name:"인박스");
 }
});
toast.addEventListener("click",e=>{
 if(e.target.id==="cvundo"){toast.hidden=true;back()}
 if(e.target.id==="cvyes"&&asked){const yes=asked;asked=null;toast.hidden=true;yes()}
 if(e.target.id==="cvno"){asked=null;toast.hidden=true;paint()}
});
q("#cvzi").addEventListener("click",()=>{const r=board.getBoundingClientRect();zoomAt(r.width/2,r.height/2,V.k*1.2)});
q("#cvzo").addEventListener("click",()=>{const r=board.getBoundingClientRect();zoomAt(r.width/2,r.height/2,V.k/1.2)});
q("#cvzf").addEventListener("click",()=>fit(true));
board.addEventListener("click",e=>{
 const k=e.target.closest("[data-check]");
 if(k){const c=card(+k.closest("[data-card]").dataset.card),{id,version}=c;
  // 체크는 끝내기, 끝낸 일의 체크는 다시 열기. Cmd+Z 는 반대로 한다
  return c.status==="done"?run("다시 열었어요",()=>post({op:"reopen",id,version}),()=>post({op:"done",id,version:version+1}))
   :run("완료했어요",()=>post({op:"done",id,version}),()=>post({op:"reopen",id,version:version+1}))}
 const f=e.target.closest("[data-done-of]");if(f){const k=f.dataset.doneOf;DONE_OPEN.has(k)?DONE_OPEN.delete(k):DONE_OPEN.add(k);paint();return}
 if(e.target.closest("#cvrest")){REST_OPEN=!REST_OPEN;paint()}
});
q("#cvq").addEventListener("input",()=>{
 clearTimeout(findT);const term=q("#cvq").value.trim();paintLib();
 if(!term){found=[];return paintLib()}
 findT=setTimeout(async()=>{
  const r=await fetch("/canvas.json?q="+encodeURIComponent(term)).catch(()=>null);
  if(r&&r.ok&&q("#cvq").value.trim()===term){found=(await r.json()).found.filter(x=>(x.kind==="task"&&x.status!=="cancelled")||x.kind==="note");paintLib()}
 },250);
});
board.addEventListener("wheel",e=>{e.preventDefault();const r=board.getBoundingClientRect();if(e.ctrlKey||e.metaKey)zoomAt(e.clientX-r.left,e.clientY-r.top,V.k*Math.exp(-e.deltaY/250));else{touched=true;V.x-=e.deltaX;V.y-=e.deltaY;view()}},{passive:false});
new ResizeObserver(()=>{if(!touched&&!act){paintBoard();fit()}}).observe(board);
let openedAt=0;
function openNew(cx,cy,t){
 clearTimeout(pickT);   // 첫 누름이 칸을 열면 두 번째 누름을 칸이 가로챈다
 if(t.closest("[data-card],.cvzoom,#cvnewbox,.head")||Date.now()-openedAt<600)return;   // 손가락 두 번 누르기 뒤에 브라우저가 dblclick 을 또 보내도 한 번만 연다
 const r=board.getBoundingClientRect(),w=toWorld(cx,cy),s=secAt(w.x,w.y);
 if(!s)return;   // 생각 공간이나 줄 안에서만 쓴다
 openedAt=Date.now();
 const home=s.home;freshBox.hidden=false;
 freshBox.style.left=Math.max(8,Math.min(cx-r.left,r.width-freshBox.offsetWidth-8))+"px";   // 폰에서도 칸이 판 밖으로 나가지 않게
 fresh.value="";freshBox.style.top=cy-r.top+"px";fresh.dataset.home=home;
 fresh.dataset.at=JSON.stringify(spotIn(s,w.x,w.y));fresh.dataset.quiet=s&&s.quiet?"1":"";
 q("#cvnewday").value="";newKind("note");fresh.focus();
}
board.addEventListener("dblclick",e=>openNew(e.clientX,e.clientY,e.target));
fresh.addEventListener("keydown",e=>{
 e.stopPropagation();
 if(e.key==="Escape"){freshBox.hidden=true;return}
 if(e.key!=="Enter"||e.isComposing)return;
 const v=fresh.value.trim(),home=+fresh.dataset.home,at=JSON.parse(fresh.dataset.at);freshBox.hidden=true;if(!v)return;
 if(fresh.dataset.quiet)WOKE.add(home);   // 접혀 있던 줄에 쓰면 그 줄을 편다
 const day=q("#cvnewday").value,body=NEWKIND==="task"?{op:"add",request_id:rid(),title:v,project_id:home,...(day?{day}:{})}:{op:"note",request_id:rid(),log:v,tags:["메모"],project_id:home};
 run(NEWKIND==="task"?"할 일을 추가했어요":"메모를 추가했어요",async()=>{const out=await post(body);sel={t:"card",id:out.item.id};await putSpot(out.item.id,at)}).then(reveal);
});
fresh.addEventListener("blur",e=>{if(!fresh.value.trim()&&!freshBox.contains(e.relatedTarget))freshBox.hidden=true});
freshBox.addEventListener("click",e=>{const b=e.target.closest("[data-newkind]");if(b){newKind(b.dataset.newkind);fresh.focus()}});
q("#cvnewday").addEventListener("keydown",e=>{e.stopPropagation();if(e.key==="Enter"){e.preventDefault();fresh.focus()}if(e.key==="Escape")freshBox.hidden=true});
addEventListener("keydown",e=>{
 const typing=!!document.activeElement.closest?.("input,textarea,select,[contenteditable]");
 if((e.metaKey||e.ctrlKey)&&e.key==="z"&&!typing){e.preventDefault();back()}
 if(e.key==="Escape"&&asked){asked=null;toast.hidden=true;paint();return}   // '옮기기/취소' 물음은 Esc 로도 거둔다
 if(e.key==="Escape"&&sel&&!typing)pick(null);
 if(e.key==="Enter"&&!typing&&!e.isComposing&&document.activeElement.dataset.card)pick({t:"card",id:+document.activeElement.dataset.card});
});

function light(n,cls){if(lit&&lit.n===n)return;if(lit)lit.n.classList.remove(lit.cls);lit=n?{n,cls}:null;if(n)n.classList.add(cls)}
function hint(e,text,sub){ghost.hidden=false;ghost.style.left=e.clientX+"px";ghost.style.top=e.clientY+"px";ghost.innerHTML=`${esc(text)}<small>${esc(sub)}</small>`}
const over=(e,s)=>{const u=document.elementFromPoint(e.clientX,e.clientY);return!!(u&&u.closest(s))};
const overLib=e=>over(e,"#cvlib"),onBoard=e=>over(e,"#cvboard");
// 판 위의 손가락들. 둘이 되면 집기(pinch)다: 하던 끌기는 거두고(카드는 제자리로), 손가락을 다 뗄 때까지 다른 동작을 받지 않는다
const fingers=new Map();let pinch=null,mute=false,holdT=0,lastTap=null;
function startPinch(){
 clearTimeout(holdT);clearTimeout(pickT);lastTap=null;
 if(act){const a=act;act=null;ghost.hidden=true;light(null);board.classList.remove("panning");root.classList.remove("lifting");if(a.n)a.n.classList.remove("lifted");if(stale){D=stale;stale=null}paint()}
 const[p1,p2]=[...fingers.values()],r=board.getBoundingClientRect();
 pinch={d:Math.hypot(p1.x-p2.x,p1.y-p2.y)||1,k:V.k,wx:((p1.x+p2.x)/2-r.left-V.x)/V.k,wy:((p1.y+p2.y)/2-r.top-V.y)/V.k};
 mute=true;touched=true;
}
// 두 손가락 사이 거리만큼 키우고, 처음 두 손가락 가운데 있던 곳이 지금 가운데를 따라온다(벌리면서 밀 수 있다)
function movePinch(){
 const[p1,p2]=[...fingers.values()],r=board.getBoundingClientRect();
 const k=Math.min(ZMAX,Math.max(ZMIN,pinch.k*Math.hypot(p1.x-p2.x,p1.y-p2.y)/pinch.d));
 V.k=k;V.x=(p1.x+p2.x)/2-r.left-pinch.wx*k;V.y=(p1.y+p2.y)/2-r.top-pinch.wy*k;view();
}
// 손가락으로 길게 누르면 카드(왼쪽 목록 줄)를 든다. 들기 전에 밀면 판이 움직이거나 목록이 넘어간다
function arm(a){if(act!==a||a.moved)return;a.armed=true;if(a.n)a.n.classList.add("lifted");root.classList.add("lifting");navigator.vibrate?.(10)}
addEventListener("pointerdown",e=>{
 const touch=e.pointerType==="touch";
 if(touch&&e.target.closest("#cvboard")){fingers.set(e.pointerId,{x:e.clientX,y:e.clientY});if(fingers.size===2)return startPinch()}
 if(mute)return;
 if(e.button||e.target.closest(".cvzoom,#cvnewbox,a.pr,a.more,[data-done-of],#cvrest,[data-check]"))return;
 const t=e.target,row=t.closest("[data-row]"),pull=t.closest("[data-pull]");
 if(row||pull){const n=row||pull,a=act={type:row?"row":"pull",id:+(row?row.dataset.row:pull.dataset.pull),kind:n.dataset.kind,version:+n.dataset.version||0,title:n.dataset.title,sx:e.clientX,sy:e.clientY,moved:false,n,touch,armed:!touch};
  if(touch)holdT=setTimeout(()=>arm(a),HOLD);return}
 if(!t.closest("#cvboard"))return;
 // 손가락은 브라우저가 뒤따라 마우스 누름을 흉내 낸다. 카드를 눌러 아래 칸이 손가락 밑에 올라오면 그 누름이 칸의 글 칸에 커서를 넣어 자판이 뜬다
 if(touch)e.preventDefault();
 board.focus({preventScroll:true});
 const w=toWorld(e.clientX,e.clientY),dot=t.closest(".h"),cn=t.closest("[data-card]"),hit=t.closest(".hit"),sn=t.closest("[data-sec]"),s=sn&&secs.find(x=>x.key===sn.dataset.sec);
 if(dot&&cn){e.preventDefault();act={type:"link",from:+cn.dataset.card,wx:w.x,wy:w.y};drawArrows();return}
 if(cn){const c=card(+cn.dataset.card),a=act={type:"card",id:c.id,ox:w.x-c.x,oy:w.y-c.y,sx:e.clientX,sy:e.clientY,vx:V.x,vy:V.y,moved:false,n:cn,touch,armed:!touch||!!sel&&sel.t==="card"&&sel.id===c.id};
  if(!a.armed)holdT=setTimeout(()=>arm(a),HOLD);return}
 if(hit)return pick({t:"link",id:+hit.dataset.link});
 act={type:"pan",sx:e.clientX,sy:e.clientY,vx:V.x,vy:V.y,moved:false,touch,sec:s&&s.kid&&!s.quiet?s.home:null};board.classList.add("panning");
});
addEventListener("pointermove",e=>{
 if(fingers.has(e.pointerId))fingers.set(e.pointerId,{x:e.clientX,y:e.clientY});
 if(pinch){if(fingers.size>=2)movePinch();return}
 if(!act)return;
 const w=toWorld(e.clientX,e.clientY),far=Math.hypot(e.clientX-(act.sx??e.clientX),e.clientY-(act.sy??e.clientY))>(act.touch?10:4);
 // 들기 전에 손가락이 움직였다: 판 위 카드면 판을 밀고, 왼쪽 목록이면 목록이 넘어가게 둔다
 if(act.touch&&!act.armed&&act.type!=="pan"&&far){clearTimeout(holdT);if(act.type!=="card"){act=null;return}act={type:"pan",sx:act.sx,sy:act.sy,vx:act.vx,vy:act.vy,moved:false,touch:true};board.classList.add("panning")}
 if(act.touch&&!act.armed&&act.type!=="pan")return;
 if(act.type==="pan"){if(far){act.moved=true;touched=true}if(act.moved){V.x=act.vx+e.clientX-act.sx;V.y=act.vy+e.clientY-act.sy;view()}return}
 if(act.type==="link"){
  act.wx=w.x;act.wy=w.y;
  const u=document.elementFromPoint(e.clientX,e.clientY),c=u&&u.closest("[data-card]"),sn=u&&u.closest("[data-sec]"),s=sn&&secs.find(x=>x.key===sn.dataset.sec);
  if(c&&+c.dataset.card!==act.from)light(c,"target");else if(s&&s.kid&&!c)light(sn,"over");else light(null);
  return drawArrows();
 }
 if(act.type==="card"){
  if(far&&!act.moved){act.moved=true;act.n.classList.add("lifted");root.classList.add("lifting")}
  if(!act.moved)return;
  const c=card(act.id);c.x=w.x-act.ox;c.y=w.y-act.oy;act.n.style.left=c.x+"px";act.n.style.top=c.y+"px";drawArrows();
  const s=onBoard(e)&&secAt(c.x+CW/2,c.y+CH/2),lib=overLib(e);
  if(lib){light(q("#cvlib"),"over");hint(e,c.title.slice(0,24),"이동 -> 인박스")}
  else if(s&&s.home!==c.project_id){light(pool.get("s"+s.key),"over");hint(e,c.title.slice(0,24),"이동 -> "+s.title)}
  else{light(null);ghost.hidden=true}
  return;
 }
 if(far)act.moved=true;if(!act.moved)return;
 const on=onBoard(e),s=on&&act.type==="row"?secAt(w.x,w.y):null,home=s?s.home:ROOT;
 light(s?pool.get("s"+s.key):null,"over");
 hint(e,act.title.slice(0,24),!on?"":act.type==="pull"?"여기 하위로 넣기":"이동 -> "+homeName(home));
});
function finish(e){
 const a=act;act=null;
 board.classList.remove("panning");root.classList.remove("lifting");ghost.hidden=true;light(null);
 if(a.n)a.n.classList.remove("lifted");
 const w=toWorld(e.clientX,e.clientY),on=onBoard(e);
 if(a.type==="pan"){if(a.moved)return;
  if(a.touch){const now=Date.now(),two=lastTap&&now-lastTap.t<TAP2&&Math.hypot(e.clientX-lastTap.x,e.clientY-lastTap.y)<30;
   lastTap=two?null:{t:now,x:e.clientX,y:e.clientY};if(two)return openNew(e.clientX,e.clientY,e.target)}
  if(a.sec){if(asked)paint();clearTimeout(pickT);pickT=setTimeout(()=>pick({t:"sec",id:a.sec}),250)}else pick(null);return}
 if(a.type==="link"){
  const u=document.elementFromPoint(e.clientX,e.clientY),c=u&&u.closest("[data-card]"),sn=u&&u.closest("[data-sec]"),s=sn&&secs.find(x=>x.key===sn.dataset.sec);
  const to=c&&+c.dataset.card!==a.from?+c.dataset.card:!c&&s&&s.kid?s.home:null;
  drawArrows();if(to==null)return;
  if(D.board.links.some(l=>(l.from===a.from&&l.to===to)||(l.from===to&&l.to===a.from)))return say("이미 연결돼 있어요");
  let made=null;
  return run("연결했어요",async()=>{made=(await post({op:"link",from:a.from,to})).link},()=>post({op:"unlink",link:made}));
 }
 if(a.type==="card"){
  if(!a.moved)return pick({t:"card",id:a.id});
  const c=card(a.id),s=on&&secAt(c.x+CW/2,c.y+CH/2),home=homeSec(c);
  if(overLib(e)&&c.project_id!=null)return ask("인박스로 뺄까요?",()=>moveCard(c,null,"인박스"));
  if(s&&s.home!==c.project_id){const at=spotIn(s,c.x,c.y);return ask(`'${s.title}'(으)로 옮길까요?`,()=>{if(s.quiet)WOKE.add(s.home);moveCard(c,s.home,s.title,at)})}
  if(!on||!home||!s)return paint();   // 생각 공간과 줄 밖에 놓으면 제자리로 돌아간다
  if(s!==home){paint();return say(c.kind==="task"?"할 일은 줄에 서요. 메모로 바꾸려면 카드를 눌러요":"메모는 생각 공간에 서요. 할 일로 바꾸려면 카드를 눌러요")}   // 프로젝트 판: 두 틀의 소속이 같다
  // 제 틀 안이나 빈 곳에 놓으면 자리만 남는다. 다른 것은 아무것도 바뀌지 않는다
  const at=spotIn(home,c.x,c.y),was=spotOf(c);
  return run("",()=>putSpot(c.id,at),()=>putSpot(c.id,was));
 }
 if(!a.moved)return a.type==="row"&&card(a.id)?pick({t:"card",id:a.id}):undefined;
 if(!on)return;
 if(a.type==="pull"){let made=null;return run(a.title+" 프로젝트를 하위로 넣었어요",async()=>{made=(await post({op:"adopt",id:a.id,parent:ROOT})).link},()=>post({op:"unlink",link:made}))}
 const s=secAt(w.x,w.y),home=s?s.home:ROOT,f=secs.find(x=>x.key===frameFor(a.kind,home))||s||secs[0],at=spotIn(f,w.x-CW/2,w.y-CH/2);let v=a.version;
 if(onArea(home)){let made=null;return run("이동 -> "+homeName(home),async()=>{made=(await post({op:"area",from:a.id,to:home})).link;await putSpot(a.id,at)},async()=>{await post({op:"unlink",link:made});await putSpot(a.id)})}
 run("이동 -> "+homeName(home),async()=>{v=await versionOf(a.id,a.version);await toProject(a.id,a.kind,v,home);await putSpot(a.id,at)},async()=>{await toProject(a.id,a.kind,v+1,null);await putSpot(a.id)});
}
// 집기를 끝낸 손가락은 다른 동작이 되지 않는다. 다 떼야 다음 누름을 받는다
function letGo(e){clearTimeout(holdT);const was=mute;fingers.delete(e.pointerId);if(fingers.size<2)pinch=null;if(!fingers.size)mute=false;return was}
addEventListener("pointerup",e=>{if(letGo(e))return;if(act){finish(e);if(stale&&!act){D=stale;stale=null;paint()}}});
// 든 줄을 끄는 동안에는 목록이 넘어가지 않게 한다(줄은 세로 넘기기를 허락해 둔다)
addEventListener("touchmove",e=>{if(act&&act.touch&&act.armed)e.preventDefault()},{passive:false});
addEventListener("contextmenu",e=>{if(act&&act.touch||fingers.size)e.preventDefault()});   // 길게 누르기에 메뉴가 뜨지 않게
board.addEventListener("gesturestart",e=>e.preventDefault());   // 사파리가 페이지를 확대하지 않게
addEventListener("pointercancel",e=>{if(letGo(e))return;act=null;if(stale){D=stale;stale=null}ghost.hidden=true;light(null);board.classList.remove("panning");root.classList.remove("lifting");paint()});
// 옆 칸에 치는 중이거나 쓰던 작업일지가 있으면 다시 받지 않는다. 다시 그리면 아직 안 보낸 글이 사라진다
const typing=()=>side.contains(document.activeElement)&&document.activeElement.matches("input,textarea")||!!q("#cvLog")?.value;
const fresh1=()=>{if(!document.hidden&&!act&&!asked&&freshBox.hidden&&!typing())load().catch(()=>{})};
document.addEventListener("visibilitychange",fresh1);   // 1분마다 다시 받지는 않는다(끄는 손을 방해하지 않게): 창으로 돌아올 때만
paint();view();fit();
})();
