// 원고 「목록」 보기와 옮기기 창(write_list.rs). 칩과 찾기 칸으로 거르기, 여러 개 고르기, 묶음 옮기기와 되돌리기, 진행 한 번에 바꾸기.
// 표는 서버가 원고 나무 전체(/ms/tree)로 그려 둔 것이고 거르기는 서버를 다시 부르지 않는다.
// 본문 검색(.wlist[data-body])만 서버가 찾은 글로 표를 다시 그린다. 그때 찾기 칸의 말은 서버가 이미 건 것이라 여기서 거르지 않는다. q, all, reload 는 refresh.js, call 과 say 는 write.js 의 것이다.
(()=>{const{call,say}=wms,num=n=>n.toLocaleString("en-US"),
tell=(box,t)=>{const s=box&&q(box,".said");if(s)s.textContent=t},
root=()=>q(document,".write")?.dataset.root||"",
// 거르기와 고른 글. 옮기거나 바꾼 뒤 화면을 다시 읽어도(reload) 그대로 둔다
st={q:"",f:{},sel:new Set},
rows=()=>all(".wl .wlr"),
picked=()=>rows().filter(r=>st.sel.has(r.dataset.ms)),
// 칩은 같은 묶음 안에서는 「또는」, 묶음 사이는 「그리고」다. 안 보이게 된 글은 고른 것에서 뺀다(안 보이는 글이 같이 옮겨지지 않게)
apply=()=>{const list=q(document,".wlist");if(!list)return;const body="body"in list.dataset,want=body?"":st.q.trim().toLowerCase();let shown=0,spots=0;
for(const r of rows()){const ok=(!want||r.dataset.find.includes(want))&&Object.entries(st.f).every(([k,s])=>!s.size||(k==="cast"||k==="setting"?r.dataset[k].split(" ").some(x=>s.has(x)):s.has(r.dataset[k])));r.hidden=!ok;if(ok){shown++;spots+=+r.dataset.hits||0}else st.sel.delete(r.dataset.ms)}
const fn=q(list,".wlfn");if(fn)fn.textContent=`글 ${shown} | ${num(spots)}곳`;
for(const g of all(".wl .wlg")){let n=0,c=0;for(let x=g.nextElementSibling;x?.matches(".wlr");x=x.nextElementSibling)if(!x.hidden){n++;c+=+x.dataset.n||0}g.hidden=!n;q(g,".gn").textContent=`${n} | ${num(c)}자`}
const none=q(list,".wlnone");if(none)none.hidden=!!shown;
for(const c of all(".wlchips .chip"))c.setAttribute("aria-pressed",String(!!st.f[c.dataset.f]?.has(c.dataset.v)));
const box=q(list,".wlq");if(!body&&box&&box.value!==st.q)box.value=st.q;mark()},
// 고른 줄 표시와 아래의 묶음 막대
mark=()=>{const list=q(document,".wlist");if(!list)return;let n=0,c=0,seen=0;
for(const r of rows()){const on=st.sel.has(r.dataset.ms);r.classList.toggle("sel",on);q(r,"input").checked=on;if(!r.hidden)seen++;if(on){n++;c+=+r.dataset.n||0}}
const every=q(list,".wlall");if(every){every.checked=!!n&&n===seen;every.indeterminate=!!n&&n<seen}
const bar=q(list,".wlsel");bar.hidden=!n;q(bar,".wln").textContent=`${n}개 선택 | ${num(c)}자`},
// 진행 한 번에 바꾸기. 글마다 ms-set 을 차례로 보낸다. 판이 어긋난 글은 건너뛰고 몇 개가 안 됐는지 알린다(그 글은 고른 채로 남는다)
setall=async s=>{const v=s.value,bar=s.closest(".wlsel");if(!v||bar.busy)return;bar.busy=1;tell(bar,"");const bad=[];
for(const r of picked()){const[c]=await call({op:"ms-set",id:+r.dataset.ms,version:+r.dataset.version,scene_status:v==="-"?"":v});if(c!==200)bad.push(r.dataset.ms)}
st.sel=new Set(bad);await reload();if(bad.length)tell(q(document,".wlsel"),`${bad.length}개는 바꾸지 못했어요. 다른 곳에서 먼저 바뀌었을 수 있어요. 새로 불러왔으니 다시 해 주세요.`)},
// 옮기기 창. 옮길 글 자신과 그 아래(data-path 에 그 글이 든 곳), 모두가 지금 든 곳은 고를 수 없다. 열려 있는 동안은 dialog[open] 이라 1분 새로 고침이 쉰다
KEY=()=>"engram.ms.recent."+root(),
recent=()=>{try{const a=JSON.parse(localStorage.getItem(KEY()));return Array.isArray(a)?a.map(String):[]}catch{return[]}},
remember=to=>{try{localStorage.setItem(KEY(),JSON.stringify([to,...recent().filter(x=>x!==to)].slice(0,3)))}catch{}},
dests=d=>[...d.querySelectorAll(".wall .opt")],
kids=o=>o.dataset.kids?o.dataset.kids.split(" "):[];
let mv=null;
const pick=(d,o)=>{mv.to=o?.dataset.dest||null;mv.sure=0;for(const x of d.querySelectorAll(".opt"))x.setAttribute("aria-selected",String(!!mv.to&&x.dataset.dest===mv.to));
const b=q(d,"[type=submit]"),n=mv.ids.length,many=n>1?`${n}개 `:"";b.disabled=!o;
b.textContent=!o?"옮길 곳을 선택해 주세요":o.dataset.name?`'${o.dataset.name}' 안으로 ${many}옮기기`:`맨 위로 ${many}옮기기`},
end=(d,k)=>{mv.end=k;for(const b of d.querySelectorAll("[data-end]"))b.setAttribute("aria-pressed",String(b.dataset.end===k))},
// 옮길 곳 찾기. 찾는 동안에는 최근에 옮긴 곳을 접는다
seek=d=>{const want=q(d,"[name=q]").value.trim().toLowerCase();let n=0;for(const o of dests(d)){o.hidden=!!want&&!o.textContent.toLowerCase().includes(want);if(!o.hidden)n++}
q(d,".wall-l").textContent=want?`찾은 곳 ${n}`:"모든 장";q(d,".wnone").hidden=!!n;const some=!!q(d,".wrecent").children.length;q(d,".wrecent-l").hidden=!some||!!want;q(d,".wrecent").hidden=!!want;
// 찾는 동안에는 맞는 첫 곳이 골라진다(단추에 그 이름이 보인다)
if(want)pick(d,dests(d).find(o=>!o.hidden&&!o.disabled)||null)},
open=(ids,from,title)=>{const d=q(document,"dialog.wfind");if(!d||!ids.length)return;mv={ids,to:null,end:"last",sure:0};say(d);
q(d,"h2").textContent=ids.length>1?`${ids.length}개 옮기기`:title?`'${title}' 옮기기`:"옮기기";
for(const o of dests(d)){const here=!!from&&o.dataset.dest===from;o.disabled=here||o.dataset.path.split(" ").some(x=>ids.includes(x));o.classList.toggle("here",here)}
const box=q(d,".wrecent"),ok=dests(d).filter(o=>!o.disabled);box.replaceChildren(...recent().map(id=>ok.find(o=>o.dataset.dest===id)?.cloneNode(true)).filter(Boolean));
q(d,"[name=q]").value="";seek(d);const to=q(box,".opt")||ok.find(o=>o.dataset.dest!==root())||ok[0];pick(d,to||null);end(d,"last");if(!to)say(d,"nowhere");d.showModal()},
body=(ids,parent,before)=>({op:"ms-move",...(ids.length>1?{ids:ids.map(Number)}:{id:+ids[0]}),parent:+parent,...(before&&{before:+before})}),
// 되돌리기에 쓸 자리. 옮기기 전에 든 그릇과, 그 그릇에서 뒤따르던(같이 옮기지 않는) 글을 적어 둔다. 같은 자리로 돌아갈 글끼리 한 묶음이다
places=(d,ids)=>{const runs=new Map;for(const o of dests(d)){const ks=kids(o);ks.forEach((k,i)=>{if(!ids.includes(k))return;const next=ks.slice(i+1).find(x=>!ids.includes(x))||"",key=o.dataset.dest+" "+next;
if(!runs.has(key))runs.set(key,[]);runs.get(key).push(k)})}return[...runs].map(([k,v])=>[...k.split(" "),v])},
// 옮긴 뒤 한 번 뜨는 「되돌리기」. main 밖에 두어 다시 읽어도 남는다. 20초 뒤나 다음 옮기기 때 사라진다
offer=(runs,n,name)=>{q(document,".wundo")?.remove();const box=document.createElement("div"),t=document.createElement("span"),b=document.createElement("button");box.className="wundo";box.setAttribute("role","status");
t.textContent=`${n>1?n+"개를 ":""}${name?`'${name}' 안으로`:"맨 위로"} 옮겼어요`;b.type="button";b.textContent="되돌리기";box.append(t,b);box.runs=runs;document.body.append(box);setTimeout(()=>box.busy||box.remove(),20000)},
undo=async b=>{const box=b.closest(".wundo");if(box.busy)return;box.busy=1;b.disabled=true;let bad=0;for(const[parent,next,ids]of box.runs){const[c]=await call(body(ids,parent,next));if(c!==200)bad++}
await reload();b.remove();q(box,"span").textContent=bad?"일부는 되돌리지 못했어요. 새로 불러왔으니 확인해 주세요.":"되돌렸어요";setTimeout(()=>box.remove(),4000)},
// 여러 개는 ids 로 한 번에 보낸다. API 가 차례 순서로 줄 세워 넣고, 하나라도 안 되면 모두 그대로 둔다. 20개가 넘으면 한 번 더 묻는다
go=async d=>{if(d.busy||!mv?.to)return;const n=mv.ids.length;if(n>20&&!mv.sure){mv.sure=1;return tell(d,`${n}개를 한 번에 옮겨요. 맞으면 한 번 더 눌러 주세요.`)}
d.busy=1;say(d);const o=q(d,`.wall .opt[data-dest="${mv.to}"]`),before=mv.end==="first"&&kids(o).find(k=>!mv.ids.includes(k)),runs=places(d,mv.ids),[c,b]=await call(body(mv.ids,mv.to,before));d.busy=0;
if(c!==200)return say(d,b.error??"");remember(mv.to);d.close();st.sel.clear();await reload();offer(runs,n,o.dataset.name)};
// 찾아 바꾸기(목록의 「바꾸기」). 결과는 서버가 그려 둔 것이고(?find=…&to=…), 여기서는 줄 고르기, 50줄씩 더 보기, 바꾸기와 되돌리기를 한다.
// 꺼 둔 줄(off)과 편 줄 수(n)는 다시 읽어도 남고, 찾는 말이 바뀌면(ul 의 data-key) 처음으로 돌아간다. 접힌 줄은 바꾸지 않는다
const rep={key:"",off:new Set,n:50,open:0},
rrows=()=>all(".wlrs .wlrr"),
rmark=()=>{const ul=q(document,".wlrs"),box=q(document,".wlrep"),t=q(document,".wlrt");if(box&&t){if(ul)rep.open=1;box.hidden=!rep.open;t.setAttribute("aria-expanded",String(!!rep.open))}if(!ul)return;
if(ul.dataset.key!==rep.key){rep.key=ul.dataset.key;rep.off.clear();rep.n=50}let n=0,m=0;const rs=rrows();
rs.forEach((r,i)=>{r.hidden=i>=rep.n;const c=q(r,"input");if(!c)return;c.checked=!rep.off.has(r.dataset.ms);if(!r.hidden&&c.checked){n++;m+=+r.dataset.hits}});
const more=q(document,".wlrmore");if(more){more.hidden=rs.length<=rep.n;q(more,".num").textContent=Math.max(rs.length-rep.n,0)}
const go=q(document,".wlrdo");if(go&&!go.closest(".wlrgo").busy){go.disabled=!n;go.textContent=n?`선택한 글 ${n}개에서 ${num(m)}곳 바꾸기`:"바꿀 글을 선택해 주세요"}},
WHY={changed:"그 사이 수정된 글",big:"4만 자가 넘는 글",gone:"없어진 글",none:"그 말이 없는 글"},
skipped=l=>{const by={};for(const x of l)by[x.reason]=(by[x.reason]||0)+1;return Object.entries(by).map(([k,n])=>`${WHY[k]||"다른 글"} ${n}개`).join(", ")},
// 바꾼 뒤의 「되돌리기」. main 밖에 두어 다시 읽어도 남는다. 닫거나 다음에 바꾸거나 옮길 때까지 있다
swapped=out=>{q(document,".wundo")?.remove();const box=document.createElement("div"),t=document.createElement("span"),b=document.createElement("button"),x=document.createElement("button");box.className="wundo wswap";box.setAttribute("role","status");
const n=out.done.length;t.textContent=(n?`글 ${n}개에서 ${num(out.hits)}곳을 바꿨어요`:"바꾼 글이 없어요")+(out.skipped.length?` | 건너뜀: ${skipped(out.skipped)}`:"");
b.type=x.type="button";b.className="wsundo";b.textContent="되돌리기";x.className="wsclose";x.textContent="닫기";box.rows=out.done.map(d=>[d.snapshot,d.version]);box.append(t,...(n?[b]:[]),x);document.body.append(box)},
swap=async b=>{const bar=b.closest(".wlrgo");if(bar.busy)return;const rs=rrows().filter(r=>!r.hidden&&q(r,"input")?.checked);if(!rs.length)return;bar.busy=1;b.disabled=true;say(bar);
const[c,out]=await call({op:"ms-replace",id:+root(),find:b.dataset.find,with:b.dataset.with,..."case"in b.dataset&&{case:true},rows:rs.map(r=>[+r.dataset.ms,+r.dataset.version])});bar.busy=0;
if(c!==200){b.disabled=false;return say(bar,out.error??"")}await reload();swapped(out)},
unswap=async b=>{const box=b.closest(".wundo");if(box.busy)return;box.busy=1;b.disabled=true;const[c,out]=await call({op:"ms-unreplace",id:+root(),rows:box.rows});
if(c!==200){box.busy=0;b.disabled=false;q(box,"span").textContent="되돌리지 못했어요. 다시 눌러 주세요.";return}
await reload();b.remove();const bad=out.skipped.length;q(box,"span").textContent=bad?`${out.done.length}개를 되돌렸어요. ${skipped(out.skipped)}는 그대로 뒀어요.`:"되돌렸어요";if(!bad)setTimeout(()=>box.remove(),4000)};
// 본문 검색과 「목록으로」. 주소만 바꾸고 화면을 다시 읽어 켜 둔 칩을 지킨다. 다시 읽기가 없으면 그 주소로 그냥 간다
seekbody=async href=>{if(typeof reload!=="function")return location.assign(href);st.q="";history.replaceState(history.state,"",href);await reload()};
self.wlMove={open,go};
addEventListener("submit",e=>{const f=e.target;if(f.matches?.("form.wlrep")){e.preventDefault();if(!f.find.value)return;return seekbody(f.getAttribute("action")+"?"+new URLSearchParams([...new FormData(f)].filter(([,v])=>v!=="")))}
if(!f.matches?.("form.wlbar"))return;e.preventDefault();if(!f.q.value.trim())return;seekbody(f.getAttribute("action")+"?"+new URLSearchParams(new FormData(f)))});
addEventListener("click",e=>{const t=e.target,chip=t.closest?.(".wlchips .chip");if(chip){const s=st.f[chip.dataset.f]||=new Set;if(!s.delete(chip.dataset.v))s.add(chip.dataset.v);wms.moved?.("list");return apply()}
if(t.closest?.(".wlx")){st.sel.clear();return mark()}
const back=t.closest?.("a.wlback,a.wlmore");if(back){e.preventDefault();if(back.matches(".wlback"))rep.open=0;return seekbody(back.getAttribute("href"))}
if(t.closest?.(".wlrt")){rep.open=!rep.open||q(document,".wlrs")?1:0;rmark();if(rep.open)q(document,".wlrq")?.focus();return}
if(t.closest?.(".wlrmore")){rep.n+=50;return rmark()}const go=t.closest?.(".wlrdo");if(go)return swap(go);
if(t.closest?.(".wsclose"))return t.closest(".wundo").remove();const su=t.closest?.(".wsundo");if(su)return unswap(su);
if(t.closest?.(".wlmv")){const rs=picked(),ps=new Set(rs.map(r=>r.dataset.parent));return open(rs.map(r=>r.dataset.ms),ps.size===1?[...ps][0]:"",rs.length===1?q(rs[0],".tt").textContent:"")}
const o=t.closest?.("dialog.wfind .opt");if(o)return o.disabled||pick(o.closest("dialog"),o);const k=t.closest?.("dialog.wfind [data-end]");if(k)return end(k.closest("dialog"),k.dataset.end);
const u=t.closest?.(".wundo:not(.wswap) button");if(u)undo(u)});
addEventListener("change",e=>{const t=e.target;if(t.matches?.(".wlall")){for(const r of rows())if(!r.hidden)t.checked?st.sel.add(r.dataset.ms):st.sel.delete(r.dataset.ms);return mark()}
if(t.matches?.(".wlrr input")){const id=t.closest(".wlrr").dataset.ms;t.checked?rep.off.delete(id):rep.off.add(id);return rmark()}
if(t.matches?.(".wlr input")){const id=t.closest(".wlr").dataset.ms;t.checked?st.sel.add(id):st.sel.delete(id);return mark()}if(t.matches?.(".wlset"))setall(t)});
addEventListener("input",e=>{const t=e.target;if(t.matches?.(".wlq")){st.q=t.value;apply()}else if(t.matches?.("dialog.wfind [name=q]"))seek(t.closest("dialog"))});
// 다시 읽은 화면에 없는 글은 고른 것에서 뺀다
const again=()=>{const have=new Set(rows().map(r=>r.dataset.ms));for(const id of[...st.sel])if(!have.has(id))st.sel.delete(id);apply();rmark()};
apply();rmark();addEventListener("pageshow",again);document.addEventListener("engram:reloaded",again);})();
