// 빠른 이동(2026-11-27). ⌘K(맥)나 Ctrl+K 로 연다. 메뉴의 화면 이름을 글자로 좁혀 Enter 로 가고, 맞는 화면이 없으면 그 말로 검색한다.
// 화면 목록은 따로 두지 않고 지금 페이지의 메뉴(nav 의 링크)를 읽는다. 다시 누르거나 Escape, 바깥을 누르면 닫힌다.
(()=>{let box=null;
const links=()=>{const seen=new Set(),out=[];for(const a of document.querySelectorAll("nav a[href]")){const h=a.getAttribute("href"),t=a.textContent.trim();
if(!t||seen.has(h))continue;seen.add(h);out.push([h,t])}return out},
shut=()=>{const b=box;box=null;if(b){if(b.open)b.close();b.remove()}},
draw=()=>{const q=box.querySelector("input").value.trim(),ul=box.querySelector("ul"),low=q.toLowerCase();ul.textContent="";
const hits=links().filter(([,t])=>t.toLowerCase().includes(low));if(q)hits.push(["/search?q="+encodeURIComponent(q),"'"+q+"' 검색"]);
hits.forEach(([h,t],i)=>{const li=document.createElement("li"),a=document.createElement("a");a.setAttribute("href",h);a.textContent=t;if(!i)a.className="on";li.append(a);ul.append(li)})},
move=d=>{const all=[...box.querySelectorAll("a")],i=all.findIndex(a=>a.className==="on");if(!all.length)return;
const n=(i+d+all.length)%all.length;all.forEach((a,k)=>{a.className=k===n?"on":""});const li=all[n].parentNode,ul=li.parentNode,t=li.offsetTop-ul.offsetTop;
if(t<ul.scrollTop)ul.scrollTop=t;else if(t+li.offsetHeight>ul.scrollTop+ul.clientHeight)ul.scrollTop=t+li.offsetHeight-ul.clientHeight},
open=()=>{const was=box&&box.open;shut();if(was)return;box=document.createElement("dialog");box.className="go";box.setAttribute("aria-label","빠른 이동");
const i=document.createElement("input");i.setAttribute("type","search");i.setAttribute("placeholder","화면 이름이나 검색어");i.setAttribute("aria-label","빠른 이동");i.setAttribute("maxlength","200");
box.append(i,document.createElement("ul"));document.body.append(box);box.showModal();draw();i.addEventListener("input",draw);
box.addEventListener("keydown",e=>{if(e.isComposing)return;if(e.key==="ArrowDown"||e.key==="ArrowUp"){e.preventDefault();move(e.key==="ArrowDown"?1:-1)}
else if(e.key==="Enter"){e.preventDefault();const a=box.querySelector("a.on");if(a)location.assign(a.getAttribute("href"))}});
const d=box;d.addEventListener("close",()=>{if(box===d)shut()});d.addEventListener("click",e=>{if(e.target===d)shut()})};
document.addEventListener("keydown",e=>{if((e.metaKey||e.ctrlKey)&&!e.altKey&&!e.shiftKey&&e.key.toLowerCase()==="k"){e.preventDefault();open()}})})();
