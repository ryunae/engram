// 당겨서 새로고침(2026-11-29). 손가락으로 화면 맨 위에서 아래로 당겼다 놓으면 새로 읽는다. 홈 화면 앱(아이폰·아이패드)에는 브라우저의 당겨서 새로고침이 없다.
// 브라우저 탭에서도 같은 동작으로 대신한다(맨 위에서 아래로 끄는 손가락만 막는다). 마우스·펜으로는 일어나지 않는다(터치 이벤트만 듣는다).
// 맨 위가 아니거나, 위로 스크롤된 칸·글칸·달력·그림판·끌기 손잡이·창·아래 탭 안에서 시작하면 하지 않는다(그쪽 손가락 동작을 그대로 둔다).
// 1분 새로 고침(refresh.js)이 있는 화면은 main 만 갈아 끼우고, 쓰는 중이면(dirty) 새로 읽지 않고 그렇다고 알린다(쓰던 글을 잃지 않게).
(()=>{const FAR=64,MAX=110;let y0=null,x0=0,on=false,d=0,box=null,ing=false,shut=0;
const top=()=>(scrollY||document.documentElement.scrollTop||0)<=0,
skip=t=>{if(!t?.closest||t.closest("input,textarea,select,[contenteditable],canvas,dialog,.cal,.grip,[draggable=true],.tabs"))return true;
for(let e=t;e&&e!==document.body;e=e.parentElement)if(e.scrollTop>0)return true;return false},
el=()=>{if(!box){box=document.createElement("div");box.setAttribute("id","pull");box.setAttribute("role","status");box.setAttribute("aria-live","polite");
box.innerHTML='<svg class="i" aria-hidden="true"><use href="#i-arrow-down"/></svg><span></span>';document.body.append(box)}return box},
show=(cls,text,at)=>{const b=el();clearTimeout(shut);b.className=cls;b.querySelector("span").textContent=text;b.style.translate=at==null?"":`0 ${at}px`},
hide=()=>{if(box){box.className="";box.style.translate=""}},
say=t=>{show("said",t,null);shut=setTimeout(hide,2400)},
fresh=async()=>{ing=true;show("ing","새로고침 중",null);try{
if(typeof reload!=="function"){location.reload();return}
if(typeof dirty==="function"&&dirty())return say("쓰는 중이라 새로고침하지 않았어요");
const doc=await page().catch(()=>null);if(!doc?.querySelector("main"))return say("연결이 안 돼 새로고침하지 못했어요");
if(built(doc)!==built(document)){location.reload();return}
await reload(false,null,doc);hide()}finally{ing=false}};
addEventListener("touchstart",e=>{y0=null;on=false;if(ing||e.touches.length!==1||!top()||skip(e.target)||document.querySelector(".dragging,dialog[open]"))return;
y0=e.touches[0].clientY;x0=e.touches[0].clientX},{passive:true});
addEventListener("touchmove",e=>{if(y0==null)return;if(e.touches.length!==1){y0=null;if(on){on=false;hide()}return}
const t=e.touches[0],dy=t.clientY-y0,dx=t.clientX-x0;
if(!on){if(!top()||dy<0||Math.abs(dx)>=dy){if(Math.abs(dx)>10||dy<-4||!top())y0=null;return}on=true}
if(e.cancelable)e.preventDefault();d=Math.min(MAX,Math.max(0,dy)*.5);
show(d>=FAR?"pulling ready":"pulling",d>=FAR?"놓으면 새로고침":"당겨서 새로고침",d)},{passive:false});
const end=e=>{const go=on&&d>=FAR&&e.type==="touchend";y0=null;on=false;d=0;if(go)fresh();else if(!ing&&box?.classList.contains("pulling"))hide()};
addEventListener("touchend",end,{passive:true});addEventListener("touchcancel",end,{passive:true})})();
