// 글 칸 도우미. 그림 다루기(읽는 화면의 그림 메뉴, 고치는 칸 아래 그림 줄). 줄 앞 「/」 명령, 「[[」 이름 잇기와 「[[이름#」 제목 고르기, 수식($…$, $$…$$) 안의 「\」 명령, ⌘B·⌘I·⌘E(코드)·⌘⇧X(취소선), 글을 골라 둔 ⌘K, Tab·Shift+Tab 들여쓰기, 그림 넣기(붙여넣기·「그림」 단추·「/그림」), Alt+↑↓ 줄 옮기기, Alt+Shift+↑↓ 줄 복제, 번호 목록 번호 다시 매기기, 새 글 칸의 미리보기, 폰 자판 위 서식 줄. Enter 로 목록 잇기, 고른 글에 주소 붙여 링크 만들기. 노트 본문의 할 일 상자 누르기와 코드 블록 「복사」 단추.
// 본문은 지금처럼 마크다운 글로만 저장한다. 웹에서 붙인 글도 마크다운으로 바꿔 넣는다. 이 파일은 입력칸의 글자만 바꾸고, 저장은 edit.js 가 한다.
(()=>{
// 노트·일정의 본문 칸, 작업일지·노트 남기기 칸, 편집기의 본문 칸. 고르개는 시험의 가짜 DOM 도 읽는 모양만 쓴다
const field=t=>!!(t?.matches?.("textarea")&&t.closest("form.iedit,form.log,form.note,form.editor")&&(t.matches("textarea[name=body]")||t.closest("form.log,form.note")));
const z=n=>String(n).padStart(2,"0");
const today=()=>{const d=new Date();return `${d.getFullYear()}-${z(d.getMonth()+1)}-${z(d.getDate())}`};
// [이름, 찾는 말, 커서 앞에 넣을 글, 커서 뒤에 넣을 글]
const CMDS=[["제목","heading h 제목","## ",""],["할 일","todo task 할일 체크","- [ ] ",""],["목록","list bullet 목록","- ",""],
 ["번호 목록","ol number 번호","1. ",""],["인용","quote 인용","> ",""],["알림 상자","callout 콜아웃 알림 메모","> [!note] ",""],["팁 상자","tip callout 팁 알림","> [!tip] ",""],["주의 상자","warning caution callout 주의 경고 알림","> [!warning] ",""],["접는 문단","fold toggle details 접기 토글 펼치기","> [!note]- ","\n> "],
 ["숫자 칸","stats number kpi 숫자 칸 통계 지표","> [!stats]\n> - **","** 이름\n> - **0** 이름"],["단 나누기","cols columns 단 나누기 두 단 칼럼","> [!cols]\n> ","\n> ---\n> 오른쪽 단"],["카드 묶음","cards gallery 카드 묶음 갤러리","> [!cards]\n> - **","** 설명\n> - **제목** 설명"],["진행 순서","steps timeline 진행 순서 단계 차례","> [!steps]\n> 1. ","\n> 2. 다음 단계"],["보드","board kanban 보드 칸반 상태 묶기","> [!board] 상태\n> | 할 일 | 상태 |\n> |---|---|\n> | "," | 할 일 |"],["양식 표","type table database 양식 틀 표 항목 데이터베이스","> [!type] ",""],["카드로 보는 표","gallery table cards 카드 표 갤러리 사진","> [!gallery]\n> | 사진 | 이름 | 설명 |\n> |---|---|---|\n> |  | "," |  |"],
 ["코드","code 코드","```\n","\n```"],["표","table 표","| 칸 | 칸 |\n|---|---|\n| "," |  |"],["구분선","hr rule 구분선 줄","---\n",""],["형광펜","highlight mark 형광펜 강조","==","=="],["각주","footnote 각주 주석 설명","[^1]: ",""],
 ["오늘 날짜","date today 날짜 오늘","",""],["연결","link 연결 링크","[[",""],["수식","math tex 수식","$","$"],["수식 줄","mathblock display 수식 줄 블록","$$\n","\n$$"],["그림","image img photo picture 그림 사진","",""],["파일","file attach pdf doc 파일 첨부 문서","",""]];
// 수식 안에서 「\」 뒤에 권하는 명령. 이름:보이는 글:뒤에 붙일 글. 그리는 쪽(mathml.rs)이 모두 알아야 한다(그쪽 시험이 이 줄을 읽는다)
const TEX="frac:분수:{}{} sqrt:√:{} sum:∑: int:∫: prod:∏: lim:극한: infty:∞: alpha:α: beta:β: gamma:γ: delta:δ: epsilon:ϵ: theta:θ: lambda:λ: mu:μ: pi:π: sigma:σ: phi:ϕ: omega:ω: Delta:Δ: Sigma:Σ: Omega:Ω: times:×: cdot:⋅: div:÷: pm:±: le:≤: ge:≥: ne:≠: approx:≈: to:→: Rightarrow:⇒: in:∈: subset:⊂: cup:∪: cap:∩: forall:∀: exists:∃: partial:∂: nabla:∇: cdots:⋯: mathbb:ℝ:{} text:글:{} hat:모자:{} vec:벡터:{} bar:윗줄:{} left:괄호:( begin:행렬:{pmatrix} textcolor:색:{red}{}";
// 커서가 수식 안인가. 앞쪽 「$$」 가 홀수거나, 이 줄의 「$」 가 홀수다
const inMath=(v,end)=>{const b=v.slice(0,end);if((b.split("$$").length-1)%2)return true;return(b.slice(b.lastIndexOf("\n")+1).replace(/\\\$|\$\$/g,"").split("$").length-1)%2===1};
let box=null,st=null,seq=0,wait=0,who=null;
// 본문의 「@」: 사람, 장소, 영역, 거래처, 프로젝트를 골라 [[#번호|이름]] 으로 넣는다. 후보는 화면 서버에서 한 번 받아 둔다.
// 원고 편집기(data-op 가 ms- 로 시작)에서는 끈다. 소설 인물은 자료집 시트를 쓴다
const WHO_WORD={person:"사람",place:"장소",area:"영역",client:"거래처",project:"프로젝트"};
const whoList=async()=>{if(who)return who;try{const r=await fetch("/canvas.json?who=1",{cache:"no-store"});who=r.ok?((await r.json()).who||[]):[]}catch{who=[]}return who};
const atOk=ta=>!String(ta.closest("form")?.dataset?.op||"").startsWith("ms-");
const pane=()=>{if(box)return box;box=document.createElement("ul");box.id="cmenu";box.className="cmenu";box.setAttribute("role","listbox");box.hidden=true;
 // 「그림」 은 파일 고르는 창을 띄워야 해서 누름이 끝난 click 에서 고른다(손가락 pointerdown 은 브라우저가 창을 열어 주지 않는다)
 box.addEventListener("pointerdown",e=>{e.preventDefault();const li=e.target.closest("li[data-n]");if(li&&st){st.at=+li.dataset.n;if(!st.items[st.at].file)pick()}});
 box.addEventListener("click",e=>{const li=e.target.closest("li[data-n]");if(li&&st?.items[+li.dataset.n]?.file){st.at=+li.dataset.n;pick()}});document.body.append(box);return box};
const close=()=>{if(st?.ta){st.ta.setAttribute("aria-expanded","false");st.ta.removeAttribute("aria-activedescendant")}st=null;if(box)box.hidden=true};
// 입력칸 안 커서의 화면 자리. 같은 모양의 숨은 칸에 커서 앞 글자를 넣고 그 끝을 잰다
const caret=(ta,pos)=>{const cs=getComputedStyle(ta),m=document.createElement("div"),s=document.createElement("span");
 for(const p of ["boxSizing","width","borderTopWidth","borderLeftWidth","paddingTop","paddingRight","paddingBottom","paddingLeft","fontFamily","fontSize","fontWeight","fontStyle","lineHeight","letterSpacing","wordSpacing","tabSize","textIndent","textTransform"])m.style[p]=cs[p];
 m.style.position="absolute";m.style.visibility="hidden";m.style.whiteSpace="pre-wrap";m.style.overflowWrap="break-word";m.style.top="0";m.style.left="-9999px";
 m.textContent=ta.value.slice(0,pos);s.textContent="\u200b";m.append(s);document.body.append(m);
 const r=ta.getBoundingClientRect(),lh=parseFloat(cs.lineHeight)||parseFloat(cs.fontSize)*1.5,
  x=r.left+(parseFloat(cs.borderLeftWidth)||0)+s.offsetLeft-ta.scrollLeft,y=r.top+(parseFloat(cs.borderTopWidth)||0)+s.offsetTop-ta.scrollTop;
 m.remove();return{x:Math.min(Math.max(x,r.left),r.right),y,lh}};
const paint=()=>{const b=pane();if(!st)return close();
 b.textContent="";
 if(!st.items.length){const li=document.createElement("li");li.className="none";li.textContent=st.kind==="head"?(st.all?"고를 제목이 없어요":"제목을 찾는 중이에요"):st.kind==="link"?(st.q?"찾는 중이거나 일치하는 항목이 없어요":"연결할 항목 이름을 입력하세요"):"일치하는 명령이 없어요";b.append(li)}
 st.items.forEach((it,n)=>{const li=document.createElement("li");li.id="cm"+n;li.dataset.n=n;li.setAttribute("role","option");li.setAttribute("aria-selected",String(n===st.at));
  const t=document.createElement("span");t.textContent=it.label;li.append(t);if(it.hint){const h=document.createElement("span");h.className="hint";h.textContent=it.hint;li.append(h)}b.append(li)});
 b.hidden=false;st.ta.setAttribute("aria-controls","cmenu");st.ta.setAttribute("aria-expanded","true");
 if(st.items.length)st.ta.setAttribute("aria-activedescendant","cm"+st.at);else st.ta.removeAttribute("aria-activedescendant");
 const c=caret(st.ta,st.from),w=b.offsetWidth,h=b.offsetHeight,vw=innerWidth,vv=view(),vh=(vv?vv.offsetTop+vv.height:innerHeight)-fbh();
 b.style.left=Math.max(8,Math.min(c.x,vw-w-8))+"px";b.style.top=(c.y+c.lh+h+8>vh&&c.y-h-4>0?c.y-h-4:c.y+c.lh+4)+"px";
 const o=b.querySelector("[aria-selected=true]");if(o){if(o.offsetTop<b.scrollTop)b.scrollTop=o.offsetTop;else if(o.offsetTop+o.offsetHeight>b.scrollTop+b.clientHeight)b.scrollTop=o.offsetTop+o.offsetHeight-b.clientHeight}};
// 바꿀 자리를 고르고 글을 넣는다. execCommand 로 넣어야 되돌리기(⌘Z)가 산다
const put=(ta,a,b,text,ca,cb)=>{ta.focus();ta.setSelectionRange(a,b);let ok=false;try{ok=text!==""&&document.execCommand("insertText",false,text)}catch{}
 if(!ok||ta.value.slice(a,a+text.length)!==text){ta.setRangeText(text,a,b,"end");ta.dispatchEvent(new Event("input",{bubbles:true}))}ta.setSelectionRange(ca,cb??ca)};
const titleOk=t=>!/[\[\]|\n]/.test(t);
const pick=()=>{if(!st||!st.items.length)return close();const it=st.items[st.at],{ta,from}=st,end=ta.selectionStart;close();
 if(it.tex){const[n,,tail]=it.tex,open=tail.indexOf("{}");put(ta,from,end,"\\"+n+tail,from+n.length+1+(open<0?tail.length:open+1));return}
 if(it.file){put(ta,from,end,"",from);return it.file==="doc"?chooseDoc(ta):choose(ta)}
 if(it.cmd){const[,,pre,post]=it.cmd,before=it.cmd[0]==="오늘 날짜"?today():pre;put(ta,from,end,before+post,from+before.length);return}
 if(it.who){const text=`[[#${it.who[0]}|${it.who[1]}]]`;put(ta,from,end,text,from+text.length);return}
 const tail=ta.value.slice(end,end+2)==="]]"?"":"]]",text=it.ref+tail;put(ta,from,end,text,from+it.ref.length+2)};
// 친 글과 이름이 앞부분부터 맞는 것이 먼저, 8개까지. 맞는 것이 없으면 창을 닫는다(「@인스타아이디」 같은 글을 막지 않는다)
const lookWho=async(ta,from,q)=>{const n=++seq,all=await whoList();if(n!==seq||!st||st.ta!==ta||st.from!==from)return;
 const w=q.normalize("NFC").toLowerCase(),late=x=>x[1].toLowerCase().startsWith(w)?0:1;
 const hit=all.filter(x=>String(x[1]).toLowerCase().includes(w)).sort((a,b)=>late(a)-late(b)).slice(0,8);
 if(!hit.length)return close();
 st.items=hit.map(x=>({label:x[1],hint:WHO_WORD[x[2]]||"",who:[x[0],String(x[1]).replace(/[\[\]|\n]/g," ").trim()]}));st.at=Math.min(st.at,st.items.length-1);paint()};
const look=async(ta,from,q)=>{const n=++seq;let found=[];
 if(q){const r=await fetch("/canvas.json?q="+encodeURIComponent(q),{cache:"no-store"}).then(r=>r.ok?r.json():null).catch(()=>null);found=(r&&r.found)||[]}
 if(n!==seq||!st||st.ta!==ta||st.from!==from)return;
 const many=t=>found.filter(x=>x.title===t).length>1;
 st.items=found.slice(0,8).map(x=>{const t=String(x.title||"").trim(),plain=t&&titleOk(t)&&!many(t);
  return{label:t||"#"+x.id,hint:x.kind==="task"?"할 일":x.kind==="project"?"프로젝트":x.kind==="event"?"일정":"노트",ref:plain?t:`#${x.id}|${t.replace(/[\[\]|\n]/g," ").trim()||x.id}`}});
 st.at=Math.min(st.at,Math.max(0,st.items.length-1));paint()};
// 「[[이름#」 뒤: 그 노트의 제목들을 한 번 받아 두고(/canvas.json?heads=), 친 글로 거른다. 고르면 [[이름#제목]] 이 된다
const sift=()=>{const w=st.q.toLowerCase();st.items=(st.all||[]).filter(t=>t.toLowerCase().includes(w)).slice(0,8).map(t=>({label:t,hint:"제목",ref:t}));st.at=Math.min(st.at,Math.max(0,st.items.length-1));paint()};
const lookHeads=async(ta,from,name)=>{const n=++seq,r=await fetch("/canvas.json?heads="+encodeURIComponent(name),{cache:"no-store"}).then(r=>r.ok?r.json():null).catch(()=>null);
 if(n!==seq||!st||st.ta!==ta||st.kind!=="head"||st.from!==from)return;st.all=(r&&r.heads)||[];sift()};
// 커서 앞 글자를 보고 창을 열거나 닫는다
const scan=ta=>{const end=ta.selectionStart;if(end!==ta.selectionEnd)return close();
 const before=ta.value.slice(0,end),start=before.lastIndexOf("\n")+1,line=before.slice(start);
 const h=/\[\[([^\[\]|\n#]{1,80})#([^\[\]|\n#]{0,60})$/.exec(before);
 if(h&&h[1].trim()){const from=end-h[2].length,q=h[2].trim(),again=st&&st.ta===ta&&st.kind==="head"&&st.from===from;
  if(again){st.q=q;return sift()}clearTimeout(wait);st={ta,kind:"head",from,items:[],at:0,q};paint();return void lookHeads(ta,from,h[1].trim())}
 const l=/\[\[([^\[\]|\n#]{0,40})$/.exec(before);
 if(l){const from=end-l[1].length,q=l[1].trim(),again=st&&st.ta===ta&&st.kind==="link"&&st.from===from;
  if(!again)st={ta,kind:"link",from,items:[],at:0};if(again&&st.q===q)return;st.q=q;if(!again)paint();clearTimeout(wait);wait=setTimeout(()=>look(ta,from,q),q?150:0);return}
 const a=/(?:^|\s)@([^\s@\[\]|#]{0,20})$/.exec(line);
 if(a&&atOk(ta)&&!inMath(ta.value,end)){const from=end-a[1].length-1,q=a[1],again=st&&st.ta===ta&&st.kind==="who"&&st.from===from;
  if(!again)st={ta,kind:"who",from,items:[],at:0};if(again&&st.q===q)return;st.q=q;return void lookWho(ta,from,q)}
 const x=/\\([A-Za-z]{1,14})$/.exec(line);
 if(x&&inMath(ta.value,end)){const q=x[1],low=q.toLowerCase(),items=TEX.split(" ").map(s=>s.split(":")).filter(s=>s[0].toLowerCase().startsWith(low)).sort((a,b)=>(b[0]===q)-(a[0]===q)).slice(0,8).map(s=>({label:"\\"+s[0],hint:s[1],tex:s}));
  if(!items.length||(items.length===1&&items[0].tex[0]===q&&!items[0].tex[2]))return close();
  const from=end-q.length-1,at=st&&st.kind==="tex"&&st.ta===ta?Math.min(st.at,items.length-1):0;st={ta,kind:"tex",from,items,at,q};return paint()}
 const c=/^([ \t]*)\/([^\s\/]{0,12})$/.exec(line);
 if(c){const q=c[2].toLowerCase(),items=CMDS.filter(x=>!q||x[0].includes(q)||x[1].includes(q)).map(x=>({label:x[0],hint:x[0]==="오늘 날짜"?today():x[0]==="그림"?"사진":x[0]==="파일"?"PDF, 문서 등":x[2].split("\n")[0].trim(),cmd:x,file:x[0]==="그림"?"pic":x[0]==="파일"?"doc":""}));
  if(!items.length)return close();const from=start+c[1].length,at=st&&st.kind==="cmd"&&st.ta===ta?Math.min(st.at,items.length-1):0;
  st={ta,kind:"cmd",from,items,at,q};return paint()}
 close()};
// 고른 글을 감싸거나, 이미 감싸였으면 푼다
const wrap=(ta,l,r,caretAt)=>{const a=ta.selectionStart,b=ta.selectionEnd,v=ta.value,inner=v.slice(a,b);
 if(v.slice(a-l.length,a)===l&&v.slice(b,b+r.length)===r&&!caretAt)return put(ta,a-l.length,b+r.length,inner,a-l.length,b-l.length);
 const pos=caretAt?a+l.length+inner.length+caretAt:a+l.length;put(ta,a,b,l+inner+r,pos,caretAt?pos:pos+inner.length)};
document.addEventListener("input",e=>{if(field(e.target))scan(e.target)});
document.addEventListener("keydown",e=>{const ta=e.target;if(!field(ta)||e.isComposing)return;
 if(st&&st.ta===ta){const k=e.key,stop=()=>{e.preventDefault();e.stopPropagation()};
  if(k==="ArrowDown"||k==="ArrowUp"){stop();const n=st.items.length;if(n){st.at=(st.at+(k==="ArrowDown"?1:n-1))%n;paint()}return}
  if((k==="Enter"||k==="Tab")&&!e.metaKey&&!e.ctrlKey&&!e.shiftKey&&st.items.length){stop();return pick()}
  if(k==="Escape"){stop();return close()}}
 if(!e.metaKey&&!e.ctrlKey&&!e.altKey&&e.key?.length===1&&"*_`~=".includes(e.key)&&ta.selectionStart!==ta.selectionEnd){e.preventDefault();e.stopPropagation();return wrap(ta,e.key,e.key)}
 if(!(e.metaKey||e.ctrlKey)||e.altKey)return;
 const code=e.code||"";
 // ⌘⇧X: 고른 글을 「~~」 로 감싸 취소선. Shift 가 붙은 다른 조합은 브라우저에 둔다
 if(e.shiftKey){if(code==="KeyX"){e.preventDefault();e.stopPropagation();wrap(ta,"~~","~~")}return}
 if(code==="KeyB"){e.preventDefault();e.stopPropagation();return wrap(ta,"**","**")}
 if(code==="KeyI"){e.preventDefault();e.stopPropagation();return wrap(ta,"*","*")}
 if(code==="KeyE"){e.preventDefault();e.stopPropagation();return wrap(ta,"`","`")}
 if(code==="KeyK"&&ta.selectionStart!==ta.selectionEnd){e.preventDefault();e.stopPropagation();return wrap(ta,"[","]()",-1)}},true);
document.addEventListener("click",e=>{if(st&&e.target!==st.ta&&!box?.contains(e.target))close()});
document.addEventListener("focusout",e=>{if(st&&e.target===st.ta)setTimeout(()=>{if(st&&document.activeElement!==st.ta)close()},0)});
addEventListener("resize",close);addEventListener("scroll",e=>{if(st&&!box?.contains(e.target))close()},true);
// Alt+↑/↓: 줄(고른 줄들)을 위아래로 옮긴다. 목록 항목은 안쪽에 들여 쓴 줄을 달고 같은 깊이의 이웃 항목과 자리를 바꾼다.
// 깊이가 다른 이웃(부모 쪽)으로는 넘어가지 않는다. 글자만 바꾸고 저장은 하지 않는다
const LI=/^[ \t]*([-*+]|\d+[.)])[ \t]/,ind=s=>/^[ \t]*/.exec(s)[0].replace(/\t/g,"    ").length;
// 번호 목록의 번호 다시 매기기. k 줄이 든 목록(같은 깊이, 빈 줄이나 다른 글 전까지)을 start 부터 차례로 고친다. 바뀐 줄이 있으면 true.
// 번호가 모두 같은 목록(1. 1. 1.)은 일부러 그렇게 쓴 것이라 두고, 구분 글자(. 또는 ))와 안쪽 줄은 그대로 둔다
const OL=/^([ \t]*)(\d{1,9})([.)])(?=[ \t])/;
const span=(ls,k)=>{if(!OL.test(ls[k]??""))return null;const d=ind(ls[k]),edge=s=>!s.trim()||ind(s)<d||(ind(s)===d&&!OL.test(s));
 let i=k,j=k;while(i>0&&!edge(ls[i-1]))i--;while(j+1<ls.length&&!edge(ls[j+1]))j++;
 const at=[];for(let x=i;x<=j;x++)if(ind(ls[x])===d&&OL.test(ls[x]))at.push(x);return at};
const first=(ls,k)=>{const at=span(ls,k);return at?+OL.exec(ls[at[0]])[2]:null};
const renum=(ls,k,start)=>{const at=span(ls,k);if(!at||at.length<2||start==null)return false;
 const ns=at.map(x=>OL.exec(ls[x])[2]);if(ns.every(n=>n===ns[0]))return false;let hit=false;
 at.forEach((x,n)=>{const m=OL.exec(ls[x]),l=m[1]+(start+n)+m[3]+ls[x].slice(m[0].length);if(l!==ls[x]){ls[x]=l;hit=true}});return hit};
// 옛 줄들을 새 줄들로 바꾼다(줄 수는 같다). 달라진 줄만 한 번에 넣어 되돌리기 한 번으로 돌아온다.
// 커서는 k 줄의 칸 ca·cb 에 두되, 그 줄의 번호 자릿수가 달라졌으면(was 가 옛 모양) 그만큼 민다
const swap=(ta,ls,nl,k,ca,cb,was)=>{let lo=0,hi=ls.length-1;while(lo<hi&&ls[lo]===nl[lo])lo++;while(hi>lo&&ls[hi]===nl[hi])hi--;
 const off=(l,n)=>l.slice(0,n).reduce((s,x)=>s+x.length+1,0),d=nl[k].length-was.length,w=(OL.exec(was)||[""])[0].length,
  col=c=>Math.min(nl[k].length,c>=w?Math.max(0,c+d):c),base=off(nl,k);
 put(ta,off(ls,lo),off(ls,hi)+ls[hi].length,nl.slice(lo,hi+1).join("\n"),base+col(ca),base+col(cb))};
const move=(ta,dir)=>{const v=ta.value,ls=v.split("\n"),offs=[];let o=0;for(const l of ls){offs.push(o);o+=l.length+1}
 const at=p=>{let i=offs.length-1;while(offs[i]>p)i--;return i},a=ta.selectionStart,b=ta.selectionEnd;
 let i=at(a),j=at(b>a&&v[b-1]==="\n"?b-1:b);const list=i===j&&LI.test(ls[i]),d=ind(ls[i]);
 if(list)while(j+1<ls.length&&ls[j+1].trim()&&ind(ls[j+1])>d)j++;
 let p,q;
 if(dir<0){if(i===0)return;q=p=i-1;if(list){if(!ls[p].trim())return;while(p>0&&ls[p].trim()&&ind(ls[p])>d)p--;if(!ls[p].trim()||ind(ls[p])!==d)return}}
 else{if(j+1>=ls.length)return;p=q=j+1;if(list){if(!ls[p].trim()||ind(ls[p])!==d)return;while(q+1<ls.length&&ls[q+1].trim()&&ind(ls[q+1])>d)q++}}
 const mine=ls.slice(i,j+1),other=ls.slice(p,q+1),from=Math.min(i,p),to=Math.max(j,q),
  text=(dir<0?[...mine,...other]:[...other,...mine]).join("\n"),len=other.join("\n").length+1,delta=dir<0?-len:len;
 const nl=ls.slice(),k=i+(dir<0?-other.length:other.length);nl.splice(from,to-from+1,...text.split("\n"));
 if(list&&renum(nl,k,first(ls,i)))return swap(ta,ls,nl,k,a-offs[i],b-offs[i],ls[i]);
 put(ta,offs[from],offs[to]+ls[to].length,text,a+delta,b+delta)};
document.addEventListener("keydown",e=>{const ta=e.target;if(!field(ta)||e.isComposing||!e.altKey||e.metaKey||e.ctrlKey||e.shiftKey)return;
 if(e.key!=="ArrowUp"&&e.key!=="ArrowDown")return;e.preventDefault();e.stopPropagation();close();move(ta,e.key==="ArrowUp"?-1:1)},true);
// Alt+Shift+↑/↓: 줄(고른 줄들)을 복제한다. ↓ 는 아래에 복사본을 두고 커서가 복사본으로 가고, ↑ 는 커서가 위쪽(원래 자리)에 남는다.
// 번호 목록 줄이면 목록 번호를 다시 매긴다. 맥에서 이 조합의 원래 일(문단 끝까지 고르기)은 글 칸 안에서는 하지 않는다. 한글을 조합하던 중이면 손대지 않는다
const dup=(ta,dir)=>{const v=ta.value,ls=v.split("\n"),a=ta.selectionStart,b=ta.selectionEnd,i=lineAt(v,a),j=lineAt(v,b>a&&v[b-1]==="\n"?b-1:b),n=j-i+1;
 const nl=[...ls.slice(0,j+1),...ls.slice(i,j+1),...ls.slice(j+1)],to=dir>0?n:0;
 if(OL.test(ls[i]))renum(nl,i+to,first(ls,i));
 // 바뀐 줄 범위: 앞쪽은 번호를 다시 매긴 줄까지, 뒤쪽은 복제한 줄 뒤로 번호가 바뀐 줄까지
 let lo=0,e=ls.length-1;while(lo<i&&ls[lo]===nl[lo])lo++;while(e>j&&ls[e]===nl[e+n])e--;
 const off=(l,k)=>l.slice(0,k).reduce((s,x)=>s+x.length+1,0),ka=lineAt(v,a),kb=lineAt(v,b),
  pos=(k,c)=>{const was=ls[k],now=nl[k+to],w=(OL.exec(was)||[""])[0].length;return off(nl,k+to)+Math.min(now.length,c>=w?Math.max(0,c+now.length-was.length):c)};
 put(ta,off(ls,lo),off(ls,e)+ls[e].length,nl.slice(lo,e+n+1).join("\n"),pos(ka,a-off(ls,ka)),pos(kb,b-off(ls,kb)))};
document.addEventListener("keydown",e=>{const ta=e.target;if(!field(ta)||e.isComposing||!e.altKey||!e.shiftKey||e.metaKey||e.ctrlKey)return;
 if(e.key!=="ArrowUp"&&e.key!=="ArrowDown")return;e.preventDefault();e.stopPropagation();close();dup(ta,e.key==="ArrowUp"?-1:1)},true);
// 줄을 지워 줄 수가 줄면(줄째 지우기, 줄 맨 앞의 지우기) 커서 자리의 번호 목록을 다시 매긴다. 줄 안의 글자만 지울 때는 손대지 않는다.
// 시작 번호는 지우기 전과 뒤 목록의 첫 번호 가운데 작은 쪽이다(첫 항목을 지워도, 두 목록이 붙어도 앞 번호부터 이어진다)
let cut=null;
const lineAt=(v,p)=>v.slice(0,p).split("\n").length-1;
document.addEventListener("beforeinput",e=>{const ta=e.target;cut=null;if(!field(ta)||!String(e.inputType).startsWith("delete"))return;
 const ls=ta.value.split("\n");cut={ta,n:ls.length,start:first(ls,lineAt(ta.value,ta.selectionStart))??first(ls,lineAt(ta.value,ta.selectionEnd))}});
document.addEventListener("input",e=>{const ta=e.target,c=cut;cut=null;if(!c||c.ta!==ta||e.isComposing||!String(e.inputType).startsWith("delete"))return;
 const ls=ta.value.split("\n");if(ls.length>=c.n)return;const p=ta.selectionStart,l=lineAt(ta.value,p),k=OL.test(ls[l])?l:l+1,nl=ls.slice();
 const f=first(ls,k);if(f==null||!renum(nl,k,c.start==null?f:Math.min(c.start,f)))return;const col=p-ls.slice(0,l).reduce((s,x)=>s+x.length+1,0);swap(ta,ls,nl,l,col,col,ls[l])});
// Tab: 줄(고른 줄들)을 들여 쓰고, Shift+Tab 으로 내어 쓴다. 목록 항목은 안쪽에 들여 쓴 줄을 달고 움직인다.
// 들이는 폭은 윗 항목의 표시 폭(「- 」 2칸, 「1. 」 3칸)이라 바로 그 항목의 아래 목록이 되고, 내어 쓰면 부모 항목의 깊이로 간다. 목록이 아니면 2칸.
// 번호 목록은 옮긴 쪽과 남은 쪽의 번호를 다시 매긴다. 글자만 바꾸고 저장은 하지 않는다. 바꾼 게 없으면 false
const MK=/^[ \t]*((?:[-*+]|\d+[.)])[ \t]+)/;
const count=(nl,k,one)=>{const at=span(nl,k);if(!at)return;const ns=at.map(x=>OL.exec(nl[x])[2]);if(at.length>1&&ns.every(n=>n===ns[0]))return;
 const start=one&&at[0]===k?1:+ns[0];at.forEach((x,n)=>{const m=OL.exec(nl[x]);nl[x]=m[1]+(start+n)+m[3]+nl[x].slice(m[0].length)})};
const dent=(ta,dir)=>{const v=ta.value,ls=v.split("\n"),a=ta.selectionStart,b=ta.selectionEnd,i=lineAt(v,a),e=lineAt(v,b>a&&v[b-1]==="\n"?b-1:b);
 const list=LI.test(ls[i]),d=ind(ls[i]);let j=e,n=2,p=i-1;
 if(i===e&&list)while(j+1<ls.length&&ls[j+1].trim()&&ind(ls[j+1])>d)j++;
 if(list&&dir>0){while(p>=0&&ls[p].trim()&&ind(ls[p])>d)p--;if(p>=0&&LI.test(ls[p])&&ind(ls[p])===d)n=MK.exec(ls[p])[1].length;else p=-1}
 if(list&&dir<0){while(p>=0&&(!ls[p].trim()||ind(ls[p])>=d))p--;if(p>=0&&LI.test(ls[p]))n=d-ind(ls[p])}
 const nl=ls.slice();
 for(let x=i;x<=j;x++){if(!ls[x].trim()&&i!==j)continue;nl[x]=dir>0?" ".repeat(n)+ls[x]:ls[x][0]==="\t"?ls[x].slice(1):ls[x].slice(Math.min(n,/^ */.exec(ls[x])[0].length))}
 if(list){count(nl,i,dir>0);if(dir>0&&p>=0)count(nl,p);if(dir<0&&j+1<nl.length&&ind(nl[j+1])===d)count(nl,j+1,true)}
 let lo=0,hi=ls.length-1;while(lo<hi&&ls[lo]===nl[lo])lo++;while(hi>lo&&ls[hi]===nl[hi])hi--;if(ls[lo]===nl[lo])return false;
 const off=(l,k)=>l.slice(0,k).reduce((s,x)=>s+x.length+1,0),col=c=>Math.max(0,c-off(ls,i)+nl[i].length-ls[i].length);
 const one=i===e,sa=one?off(nl,i)+col(a):off(nl,i),sb=one?off(nl,i)+col(b):off(nl,e)+nl[e].length;
 put(ta,off(ls,lo),off(ls,hi)+ls[hi].length,nl.slice(lo,hi+1).join("\n"),sa,sb);return true};
// 한글을 조합하던 중이면 글자가 정해진 다음에 들인다. Shift+Tab 은 내어 쓸 게 없으면 원래대로 앞 칸으로 간다(글쇠만으로 칸을 벗어나는 길)
document.addEventListener("keydown",e=>{const ta=e.target;if(e.key!=="Tab"||e.defaultPrevented||!field(ta)||e.altKey||e.metaKey||e.ctrlKey)return;
 const dir=e.shiftKey?-1:1,stop=()=>{e.preventDefault();e.stopPropagation()};close();
 if(e.isComposing){stop();let done=false;const run=()=>{if(!done){done=true;dent(ta,dir)}};ta.addEventListener("compositionend",()=>setTimeout(run,0),{once:true});return void setTimeout(run,80)}
 if(dent(ta,dir)||dir>0)stop()},true);
// 그림 붙여넣기·끌어다 놓기. 그림을 /image 로 올리고 커서 자리에 「![그림](/img/번호)」 를 넣는다. 본문에는 그 글자만 남는다.
// 올리는 동안은 「![올리는 중 n…]()」 자리 표시를 두었다가 바꾼다(지웠으면 넣지 않는다). 글이 함께 든 붙여넣기(표 계산 앱 등)는 글로 둔다.
// 2MB 를 넘거나 받지 않는 종류(HEIC·BMP 등)는 브라우저가 읽을 수 있으면 줄여서 다시 담는다. 바이트는 16진 글자로 보낸다(서버 쪽 약속)
const IMG_MAX=2097152,IMG_OK=["image/png","image/jpeg","image/gif","image/webp"];let up=0;
const hexOf=buf=>{const b=new Uint8Array(buf),h=[];for(let i=0;i<256;i++)h.push(i.toString(16).padStart(2,"0"));
 let out="";for(let i=0;i<b.length;i+=8192){let part="";for(let j=i,e=Math.min(b.length,i+8192);j<e;j++)part+=h[b[j]];out+=part}return out};
const fit=async f=>{if(f.size<=IMG_MAX&&IMG_OK.includes(f.type))return f;let bmp;try{bmp=await createImageBitmap(f)}catch{return null}
 for(const[side,type,q]of[[2400,"image/webp",.85],[1600,"image/jpeg",.8]]){const k=Math.min(1,side/Math.max(bmp.width,bmp.height)),c=document.createElement("canvas");
  c.width=Math.max(1,Math.round(bmp.width*k));c.height=Math.max(1,Math.round(bmp.height*k));const g=c.getContext("2d");
  if(type==="image/jpeg"){g.fillStyle="#fff";g.fillRect(0,0,c.width,c.height)}g.drawImage(bmp,0,0,c.width,c.height);
  const out=await new Promise(r=>c.toBlob(r,type,q));if(out&&out.size<=IMG_MAX&&IMG_OK.includes(out.type))return out}
 return null};
const tell=(ta,msg)=>{const s=ta.hidden?ta.closest("form")?.querySelector(".said"):null;if(s)return void(s.textContent=msg);ta.setCustomValidity(msg);ta.reportValidity();setTimeout(()=>ta.setCustomValidity(""),4000)};
// 자리 표시를 글로 바꾼다. 칸을 이미 벗어났으면(고치는 칸은 그때 저장된다) 글자를 바꾸고 저장을 다시 맡긴다
const swapMark=(ta,mark,text)=>{const at=ta.value.indexOf(mark);if(at<0)return;const end=at+mark.length,d=text.length-mark.length,mv=p=>p<=at?p:p>=end?p+d:at+text.length;
 if(document.activeElement===ta)return put(ta,at,end,text,mv(ta.selectionStart),mv(ta.selectionEnd));
 ta.setRangeText(text,at,end,"preserve");ta.dispatchEvent(new Event("input",{bubbles:true}));if(!ta.closest("form.iedit"))return;
 const go=n=>ta.sending&&n?setTimeout(()=>go(n-1),500):ta.dispatchEvent(new Event("engram:commit",{bubbles:true}));go(6)};
const sendPics=async(ta,files)=>{for(const f of files){const mark=`![올리는 중 ${++up}...]()`,a=ta.selectionStart;put(ta,a,ta.selectionEnd,mark,a+mark.length);
 let msg="그림을 올리지 못했어요. 잠시 뒤 다시 해 보세요";
 try{const pic=await fit(f);if(!pic)msg="그림이 너무 크거나 읽을 수 없는 종류예요(한 장 2MB까지)";
  else{const r=await fetch("/image",{method:"POST",cache:"no-store",headers:{"X-Engram-Edit":"1","Content-Type":"application/json"},body:JSON.stringify({mime:pic.type,hex:hexOf(await pic.arrayBuffer())})}),j=await r.json().catch(()=>null);
   if(r.ok&&/^\/img\/\d+$/.test(j?.url||"")){swapMark(ta,mark,`![그림](${j.url})`);continue}
   if(j?.error==="view_only"||j?.error==="edit_off")msg="이 기기에서는 그림을 올릴 수 없어요";else if(j?.field==="size")msg="그림이 너무 커요(한 장 2MB까지)"}}catch{}
 swapMark(ta,mark,"");tell(ta,msg)}};
const isPic=f=>f.type.startsWith("image/")&&f.type!=="image/svg+xml",pics=dt=>[...(dt?.files||[])].filter(isPic);
// 일반 파일(PDF·문서·표 등). /file 로 바이트 그대로 올리고 커서 자리에 「[이름](/file/번호)」 를 넣는다. 한 개 10MB 까지, 줄이지 않는다.
// 이름은 머리글(X-Engram-Name)에 퍼센트로 적어 보낸다. 링크 글에 들어갈 수 없는 [ ] 는 ( ) 로 바꿔 보인다(내려받는 이름은 그대로)
const DOC_MAX=10485760;
const sendDocs=async(ta,files)=>{for(const f of files){const mark=`[올리는 중 ${++up}...]()`,a=ta.selectionStart;put(ta,a,ta.selectionEnd,mark,a+mark.length);
 let msg="파일을 올리지 못했어요. 잠시 뒤 다시 해 보세요";
 try{if(!f.size)msg="빈 파일은 넣을 수 없어요";else if(f.size>DOC_MAX)msg="파일이 너무 커요(한 개 10MB까지)";
  else{const r=await fetch("/file",{method:"POST",cache:"no-store",headers:{"X-Engram-Edit":"1","Content-Type":"application/octet-stream","X-Engram-Name":encodeURIComponent(f.name||"파일"),"X-Engram-Type":f.type||""},body:f}),j=await r.json().catch(()=>null);
   if(r.ok&&/^\/file\/\d+$/.test(j?.url||"")){swapMark(ta,mark,`[${String(j.name||f.name).replace(/\[/g,"(").replace(/\]/g,")").replace(/[\r\n]/g," ")}](${j.url})`);continue}
   if(j?.error==="view_only"||j?.error==="edit_off")msg="이 기기에서는 파일을 올릴 수 없어요";else if(j?.field==="size")msg="파일이 너무 커요(한 개 10MB까지)";else if(j?.field==="name")msg="파일 이름을 읽을 수 없어요"}}catch{}
 swapMark(ta,mark,"");tell(ta,msg)}};
// 붙여넣기·끌어다 놓기: 그림은 그림으로, 나머지 파일은 파일로 넣는다
const sendAll=(ta,dt)=>{const all=[...(dt?.files||[])],ps=all.filter(isPic),ds=all.filter(f=>!isPic(f));if(ps.length)sendPics(ta,ps);if(ds.length)sendDocs(ta,ds)};
document.addEventListener("paste",e=>{const ta=e.target,dt=e.clipboardData;if(!field(ta)||!dt?.files?.length||dt.getData("text/plain"))return;e.preventDefault();close();sendAll(ta,dt)});
document.addEventListener("dragover",e=>{if(field(e.target)&&[...(e.dataTransfer?.types||[])].includes("Files"))e.preventDefault()});
document.addEventListener("drop",e=>{const ta=e.target;if(!field(ta)||!e.dataTransfer?.files?.length)return;e.preventDefault();ta.focus();close();sendAll(ta,e.dataTransfer)});
// 「그림」 단추와 「/그림」 명령: 파일 고르는 창(폰은 사진첩·카메라)을 띄워 고른 그림을 붙여넣기와 같은 길로 올린다. 숨은 고르개 하나를 돌려 쓴다.
// 고르는 사이 고치는 칸이 닫혔으면(칸을 벗어나면 저장된다) 마지막 커서 자리에 넣고 저장을 다시 맡긴다(swapMark)
let pin=null,pta=null;
const choose=ta=>{if(!pin){pin=document.createElement("input");pin.type="file";pin.accept="image/*";pin.multiple=true;pin.hidden=true;pin.tabIndex=-1;pin.setAttribute("aria-hidden","true");
  pin.addEventListener("change",()=>{const t=pta,n=pin.files.length,fs=pics(pin);pin.value="";pta=null;if(!t?.isConnected)return;if(fs.length){close();sendPics(t,fs)}else if(n)tell(t,"그림 파일만 넣을 수 있어요")});
  document.body.append(pin)}
 pta=ta;pin.click()};
// 「파일」 단추와 「/파일」 명령: 종류를 가리지 않는 고르개. 그림을 고르면 그림으로 넣는다
let din=null,dta=null;
const chooseDoc=ta=>{if(!din){din=document.createElement("input");din.type="file";din.multiple=true;din.hidden=true;din.tabIndex=-1;din.setAttribute("aria-hidden","true");
  din.addEventListener("change",()=>{const t=dta,fs=[...din.files];din.value="";dta=null;if(!t?.isConnected||!fs.length)return;close();sendAll(t,{files:fs})});
  document.body.append(din)}
 dta=ta;din.click()};
// 글 칸 아래 단추 줄. 「그림」·「파일」 은 모든 글 칸에 단다. 누를 때 글 칸의 포커스를 뺏지 않는다(고치는 칸이 닫히지 않게)
// 새 글 칸(노트 남기기·작업일지·편집기)에는 「미리보기」 도 단다. 지금 적은 글을 /preview 로 보내 본문 화면과 같은 변환기로 그린 걸 보여 준다.
// 글은 저장하지 않는다. 고치는 칸(form.iedit)은 칸을 벗어나면 저장되어 읽기 모양이 바로 그 미리보기라 「미리보기」 는 달지 않는다
const PV="form.log,form.note,form.editor";
const pvHtml=async text=>{try{const r=await fetch("/preview",{method:"POST",cache:"no-store",headers:{"X-Engram-Edit":"1","Content-Type":"application/json"},body:JSON.stringify({text})});return r.ok?(await r.json()).html:null}catch{return null}};
document.addEventListener("focusin",e=>{const ta=e.target;if(!field(ta)||ta.bar?.isConnected)return;
 const f=ta.closest(PV),bar=document.createElement("span"),pb=document.createElement("button");bar.className="cbar";ta.bar=bar;
 pb.type="button";pb.className="picb";pb.textContent="그림";pb.setAttribute("aria-label","그림 넣기");
 pb.addEventListener("pointerdown",e=>e.preventDefault());pb.addEventListener("click",()=>choose(ta));
 const db=document.createElement("button");db.type="button";db.className="docb";db.textContent="파일";db.setAttribute("aria-label","파일 넣기");
 db.addEventListener("pointerdown",e=>e.preventDefault());db.addEventListener("click",()=>chooseDoc(ta));
 if(!f){bar.append(pb,db);return void ta.after(bar)}
 const b=document.createElement("button"),v=document.createElement("div");b.type="button";b.className="pvb";b.textContent="미리보기";b.setAttribute("aria-pressed","false");
 v.className="pv md";v.hidden=true;v.tabIndex=-1;v.setAttribute("aria-label","미리보기");ta.after(v);v.after(bar);bar.append(b,pb,db);
 b.addEventListener("click",async()=>{if(!v.hidden){v.hidden=true;ta.hidden=false;b.textContent="미리보기";b.setAttribute("aria-pressed","false");return ta.focus()}
  b.disabled=true;const html=await pvHtml(ta.value);b.disabled=false;if(html==null)return void(b.textContent="미리볼 수 없어요 | 다시");
  v.innerHTML=html||'<p class="m">쓴 글이 없어요</p>';ta.hidden=true;v.hidden=false;b.textContent="계속 쓰기";b.setAttribute("aria-pressed","true");v.focus()});
 // 있는 노트 편집기는 저장해도 그 자리에 머문다(노트 4-2). 보던 미리보기를 닫지 않는다
 f.addEventListener("submit",()=>{if(f.matches(".ned[data-id]"))return;v.hidden=true;ta.hidden=false;b.textContent="미리보기";b.setAttribute("aria-pressed","false")})});
// 터치 화면에서는 상자(13px) 둘레 44px 안을 눌러도 상자를 누른 것으로 본다. 링크나 단추가 아닌 자리를 눌렀을 때만이고, 가장 가까운 상자 하나를 누른다
const TOUCH=matchMedia("(pointer:coarse),(max-width:1199px)");
document.addEventListener("click",e=>{const va=TOUCH.matches&&e.target?.closest?.(".val.md");if(!va||e.target.closest("a,summary,button,input"))return;
 const far=b=>{const r=b.getBoundingClientRect();return Math.max(Math.abs(e.clientX-r.left-r.width/2),Math.abs(e.clientY-r.top-r.height/2))};
 const b=[...va.querySelectorAll("li.task>input[data-line]:not([disabled])")].sort((x,y)=>far(x)-far(y))[0];
 if(!b||far(b)>22)return;e.preventDefault();e.stopPropagation();b.click()},true);
// 노트 본문의 할 일 상자. 상자가 원문 줄 번호(data-line)를 들고 있다. 그 줄의 [ ]/[x] 만 바꿔 본문 칸으로 저장한다.
// 화면에서 줄이 원문과 맞지 않으면 덮어쓰지 않고 새로 받는다
document.addEventListener("click",e=>{const b=e.target?.closest?.("input[data-line]");if(!b||!b.closest(".val.md"))return;e.stopPropagation();
 const ta=b.closest(".val")?.nextElementSibling;if(!ta?.matches?.("textarea[name=body]")||ta.sending||ta.locked||b.disabled){e.preventDefault();return}
 const ls=ta.value.split("\n"),n=+b.dataset.line,m=/^([ \t]*[-*+][ \t]+\[)([ xX])\]/.exec(ls[n]??"");
 if(!m||(m[2]!==" ")===b.checked){e.preventDefault();return location.reload()}
 ls[n]=m[1]+(b.checked?"x":" ")+ls[n].slice(m[1].length+1);ta.value=ls.join("\n");b.disabled=true;
 ta.dispatchEvent(new Event("engram:commit",{bubbles:true}))},true);
// 그림 다루기(2026-12-14). 읽는 화면(.val.md)의 그림을 누르면 작은 메뉴가 뜬다: 크기(작게·보통·크게·꽉 차게), 위로·아래로, 크게 보기, 커버로, 지우기, 설명.
// 단추는 본문의 「![설명|크기](/img/번호)」 글자만 고쳐 본문 칸으로 저장한다(할 일 상자와 같은 길). 본문 문법은 그대로다.
// 화면의 그림과 원문의 그림 글자가 차례로 맞지 않으면(코드 안 글자 등) 고치지 않고 크게 보기만 한다. 고칠 수 없는 화면의 그림은 누르면 바로 크게 본다.
// ponytail: 위로·아래로는 그림이 혼자 한 줄일 때만 되고, 빈 줄로 나뉜 덩어리 하나를 넘는다(연달은 그림 줄끼리는 자리를 바꾼다). 문단 안 그림은 글 칸에서 옮긴다
const PIC=/!\[([^\]\n]*)\]\(\/img\/(\d{1,18})\)/g,SIZES=[["작게","25%"],["보통","50%"],["크게","75%"],["꽉 차게","100%"]];
// 설명 뒤 마지막 「|」(「\|」 는 아님) 다음은 크기다(mdhtml.rs 의 image 와 같다)
const cutAlt=s=>{let k=s.length;do k=s.lastIndexOf("|",k-1);while(k>0&&s[k-1]==="\\");return k<0?[s,""]:[s.slice(0,k),s.slice(k+1)]};
const picText=(alt,size,id)=>`![${alt.replace(/\\?\|/g,"\\|")}${size?"|"+size:""}](/img/${id})`;
// 원문의 그림 글자들. 코드 울타리와 `코드` 안은 그림으로 그려지지 않아 뺀다. a·b 는 글자 자리, k 는 줄, solo 는 혼자 한 줄
const picsIn=v=>{const out=[];let o=0,on=null;v.split("\n").forEach((l,k)=>{const f=/^[ \t]*(`{3,}|~{3,})(.*)$/.exec(l);
 if(f){if(!on)on=f[1];else if(f[1][0]===on[0]&&f[1].length>=on.length&&!f[2].trim())on=null}
 else if(!on)for(const m of l.matchAll(PIC)){if((l.slice(0,m.index).split("`").length-1)%2)continue;const[alt,size]=cutAlt(m[1]);
  out.push({a:o+m.index,b:o+m.index+m[0].length,alt,size,id:m[2],k,solo:l.trim()===m[0]})}
 o+=l.length+1});return out};
const picDrop=(v,p)=>{if(!p.solo)return v.slice(0,p.a)+v.slice(p.b);const ls=v.split("\n");ls.splice(p.k,1);
 if(p.k<ls.length&&!ls[p.k].trim()&&!(ls[p.k-1]??"").trim())ls.splice(p.k,1);return ls.join("\n")};
const picMove=(v,p,dir)=>{if(!p.solo)return null;const ls=v.split("\n"),i=p.k,line=ls[i],j=i+dir,blank=x=>!ls[x].trim();
 if(j<0||j>=ls.length)return null;
 if(picsIn(ls[j]).some(x=>x.solo)){ls[i]=ls[j];ls[j]=line;return ls.join("\n")}
 if(dir<0){let e=i-1;while(e>=0&&blank(e))e--;if(e<0)return null;let s=e;while(s>0&&(!blank(s-1)||fenced(ls,s)))s--;
  const after=ls.slice(i+1);return[...ls.slice(0,s),line,"",...ls.slice(s,e+1),...(after.length&&after[0].trim()?ls.slice(e+1,i):[]),...after].join("\n")}
 let s=i+1;while(s<ls.length&&blank(s))s++;if(s>=ls.length)return null;let e=s;while(e+1<ls.length&&(!blank(e+1)||fenced(ls,e+1)))e++;
 const before=ls.slice(0,i);return[...before,...(before.length&&before[before.length-1].trim()?ls.slice(i+1,s):[]),...ls.slice(s,e+1),"",line,...ls.slice(e+1)].join("\n")};
// 커버(2026-12-14): 본문이 그림 한 줄로 시작하면 그 그림이 커버다(mdhtml.rs 의 cover_first, 공유 화면과 같은 규칙). 「커버로」 는 그 그림 글자를 본문 맨 앞
// (첫 줄이 「# 제목」이면 그 아래)의 혼자 한 줄로 옮긴다. 이미 그 자리면 null
const picCover=(v,p)=>{const top=t=>{const ls=t.split("\n"),k=ls.findIndex(l=>l.trim());return[ls,k>=0&&/^[ \t]{0,3}#[ \t]/.test(ls[k])?k+1:0]},[was,w]=top(v);
 if(p.solo&&p.k===was.findIndex((l,n)=>n>=w&&l.trim())&&!(was[p.k+1]??"").trim())return null;
 const[ls,h]=top(picDrop(v,p)),add=h?["",picText(p.alt,p.size,p.id)]:[picText(p.alt,p.size,p.id)];
 if((ls[h]??"").trim())add.push("");ls.splice(h,0,...add);return ls.join("\n")};
let im=null,big=null;
// 닫을 때 설명 칸은 저장하지 않는다(상자를 먼저 떼어 change 가 나지 않는다). 글쇠로 열었으면 커서를 그림으로 돌려준다
const imShut=()=>{if(!im)return;const{box,img}=im,back=box.contains(document.activeElement);im=null;box.remove();if(back&&img.isConnected)img.focus?.({preventScroll:true})};
// 메뉴는 그림 바로 아래에 둔다. 화면 아래로 넘치면 보이는 그림 끝 위로 올린다. 스크롤과 자판에도 그림을 따라간다
const imPlace=()=>{if(!im)return;const{box,img}=im,r=img.getBoundingClientRect(),w=box.offsetWidth,h=box.offsetHeight,vv=view(),vh=vv?vv.offsetTop+vv.height:innerHeight;
 box.style.left=Math.max(8,Math.min(r.left,innerWidth-w-8))+"px";box.style.top=(r.bottom+4+h>vh?Math.max(8,Math.min(r.bottom,vh)-h-8):r.bottom+4)+"px"};
const zoom=img=>{imShut();if(!big){big=document.createElement("dialog");big.className="ibig";big.setAttribute("aria-label","그림 크게 보기");big.append(document.createElement("img"));
  big.addEventListener("click",()=>big.close());document.body.append(big)}
 const i=big.firstChild;i.src=img.getAttribute("src");i.alt=img.alt;big.showModal()};
// 누른 그림에 맞는 원문 그림 글자. 장수나 번호가 어긋나면 null
const picOf=img=>{const va=img.closest(".val.md"),ta=va?.nextElementSibling;if(!ta?.matches?.("textarea[name=body]")||ta.locked)return null;
 const shown=[...va.querySelectorAll('img[src^="/img/"]')],ps=picsIn(ta.value),n=shown.indexOf(img);
 return ps.length===shown.length&&shown.every((x,k)=>x.getAttribute("src")==="/img/"+ps[k].id)?{ta,p:ps[n],v:ta.value}:null};
const imSave=(ta,v)=>{imShut();if(v==null||ta.sending||ta.locked||v===ta.value)return;ta.value=v;ta.dispatchEvent(new Event("engram:commit",{bubbles:true}))};
const imOpen=img=>{const got=picOf(img);if(!got)return zoom(img);imShut();const{ta,p,v}=got,box=document.createElement("div"),row=()=>{const r=document.createElement("div");box.append(r);return r};
 const btn=(r,text,run,on)=>{const b=document.createElement("button");b.type="button";b.textContent=text;if(on!=null)b.setAttribute("aria-pressed",String(on));b.disabled=!run;if(run)b.addEventListener("click",run);r.append(b);return b};
 box.className="imenu";box.setAttribute("role","group");box.setAttribute("aria-label","그림 다루기");
 const put=(alt,size)=>v.slice(0,p.a)+picText(alt,size,p.id)+v.slice(p.b),r1=row(),r2=row(),up=picMove(v,p,-1),down=picMove(v,p,1),cover=picCover(v,p);
 for(const[name,size]of SIZES)btn(r1,name,()=>imSave(ta,put(p.alt,p.size===size?"":size)),p.size===size);
 btn(r2,"위로",up!=null&&(()=>imSave(ta,up)));btn(r2,"아래로",down!=null&&(()=>imSave(ta,down)));btn(r2,"크게 보기",()=>zoom(img));btn(r2,"커버로",cover!=null&&(()=>imSave(ta,cover)));btn(r2,"지우기",()=>imSave(ta,picDrop(v,p))).className="del";
 const cap=document.createElement("input");cap.type="text";cap.maxLength=200;cap.placeholder="설명";cap.setAttribute("aria-label","그림 설명");cap.value=p.alt.replace(/\\\|/g,"|");
 const capSave=()=>imSave(ta,put(cap.value.replace(/[\[\]\\\r\n]/g," ").trim(),p.size));
 cap.addEventListener("keydown",e=>{if(e.key==="Enter"&&!e.isComposing){e.preventDefault();capSave()}});cap.addEventListener("change",capSave);row().append(cap);
 document.body.append(box);im={box,img};
 imPlace();(box.querySelector("[aria-pressed=true]")||box.querySelector("button")).focus({preventScroll:true})};
// 고르개는 시험의 가짜 DOM 도 읽는 모양만 쓴다(속성 고르개는 실제 화면에서만 도는 길에 둔다)
const mdPic=t=>t?.matches?.("img")&&/^\/img\/\d+$/.test(t.getAttribute("src")||"")&&t.closest(".md")?t:null;
// 메뉴가 떠 있을 때 본문의 다른 자리를 누르면 메뉴만 닫는다(고치는 칸이 열리지 않게 그 누름은 삼킨다)
document.addEventListener("click",e=>{if(im?.box.contains(e.target))return;const img=mdPic(e.target),was=im?.img;imShut();
 if(!img||img===was){if(was&&e.target?.closest?.(".val")){e.preventDefault();e.stopPropagation()}return}
 e.preventDefault();e.stopPropagation();imOpen(img)},true);
document.addEventListener("keydown",e=>{if(im&&e.key==="Escape"){e.preventDefault();e.stopPropagation();return imShut()}
 if((e.key==="Enter"||e.key===" ")&&mdPic(e.target)?.closest(".val")){e.preventDefault();e.stopPropagation();imOpen(e.target)}},true);
addEventListener("resize",imPlace);addEventListener("scroll",imPlace,true);if(view()){view().addEventListener("resize",imPlace);view().addEventListener("scroll",imPlace)}
// 고치는 칸 아래 그림 줄. 그 글에 든 그림을 작게 늘어놓고, 누르면 글 칸에서 그 그림 글자를 골라 준다. 그림이 없으면 줄도 없다.
// 남기기 칸(form.log, form.note)에는 달지 않는다(단추 줄이 글 칸 안에 얹혀 자리가 없다)
const strip=ta=>{const bar=ta.bar;if(!bar?.isConnected||ta.closest("form.log,form.note"))return;const ps=picsIn(ta.value),key=ps.map(p=>p.id).join();
 let s=ta.pics;if(!s){s=ta.pics=document.createElement("span");s.className="pstrip";s.setAttribute("role","group");s.setAttribute("aria-label","이 글의 그림");
  s.addEventListener("pointerdown",e=>e.preventDefault());
  s.addEventListener("click",e=>{const b=e.target.closest("button"),p=b&&picsIn(ta.value)[[...s.children].indexOf(b)];if(p){ta.focus();ta.setSelectionRange(p.a,p.b)}})}
 if(!s.isConnected)bar.after(s);s.hidden=!ps.length;if(s.dataset.key===key)return;s.dataset.key=key;
 s.replaceChildren(...ps.map((p,n)=>{const b=document.createElement("button"),i=document.createElement("img");b.type="button";b.setAttribute("aria-label",`그림 ${n+1} 선택`);
  i.src="/img/"+p.id;i.alt="";i.loading="lazy";b.append(i);return b}))};
document.addEventListener("focusin",e=>{if(field(e.target))strip(e.target)});document.addEventListener("input",e=>{if(field(e.target))strip(e.target)});
// Enter: 목록·할 일·번호 목록 항목에서 줄을 바꾸면 다음 항목 표시를 잇는다. 번호는 하나 올리고 뒤 번호를 다시 매긴다. 할 일은 빈 상자로 잇는다.
// 글이 없는 빈 항목에서 Enter 면 목록을 끝낸다(안쪽 항목은 한 단계 내어 쓰고, 맨 바깥이면 표시를 지운다).
// 글쇠가 아니라 줄이 바뀐 뒤(input 의 insertLineBreak)에 고친다. 한글을 조합하던 중의 Enter 와 폰 글쇠판도 같은 길로 온다. 코드 울타리와 수식 안은 그대로 둔다
const NX=/^([ \t]*)([-*+]|\d{1,9}[.)])([ \t]+)(\[[ xX]\](?:[ \t]+|$))?(.*)$/;
const fenced=(ls,k)=>{let on=null;for(let i=0;i<k;i++){const m=/^[ \t]*(`{3,}|~{3,})(.*)$/.exec(ls[i]);if(!m)continue;
 if(!on)on=m[1];else if(m[1][0]===on[0]&&m[1].length>=on.length&&!m[2].trim())on=null}return!!on};
document.addEventListener("input",e=>{const ta=e.target;if((e.inputType!=="insertLineBreak"&&e.inputType!=="insertParagraph")||!field(ta))return;
 const p=ta.selectionStart,v=ta.value;if(p!==ta.selectionEnd||v[p-1]!=="\n")return;
 const ls=v.split("\n"),k=lineAt(v,p),m=NX.exec(ls[k-1]);if(!m||/^[ \t]*([-*])([ \t]*\1){2,}[ \t]*$/.test(ls[k-1])||fenced(ls,k)||inMath(v,p-1))return;
 if(!m[5].trim()){if(ls[k])return;const from=p-1-ls[k-1].length;put(ta,p-1,p,"",p-1);if(m[1]&&dent(ta,-1))return;return put(ta,from,p-1,"",from)}
 const o=/^(\d+)([.)])$/.exec(m[2]),at=o&&span(ls,k-1),same=at&&at.length>1&&at.every(x=>OL.exec(ls[x])[2]===o[1]);
 const nl=ls.slice();nl[k]=m[1]+(o?(same?o[1]:+o[1]+1)+o[2]:m[2])+m[3]+(m[4]?"[ ] ":"")+ls[k];
 if(o)renum(nl,k,first(nl,k));swap(ta,ls,nl,k,0,0,ls[k])});
// 웹에서 붙인 HTML. 제목, 굵게, 기울임, 링크, 목록, 코드, 인용, 표만 마크다운으로 바꾸고 나머지는 글자다.
// script, style, noscript 는 버린다. 링크 주소는 https 만 받고, 글이 이미 마크다운이면 그대로 둔다. VS Code 코드는 코드 블록으로 넣는다.
// 바꾼 결과가 비었으면 브라우저 붙여넣기에 맡긴다. script 만 있으면 그 글은 넣지 않는다.
const tagOf=n=>String(n.tagName||n.tag||"").toLowerCase();
const kidsOf=n=>n.childNodes?[...n.childNodes]:(n.kids||[]);
const isEl=n=>!!n&&(n.nodeType===1||(typeof n==="object"&&!!n.tag));
const BLOCK=/^(h[1-6]|p|div|ul|ol|pre|blockquote|table|hr)$/;
const fenceOf=(lang,body)=>{const src=String(body).replace(/\r\n?/g,"\n").replace(/\n$/,""),n=(src.match(/`+/g)||[]).reduce((m,s)=>Math.max(m,s.length),0),q="`".repeat(Math.max(3,n+1));return q+lang+"\n"+src+"\n"+q};
const markOf=(inner,mark)=>{const lead=inner.match(/^\s*/)[0],trail=inner.match(/\s*$/)[0],mid=inner.slice(lead.length,inner.length-trail.length).trim();return mid?lead+mark+mid+mark+trail:""};
const inl=n=>{
 if(typeof n==="string"||n?.nodeType===3)return String(n.textContent??n).replace(/\s+/g," ");
 if(!isEl(n))return "";
 const t=tagOf(n);
 if(t==="script"||t==="style"||t==="noscript")return "";
 if(t==="br")return "\n";
 if(BLOCK.test(t))return flow(n).join("\n\n");
 const inner=kidsOf(n).map(inl).join("");
 if(t==="strong"||t==="b")return markOf(inner,"**");
 if(t==="em"||t==="i")return markOf(inner,"*");
 if(t==="code"){const s=inner.replace(/\s+/g," ").trim();if(!s)return "";const k=(s.match(/`+/g)||[]).reduce((m,x)=>Math.max(m,x.length),0);if(!k)return "`"+s+"`";const q="`".repeat(k+1);return q+" "+s+" "+q}
 if(t==="a"){const href=String(n.getAttribute?.("href")||"").replace(/[\x00-\x1f]/g,"").trim();if(!href||!/^https?:\/\//i.test(href))return inner;const label=inner.replace(/\s+/g," ").trim();if(!label)return "";
  const url=href.replace(/ /g,"%20").replace(/\(/g,"%28").replace(/\)/g,"%29").replace(/</g,"%3C").replace(/>/g,"%3E");return `[${label.replace(/\[/g,"(").replace(/\]/g,")")}](${url})`}
 return inner};
const listHas=k=>isEl(k)&&(tagOf(k)==="ul"||tagOf(k)==="ol"||kidsOf(k).some(listHas));
const list=(n,ol,pad)=>{let i=0;const out=[];for(const c of kidsOf(n)){if(!isEl(c)||tagOf(c)!=="li")continue;i++;
 const marker=ol?i+". ":"- ",hang=pad+" ".repeat(marker.length),chunks=[];
 const pushIn=s=>{if(!s)return;const last=chunks[chunks.length-1];if(last&&last.t==="in")last.s+=s;else chunks.push({t:"in",s})};
 const walk=k=>{
  if(typeof k==="string"||k?.nodeType===3)return pushIn(String(k.textContent??k).replace(/\s+/g," "));
  if(!isEl(k))return;
  const t=tagOf(k);
  if(t==="script"||t==="style"||t==="noscript")return;
  if(t==="ul"||t==="ol")return chunks.push({t:"list",s:list(k,t==="ol",hang)});
  if((t==="div"||t==="blockquote")&&listHas(k))return kidsOf(k).forEach(walk);
  if(BLOCK.test(t)){const s=flow(k).join("\n\n").trim();if(s)chunks.push({t:"block",s});return}
  pushIn(inl(k))};
 kidsOf(c).forEach(walk);
 const lines=[];let started=false;
 const emit=s=>{const parts=s.split("\n");if(!started){lines.push(pad+marker+parts[0]);started=true;parts.slice(1).forEach(x=>lines.push(hang+x));return}parts.forEach(x=>lines.push(hang+x))};
 for(const ch of chunks){if(ch.t==="list"){if(!started){lines.push(pad+marker);started=true}if(ch.s)lines.push(ch.s);continue}const s=ch.s.trim();if(s)emit(s)}
 if(!lines.length)lines.push(pad+marker);out.push(lines.join("\n"))}return out.join("\n")};
const cell=n=>inl(n).trim().replace(/\|/g,"\\|").replace(/\n+/g," ");
const tbl=n=>{const rs=[];const walk=e=>{if(!isEl(e))return;if(tagOf(e)==="tr"){rs.push(kidsOf(e).filter(c=>isEl(c)&&/^(td|th)$/.test(tagOf(c))).map(cell));return}kidsOf(e).forEach(walk)};walk(n);
 const rows=rs.filter(r=>r.length);if(!rows.length)return "";const w=Math.max(...rows.map(r=>r.length)),line=r=>"| "+Array.from({length:w},(_,i)=>r[i]??"").join(" | ")+" |";
 return [line(rows[0]),"| "+Array.from({length:w},()=>"---").join(" | ")+" |",...rows.slice(1).map(line)].join("\n")};
const fence=n=>{const code=n.querySelector?.("code")||n,lang=(String(code.getAttribute?.("class")||"").match(/language-([\w#+.-]+)/)||[])[1]||"";return fenceOf(lang,code.textContent??"")};
const flow=n=>{
 if(typeof n==="string"||n?.nodeType===3){const s=String(n.textContent??n).replace(/\s+/g," ").trim();return s?[s]:[]}
 if(!isEl(n))return [];
 const t=tagOf(n);
 if(t==="script"||t==="style"||t==="noscript")return [];
 if(/^h[1-6]$/.test(t)){const s=kidsOf(n).map(inl).join("").trim();return s?["#".repeat(+t[1])+" "+s]:[]}
 if(t==="pre")return [fence(n)];
 if(t==="blockquote"){const s=kidsOf(n).flatMap(flow).join("\n\n");return s?[s.split("\n").map(l=>l?"> "+l:">").join("\n")]:[]}
 if(t==="ul"||t==="ol"){const s=list(n,t==="ol","");return s?[s]:[]}
 if(t==="table"){const s=tbl(n);return s?[s]:[]}
 if(t==="hr")return ["---"];
 if(t==="p"||t==="div"){const ks=kidsOf(n);if(ks.some(k=>isEl(k)&&BLOCK.test(tagOf(k))))return ks.flatMap(flow);const s=ks.map(inl).join("").trim();return s?[s]:[]}
 const ks=kidsOf(n);
 if(ks.some(k=>isEl(k)&&BLOCK.test(tagOf(k))))return ks.flatMap(flow);
 const s=inl(n).trim();return s?[s]:[]};
const htmlToMd=html=>{let doc;try{doc=new DOMParser().parseFromString(String(html),"text/html")}catch{return ""}
 const root=doc.body||doc.querySelector?.("body")||doc;return flow(root).join("\n\n").replace(/\n{3,}/g,"\n\n").trim()};
const FORMAT=/<(h[1-6]|strong|b|em|i|a|ul|ol|li|pre|code|blockquote|table|hr)\b/i;
const SEP=/^\|?\s*:?-{3,}:?\s*(\|\s*:?-{3,}:?\s*)+\|?$/;
const looksMd=(s,html)=>{if(!s||!s.trim())return false;const lines=s.split(/\r?\n/).map(l=>l.trim());let lists=0;
 for(let i=0;i<lines.length;i++){const l=lines[i];if(!l)continue;
  if(/^#{1,6}\s+\S/.test(l)||/^(`{3,}|~{3,})/.test(l)||SEP.test(l))return true;
  if(/^[-*+]\s+\S/.test(l)||/^\d{1,9}[.)]\s+\S/.test(l))lists++}
 if(/\*\*[^*\n]+\*\*|\[[^\]\n]+\]\([^)\s]+\)|\[\[[^\]|\n]+\]\]/.test(s))return true;
 return lists>=2&&!FORMAT.test(html||"")};
// 고른 범위가 표시를 반쯤 자르면 true. 표시 한가운데서 시작하거나, 여는 표시와 닫는 표시 중 하나만 안에 있을 때.
const halfMark=(v,a,b)=>{const mark="*_`~=",cut=i=>i>0&&i<v.length&&v[i]===v[i-1]&&mark.includes(v[i]);if(cut(a)||cut(b))return true;
 const s=v.slice(a,b),n={};for(const m of s.matchAll(/(\*\*|__|~~|==|[*_`~=])/g)){const t=m[1],i=m.index;
  if(t[0]==="_"&&/\w/.test(s[i-1]||"")&&/\w/.test(s[i+t.length]||""))continue;n[t]=(n[t]||0)+1}
 return Object.values(n).some(c=>c%2)};
// 글을 골라 두고 주소(http, https)를 붙여 넣으면 '[고른 글](주소)' 로 만든다. 고른 글이 여러 줄이거나 대괄호, 주소가 들었으면, 또 수식 안이면 그냥 붙여 넣는다.
// 표시를 반쯤 걸친 선택도 그냥 붙여 넣는다. 주소의 괄호는 %28·%29 로 바꿔 링크가 중간에서 끊기지 않게 한다
document.addEventListener("paste",e=>{if(e.defaultPrevented)return;const ta=e.target;if(!field(ta))return;const a=ta.selectionStart,b=ta.selectionEnd,sel=ta.value.slice(a,b),url=(e.clipboardData?.getData("text/plain")||"").trim();
 if(a===b||!sel.trim()||/[\[\]\n]/.test(sel)||/https?:\/\//i.test(sel)||!/^https?:\/\/[^\s<>\\]+$/i.test(url)||inMath(ta.value,a)||halfMark(ta.value,a,b))return;
 e.preventDefault();close();const text=`[${sel}](${url.replace(/\(/g,"%28").replace(/\)/g,"%29")})`;put(ta,a,b,text,a+text.length)});
document.addEventListener("paste",e=>{if(e.defaultPrevented)return;const ta=e.target,dt=e.clipboardData;if(!field(ta)||!dt?.getData)return;
 const plain=dt.getData("text/plain")||"",vs=dt.getData("vscode-editor-data")||"",html=dt.getData("text/html")||"";
 if(vs){let mode="";try{mode=String(JSON.parse(vs).mode||"")}catch{mode=""}
  if(mode&&!/^(markdown|plaintext|plain)$/i.test(mode)){e.preventDefault();close();const text=fenceOf(mode.replace(/[^\w.+#-]/g,""),plain),a=ta.selectionStart,b=ta.selectionEnd;return put(ta,a,b,text,a+text.length)}}
 if(looksMd(plain,html))return;if(!html.trim())return;const md=htmlToMd(html);
 if(!md){if(/<script\b/i.test(html)){e.preventDefault();close()}return}
 e.preventDefault();close();const a=ta.selectionStart,b=ta.selectionEnd;put(ta,a,b,md,a+md.length)});
// 코드 블록 '복사' 단추. 본문(.md)의 pre 를 상자(div.cbox)로 감싸 오른쪽 위에 단다. 본문은 저장 뒤와 미리보기 때 갈아 끼워지므로 바뀔 때마다 다시 단다.
// 안쪽 주소(http)에서는 navigator.clipboard 가 없어 숨은 칸을 골라 복사하는 옛 길로 간다. 단추를 눌러도 본문 고치는 칸은 열리지 않는다
const copy=async t=>{try{await navigator.clipboard.writeText(t);return true}catch{}
 const x=document.createElement("textarea"),was=document.activeElement;x.value=t;x.readOnly=true;x.style.position="fixed";x.style.top="0";x.style.opacity="0";document.body.append(x);x.select();
 let ok=false;try{ok=document.execCommand("copy")}catch{}x.remove();was?.focus?.();return ok};
const deck=root=>{if(!root?.querySelectorAll)return;for(const g of root.querySelectorAll('.val.md img[src^="/img/"]')){g.tabIndex=0;g.setAttribute("role","button")}for(const pre of root.matches?.(".md pre")?[root]:root.querySelectorAll(".md pre")){if(pre.parentElement?.matches(".cbox"))continue;
 const w=document.createElement("div"),b=document.createElement("button");w.className="cbox";b.type="button";b.className="cpy";b.innerHTML='<svg class="i" aria-hidden="true"><use href="#i-copy"/></svg>';b.setAttribute("aria-label","코드 복사");
 pre.replaceWith(w);w.append(pre,b)}};
// 시험의 가짜 DOM 은 지켜볼 수 있는 Node 가 아니라 건너뛴다
if(document.body instanceof Node){deck(document.body);new MutationObserver(ms=>{for(const m of ms)for(const n of m.addedNodes)deck(n)}).observe(document.body,{childList:true,subtree:true})}
document.addEventListener("click",async e=>{const b=e.target?.closest?.("button.cpy");if(!b)return;e.preventDefault();e.stopPropagation();
 const ok=await copy(b.previousElementSibling?.textContent??"");if(ok)b.innerHTML='<svg class="i" aria-hidden="true"><use href="#i-check"/></svg>';else b.textContent="복사 못 함";b.setAttribute("aria-label",ok?"복사됨":"복사 못 함");clearTimeout(b.back);b.back=setTimeout(()=>{b.innerHTML='<svg class="i" aria-hidden="true"><use href="#i-copy"/></svg>';b.setAttribute("aria-label","코드 복사")},1500)},true);
// 폰 자판 위 서식 줄(2026-12-14). 터치 기기에서 글 칸(field)에 커서가 있는 동안 자판 바로 위에 단추 한 줄을 붙인다(자리는 아래 kb 가 잡는다).
// 제목(## → ### → 없음), 체크(- [ ]), 목록(- ) 은 커서 줄(고른 줄들) 앞의 표시를 바꾸고, 들여쓰기·내어쓰기는 Tab·Shift+Tab 과 같은 길(dent)이다.
// 「표」 는 빈 줄이면 그 자리에, 아니면 아랫줄에 넣는다. 「/」 는 같은 식으로 「/」 를 넣어 명령 창을 연다. 누를 때 글 칸의 포커스를 뺏지 않는다(자판이 내려가지 않게)
const LEAD=/^([ \t]*)(#{1,6}[ \t]+|[-*+][ \t]+\[[ xX]\][ \t]+|[-*+][ \t]+|\d{1,9}[.)][ \t]+)?/;
const lead=(ta,kind)=>{const v=ta.value,ls=v.split("\n"),a=ta.selectionStart,b=ta.selectionEnd,i=lineAt(v,a),e=lineAt(v,b>a&&v[b-1]==="\n"?b-1:b),nl=ls.slice();
 for(let x=i;x<=e;x++){if(!ls[x].trim()&&i!==e)continue;const m=LEAD.exec(ls[x]),was=m[2]||"";
  const now=kind==="h"?(/^##[ \t]/.test(was)?"### ":/^###[ \t]/.test(was)?"":"## "):kind==="todo"?(was.includes("[")?"":"- [ ] "):/^[-*+][ \t]+$/.test(was)?"":"- ";
  nl[x]=m[1]+now+ls[x].slice(m[0].length)}
 let lo=i,hi=e;while(lo<hi&&ls[lo]===nl[lo])lo++;while(hi>lo&&ls[hi]===nl[hi])hi--;if(ls[lo]===nl[lo])return;
 const off=(l,k)=>l.slice(0,k).reduce((s,x)=>s+x.length+1,0),col=c=>Math.max(0,nl[i].length-(ls[i].length-(c-off(ls,i))));
 const one=i===e,sa=one?off(nl,i)+col(a):off(nl,i),sb=one?off(nl,i)+col(b):off(nl,e)+nl[e].length;
 put(ta,off(ls,lo),off(ls,hi)+ls[hi].length,nl.slice(lo,hi+1).join("\n"),sa,sb)};
// 커서 줄이 비었으면 그 줄을 pre+post 로 바꾸고, 글이 있으면 아랫줄에 넣는다. 커서는 pre 뒤
const below=(ta,pre,post)=>{const v=ta.value,p=ta.selectionEnd,s=v.lastIndexOf("\n",p-1)+1,n=v.indexOf("\n",p),e=n<0?v.length:n,blank=!v.slice(s,e).trim(),at=blank?s:e,head=(blank?"":"\n")+pre;
 put(ta,at,e,head+post,at+head.length)};
const FB=[["제목","제목",ta=>lead(ta,"h")],["체크","할 일 상자",ta=>lead(ta,"todo")],["목록","목록",ta=>lead(ta,"li")],["들여","들여쓰기",ta=>dent(ta,1)],["내어","내어쓰기",ta=>dent(ta,-1)],
 ["그림","그림 넣기",ta=>choose(ta)],["표","표 넣기",ta=>{const c=CMDS.find(x=>x[0]==="표");below(ta,c[2],c[3])}],["/","명령 선택",ta=>{const v=ta.value,p=ta.selectionEnd;if(/^[ \t]*$/.test(v.slice(v.lastIndexOf("\n",p-1)+1,p)))put(ta,p,p,"/",p+1);else below(ta,"/","")}]];
// 편집기(form.ned)에서는 서식 줄 끝에 「파일」 을 더 단다(위 막대의 그림·파일 단추는 폰에서 숨는다)
const FDOC=["파일","파일 넣기",ta=>chooseDoc(ta)];
// 「강조」 는 고른 글을 == 로 감싼다(형광펜). 다시 보기 카드가 이 글을 꺼내 보여 준다
const FHL=["강조","형광펜으로 강조",ta=>wrap(ta,"==","==")];
let fb=null,fdoc=null,fhl=null;
function fbh(){return fb&&!fb.hidden?fb.offsetHeight:0}
const fbar=()=>{if(fb)return fb;fb=document.createElement("div");fb.id="fbar";fb.className="fbar";fb.setAttribute("role","toolbar");fb.setAttribute("aria-label","서식");fb.hidden=true;
 FB.forEach(([t,l],n)=>{const b=document.createElement("button");b.type="button";b.textContent=t;b.setAttribute("aria-label",l);b.dataset.n=n;fb.append(b)});
 fb.addEventListener("pointerdown",e=>e.preventDefault());
 // 누름이 문서까지 올라가면 명령 창이 「밖을 눌렀다」 고 닫힌다
 fb.addEventListener("click",e=>{e.stopPropagation();const b=e.target.closest("button"),ta=document.activeElement;if(!b||!field(ta))return;close();(b===fdoc?FDOC:b===fhl?FHL:FB[+b.dataset.n])[2](ta)});
 document.body.append(fb);return fb};
// 화면 자판(2026-11-23). 터치 기기에서 글 칸, 입력 칸에 커서가 있는 동안 body 에 typing 을 단다(아래 탭 막대를 숨긴다, page.css).
// 자판이 화면을 가리면(visualViewport 가 창보다 낮아지면) 그 높이를 --kb 로 두고 body 에 kb 를 달아 본문 아래에 그만큼 스크롤 자리를 만든다.
// 글 칸(field)의 커서 줄이 자판 아래로 가려지면 그만큼 페이지를 올린다(문서형 노트 칸은 늘어나고, 줄 안 편집기 칸은 안에서 스크롤한다).
// 창 높이는 레이아웃 높이(documentElement.clientHeight)로 잰다(아이패드 WebKit 의 innerHeight 는 보이는 영역을 따라 줄 수 있다). 손가락으로 확대한 동안(scale>1)은 자판 높이를 재지 않는다. 마우스로 누른 뒤에는 탭 막대를 그대로 둔다. 맨 위에서는 듣기만 한다(가짜 DOM 시험)
// 자판을 내려도 커서가 남는다(iOS, 2026-12-18). 이 칸에서 자판이 한 번 올라왔다가(kup) 보이는 영역이 창 높이로 돌아오면 쓰는 중이 아닌 것으로 본다(아래 탭이 돌아오고 서식 막대를 숨긴다). 40px 아래는 자판이 아니다(아이패드 바깥 자판의 단축 줄은 그보다 높아 자판으로 친다)
let ptr="",kbt=0,kup=null;
function view(){return typeof visualViewport==="object"&&visualViewport?visualViewport:null}
const coarse=()=>{try{return matchMedia("(pointer:coarse)").matches}catch{return false}};
const touchy=()=>ptr?ptr!=="mouse":coarse();
const NOKEY=/^(button|submit|reset|checkbox|radio|range|color|file|image|hidden|date|datetime-local|month|week|time)$/;
const typer=t=>{if(!t)return false;if(t.isContentEditable)return true;const n=String(t.tagName||"").toLowerCase();
 return(n==="textarea"||(n==="input"&&!NOKEY.test(String(t.type||"text").toLowerCase())))&&!t.readOnly&&!t.disabled};
// 커서 줄이 보이는 영역(자판 위) 안에 오도록 페이지를 올린다. 칸이 안에서 스크롤하면 칸에 보이는 자리로 좁혀 잰다. 올리면 열려 있던 명령 창이 닫히므로(위 scroll 듣개) 올린 뒤 다시 연다
const keep=ta=>{const v=view();if(!v||ta.hidden||ta.selectionStart!==ta.selectionEnd)return;const c=caret(ta,ta.selectionEnd),r=ta.getBoundingClientRect();
 const y=Math.min(Math.max(c.y,r.top),r.bottom-c.lh),low=v.offsetTop+v.height-c.lh-fbh();if(y+c.lh>low){const open=!!st;scrollBy(0,Math.ceil(y+c.lh-low));if(open)setTimeout(()=>{if(document.activeElement===ta)scan(ta)},50)}};
const kb=()=>{kbt=0;const b=document.body,a=document.activeElement;if(!b?.classList)return;const v=view();let on=touchy()&&typer(a);
 const zoom=!v||v.scale>1.01;let h=on&&!zoom?Math.max(0,Math.round((document.documentElement?.clientHeight||innerHeight)-v.height)):0;
 if(!on||kup!==a)kup=null;if(on&&h>=40)kup=a;else if(on&&kup&&!zoom){on=false;h=0}
 b.classList.toggle("typing",on);b.classList.toggle("kb",h>0);if(h>0)b.style.setProperty("--kb",h+"px");else b.style.removeProperty("--kb");
 const bar=on&&field(a)&&!a.hidden;b.classList.toggle("fb",bar);if(bar||fb){const f=fbar();f.hidden=!bar;f.style.bottom=Math.max(0,h-Math.round(v?.offsetTop||0))+"px";
  if(bar&&a.closest("form.ned")){if(!fdoc)[fhl,fdoc]=[FHL,FDOC].map(x=>{const b=document.createElement("button");b.type="button";b.textContent=x[0];b.setAttribute("aria-label",x[1]);return b});f.append(fhl,fdoc)}else{fhl?.remove();fdoc?.remove()}}
 if(on&&field(a))keep(a)};
const soon=()=>{if(kbt)return;kbt=1;if(typeof requestAnimationFrame==="function")requestAnimationFrame(kb);else setTimeout(kb,16)};
document.addEventListener("pointerdown",e=>{ptr=e.pointerType||""},true);
document.addEventListener("focusin",soon);document.addEventListener("focusout",()=>setTimeout(soon,0));
document.addEventListener("input",e=>{if(field(e.target))soon()});
if(view()){view().addEventListener("resize",soon);view().addEventListener("scroll",soon)}
// 노트 편집기(/notes/new 와 /item/<id>/edit 의 form.ned, 2026-12-15). 있는 노트는 제목 칸이 옆 칸 맨 위에 있다. 위 막대에 단추를 모으고, 글 칸은 그 아래 화면을 다 쓰며 칸 안에서 스크롤한다.
// 옆 칸: 태그(칩 + 입력), 날짜, 프로젝트, 목차(제목 줄을 뽑고 누르면 그 줄로). 넓은 화면은 「정보」 나 ⌘\ 로 접고 접은 상태를 기기에 기억한다. 폰(767px 이하)은 「정보」 가 아래 시트로 연다.
// 저장과 쓰던 글 기기 보관은 edit.js(note, 쓰던 글 보관)가 한다. 여기서는 그 보관 시각을 위 막대에 보여 주기만 한다(저장된 글 그대로면 edit.js 가 남긴 「저장됨 시:분」).
// Esc 는 「노트」 를 누른 것과 같다: 있는 노트는 edit.js 가 먼저 저장하고 가고(노트 4-2), 새 노트는 그냥 뒤로 간다(글은 기기에 남는다)
// 노트 틀 안의 편집기(2026-12-20, 노트 4-1): 넓은 화면(1200px~)에서는 편집기가 노트 화면과 같은 틀(나무 | 목록 | 편집기)의 가운데 칸에 선다(서버가 그린다, page.css).
// 「글만 보기」 단추와 ⌘\ 는 왼쪽(메뉴, 나무, 목록)과 오른쪽(정보 칸)을 같이 접어 글 칸만 남기고, 켠 것은 기기에 남는다(nfocus). 그때도 「정보」 로 정보 칸만 다시 펼 수 있다.
// 틀 안에서는 노트 화면의 정보 칸처럼 남은 폭이 좁으면(motion.js 의 roomy) 정보 칸을 접어 둔다(손으로 접거나 편 적이 없는 기기만). 틀이 없으면(좁은 화면, 나무를 못 읽은 화면) ⌘\ 는 예전처럼 정보 칸만 접는다
const NSIDE="nside",NFOC="nfocus",nedOf=x=>x?.closest?.("form.ned")||null,narrow=()=>{try{return matchMedia("(max-width:767px)").matches}catch{return false}};
const FRAME=matchMedia("(min-width:1200px)"),framed=()=>FRAME.matches&&!!document.querySelector("main>details.ntree~form.ned");
const nsideOn=()=>{let v=null;try{v=localStorage.getItem(NSIDE)}catch{}return v===null?!framed()||roomy():v!=="0"},nfocOn=()=>{try{return localStorage.getItem(NFOC)==="1"}catch{return false}};
const nheads=v=>{const out=[];let o=0,on=null;for(const l of v.split("\n")){const f=/^[ \t]*(`{3,}|~{3,})(.*)$/.exec(l);
 if(f){if(!on)on=f[1];else if(f[1][0]===on[0]&&f[1].length>=on.length&&!f[2].trim())on=null}
 else if(!on){const m=/^(#{1,6})[ \t]+(.+?)[ \t#]*$/.exec(l);if(m)out.push({o,d:m[1].length,t:m[2]})}
 o+=l.length+1}return out};
const nsync=f=>{const v=f.querySelector("textarea").value,hs=nheads(v),toc=f.querySelector(".ntoc"),key=hs.map(h=>h.d+h.t).join("\n");
 const ti=f.querySelector("[name=title]");f.querySelector(".nttl").textContent=ti?ti.value.trim()||"제목 없음":(v.split("\n").find(l=>l.trim())||"").replace(/^#+[ \t]*/,"").trim()||"새 노트";
 if(toc.dataset.key!==key){toc.dataset.key=key;toc.replaceChildren(...hs.map((h,n)=>{const li=document.createElement("li"),b=document.createElement("button");b.type="button";b.dataset.n=n;b.textContent=h.t;li.className="d"+h.d;li.append(b);return li}))}};
let nst=0;
const nsaved=f=>{clearTimeout(nst);const s=f.querySelector(".nstate");s.textContent="쓰는 중";
 nst=setTimeout(()=>{let d=null;try{d=JSON.parse(localStorage.getItem("engram:draft:note:"+location.pathname))}catch{}
  const t=new Date(d?.at),ta=f.querySelector("textarea");s.textContent=d?`임시 저장 ${z(t.getHours())}:${z(t.getMinutes())}`:ta.value===ta.defaultValue?s.dataset.saved||"":ta.value.trim()&&ta.value!==ta.seed?"임시 저장 안 됨":""},700)};
const nopen=f=>narrow()?f.classList.contains("sheet"):!f.classList.contains("shut");
const ninfo=(f,on=!nopen(f))=>{if(narrow())f.classList.toggle("sheet",on);else{f.classList.toggle("shut",!on);try{localStorage.setItem(NSIDE,on?"1":"0")}catch{}}
 f.querySelector(".ninfo").setAttribute("aria-expanded",String(nopen(f)))};
const nfocus=f=>{const on=framed()&&nfocOn();document.body.classList.toggle("nfocus",on);f.classList.toggle("shut",on||!nsideOn());
 f.querySelector(".ninfo").setAttribute("aria-expanded",String(nopen(f)));f.querySelector(".nfoc")?.setAttribute("aria-pressed",String(on))};
const nfoc=f=>{try{localStorage.setItem(NFOC,nfocOn()?"0":"1")}catch{}nfocus(f)};
const ntag=i=>{const box=nedOf(i).querySelector(".nts");for(const t of i.value.split(/[,\s]+/).map(x=>x.replace(/^#/,"")).filter(Boolean)){
  let b=[...box.querySelectorAll("button.nt")].find(x=>x.dataset.tag===t);if(!b){b=document.createElement("button");b.type="button";b.className="nt";b.dataset.tag=t;b.textContent="#"+t;box.append(b)}
  b.setAttribute("aria-pressed","true")}i.value=""};
const njump=(f,n)=>{const ta=f.querySelector("textarea"),h=nheads(ta.value)[n];if(!h)return;if(ta.hidden)f.querySelector(".pvb")?.click();if(narrow())ninfo(f,false);
 ta.focus({preventScroll:true});ta.setSelectionRange(h.o,h.o);const c=caret(ta,h.o);ta.scrollTop+=c.y-ta.getBoundingClientRect().top-c.lh};
// 나란히(2026-12-17): 1200px 이상에서 「나란히」 를 켜면 글 칸 오른쪽에 미리보기가 늘 보이고, 쓰다 0.5초 쉬면 다시 그린다. 켠 것은 기기에 기억(nsplit).
// 나무와 목록 옆이라 편집기 폭이 적는 칸 하나(--entry-w)보다 좁으면 단추를 숨기고 바꿔 보기로 돌아간다. 「글만 보기」 로 넓히면 다시 나란히다
const NSPLIT="nsplit",WIDE=matchMedia("(min-width:1200px)"),nsplitOn=()=>{try{return localStorage.getItem(NSPLIT)==="1"}catch{return false}};
let nsn=0,nsq=0;
const ndraw=async f=>{const n=++nsn,h=await pvHtml(f.querySelector("textarea").value);if(n===nsn&&f.classList.contains("split"))f.querySelector(".pv").innerHTML=h==null?'<p class="m">미리볼 수 없어요</p>':h||'<p class="m">쓴 글이 없어요</p>'};
const nsplit=f=>{const fit=WIDE.matches&&!(f.clientWidth<parseFloat(token("--entry-w"))),on=fit&&nsplitOn(),ta=f.querySelector("textarea"),v=f.querySelector(".pv"),b=f.querySelector(".pvb");if(!v)return;
 const sp=f.querySelector(".nsp");sp.hidden=!fit;sp.setAttribute("aria-pressed",String(nsplitOn()));if(on===f.classList.contains("split"))return;f.classList.toggle("split",on);
 ta.hidden=false;v.hidden=!on;if(b){b.textContent="미리보기";b.setAttribute("aria-pressed","false")}if(on)ndraw(f)};
// 새 노트의 틀 고르기(2026-12-21, 노트 0-6). 위 막대의 select.ntype 에서 틀을 고르면 그 틀이 새 노트의 틀이 되고(edit.js 가 보낸다), 그 틀의 본문 틀(option 의 data-body)이 제목 줄 아래에 채워진다.
// 제목 줄 아래에 쓴 글이 있으면 글은 건드리지 않는다. 앞서 채운 글 그대로면 쓴 글이 아니라서 새 틀의 글로 바꾸고, 「틀 없음」 이나 본문 틀이 없는 틀이면 걷는다.
// 자리 표시는 DB(core.type_body)와 같은 순서로 바꾼다: {{date}} 는 정보 칸의 날짜, {{weekday}} 는 그날 요일, {{time}} 은 지금 시각, {{title}} 은 고를 때의 첫 줄이다.
// 제목 없이 채운 글은 쓴 글이 아니다(ta.seed, 쓰던 글로 남지 않는다). 고른 틀은 이 기기에 적어 두고(ntype) 쓰던 글이 남아 있을 때만 되살린다. 남기면 edit.js 가 지운다
const NTYPE="ntype",nbody=s=>s.selectedOptions[0]?.dataset.body||"";
const ntpl=(f,body,title)=>{const d=f.querySelector("[name=day]")?.value||"",n=new Date,t=/^\d{4}-\d\d-\d\d$/.test(d)?new Date(d+"T00:00"):n;
 return body.replaceAll("{{date}}",`${t.getFullYear()}-${z(t.getMonth()+1)}-${z(t.getDate())}`).replaceAll("{{weekday}}","일월화수목금토"[t.getDay()]).replaceAll("{{time}}",z(n.getHours())+":"+z(n.getMinutes())).replaceAll("{{title}}",()=>title).trim()};
const ntype=s=>{const f=nedOf(s),ta=f.querySelector("textarea"),v=ta.value,i=v.indexOf("\n"),line=i<0?v:v.slice(0,i),title=line.trim(),rest=(i<0?"":v.slice(i+1)).trim(),was=ntpl(f,f.tb||"",title);
 f.tb=nbody(s);try{if(s.value)localStorage.setItem(NTYPE,s.value);else localStorage.removeItem(NTYPE)}catch{}
 const now=ntpl(f,f.tb,title);if(rest?rest!==was:!now)return;const bare=!title||v===ta.seed;
 ta.value=now?line+"\n\n"+now+"\n":line;if(bare)ta.seed=ta.value;if(ta.hidden)f.querySelector(".pvb")?.click();ta.dispatchEvent(new Event("input",{bubbles:true}));
 if(!coarse())ta.focus({preventScroll:true});ta.setSelectionRange(line.length,line.length);ta.scrollTop=0};
document.addEventListener("focusin",e=>{const f=field(e.target)&&nedOf(e.target),t=f&&f.querySelector(".ntools");if(t&&e.target.bar&&e.target.bar.parentNode!==t)t.append(e.target.bar)});
document.addEventListener("input",e=>{const f=nedOf(e.target);if(f&&e.target.matches("textarea")){nsync(f);nsaved(f);if(f.classList.contains("split")){clearTimeout(nsq);nsq=setTimeout(()=>ndraw(f),500)}}else if(f&&e.target.matches("[name=title]"))nsync(f)});
document.addEventListener("change",e=>{if(e.target?.matches?.("form.ned .ntag"))ntag(e.target);else if(e.target?.matches?.("form.ned select.ntype"))ntype(e.target)});
document.addEventListener("click",e=>{const f=nedOf(e.target);if(!f)return;if(e.target.closest(".ninfo"))return ninfo(f);if(e.target.closest(".nfoc"))return nfoc(f);if(e.target.closest(".nsp")){try{localStorage.setItem(NSPLIT,nsplitOn()?"0":"1")}catch{}return nsplit(f)}if(e.target.closest(".nshut"))return ninfo(f,false);
 const b=e.target.closest(".ntoc button");if(b)njump(f,+b.dataset.n)});
document.addEventListener("keydown",e=>{const any=typeof document.querySelector==="function"?document.querySelector("form.ned"):null,f=nedOf(e.target)||(e.target===document.body?any:null);if(!any||e.isComposing)return;
 if((e.metaKey||e.ctrlKey)&&e.code==="Backslash"){e.preventDefault();return framed()?nfoc(any):ninfo(any)}
 if(!f)return;
 if(e.key==="Enter"&&e.target.matches?.("input")){e.preventDefault();if(e.target.matches(".ntag"))ntag(e.target);return}
 if(e.key!=="Escape"||e.defaultPrevented)return;if(narrow()&&nopen(f))return ninfo(f,false);if(!e.target.matches?.("input,select"))f.querySelector(".nback").click()});
// 웹에서 담기(북마클릿, 2026-12-15): /notes/new#title=&url=&text= 로 열리면 「제목, 고른 문장 인용, 링크」 글을 만들고 주소에서 # 을 지운다. # 뒤는 서버로 가지 않는다.
// 주소는 http·https 만 링크로 만들고(붙여넣기의 링크와 같은 이스케이프), 글 칸에는 값으로만 넣는다
const clip=()=>{const p=new URLSearchParams(location.hash.slice(1));if(!["title","url","text"].some(k=>p.has(k)))return "";history.replaceState(null,"",location.pathname+location.search);
 const title=(p.get("title")||"").replace(/\s+/g," ").trim().slice(0,300),raw=(p.get("url")||"").replace(/[\x00-\x20]/g,""),
  text=(p.get("text")||"").slice(0,2000).trim(),quote=text&&text.split("\n").map(l=>("> "+l).trimEnd()).join("\n"),
  url=/^https?:\/\//i.test(raw)?raw.replace(/\(/g,"%28").replace(/\)/g,"%29").replace(/</g,"%3C").replace(/>/g,"%3E"):"";
 return [title,quote,url&&`[${(title||url).replace(/\[/g,"(").replace(/\]/g,")")}](${url})`].filter(Boolean).join("\n\n")};
// 채비: 접은 상태를 되살리고, 글 칸 도우미의 단추 줄을 만들게 한 뒤(가짜 focusin) 위 막대로 옮긴다. 마우스 기기에서는 글 끝에 커서를 둔다.
// 화면이 뜰 때와, 노트 화면이 편집기를 가운데 칸에 바꿔 끼웠을 때(engram:reloaded, 노트 4-2) 편집기마다 한 번 한다. 편집기가 빠졌으면 「글만 보기」 표시를 걷는다
const ninit=()=>{const f=typeof document.querySelector==="function"&&document.querySelector("form.ned");if(!f)return void document.body?.classList?.remove("nfocus");if(f.ready)return;f.ready=1;
 if(document.querySelector("main>details.ntree~form.ned")){const b=document.createElement("button");b.type="button";b.className="nfoc";b.textContent="글만 보기";b.title="메뉴와 목록, 정보 칸 접기 (Cmd+\\)";f.querySelector(".ninfo").before(b)}
 nfocus(f);const ta=f.querySelector("textarea"),ty=f.querySelector("select.ntype");
 if(ty){let k="";try{k=localStorage.getItem("engram:draft:note:"+location.pathname)&&localStorage.getItem(NTYPE)||""}catch{}if(k&&[...ty.options].some(o=>o.value===k))ty.value=k;f.tb=nbody(ty)}
 ta.dispatchEvent(new Event("focusin",{bubbles:true}));nsync(f);
 const sp=document.createElement("button");sp.type="button";sp.className="nsp";sp.textContent="나란히";sp.setAttribute("aria-label","글과 미리보기 나란히");f.querySelector(".nfoc,.ninfo").before(sp);
 nsplit(f);if(typeof ResizeObserver==="function")new ResizeObserver(()=>nsplit(f)).observe(f);f.addEventListener("submit",()=>setTimeout(()=>{f.classList.remove("split");nsplit(f)}));
 // 담은 글은 쓰던 글 뒤에 잇고, input 으로 알려 기기 보관(edit.js)과 위 막대 제목이 따라오게 한다(# 을 지운 뒤 새로고침해도 남는다)
 // 제목만 온 것(빠른 열기 Shift+Enter 의 #title=)은 직접 쓴 글이 아니다. 그대로 나가면 쓰던 글로 남지 않게 채운 글을 적어 둔다(ta.seed, edit.js 의 dsync 가 본다)
 const bare=/^#title=[^&]*$/.test(location.hash),c=f.dataset.id?"":clip();if(c){const was=ta.value.replace(/\s+$/,"");ta.value=was?was+"\n\n"+c:c;if(bare&&!was)ta.seed=ta.value;ta.dispatchEvent(new Event("input",{bubbles:true}))}
if(!coarse()){ta.focus();ta.setSelectionRange(ta.value.length,ta.value.length)}};
{const cur=()=>typeof document.querySelector==="function"&&document.querySelector("form.ned");
 FRAME.addEventListener?.("change",()=>{const f=cur();if(f)nfocus(f)});WIDE.addEventListener?.("change",()=>{const f=cur();if(f)nsplit(f)});
 document.addEventListener("engram:reloaded",ninit);ninit()}
})();
