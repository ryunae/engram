// 리베레토 연결(모듈 libretto)의 동작. 리베레토 화면(/libretto…)과 노트 화면에 싣는다.
// 1) 노트 곁 칸의 리베레토 칸(#libside)을 /libretto/side 로 받아 채운다. 주인 기기가 아니거나 연결이 꺼졌으면 빈 글이라 숨긴 채 둔다.
// 2) 단추(button[data-lib])의 동작을 POST /libretto/act 로 보낸다(화면 서버가 칸을 거르고 소유자 토큰으로 API 에 넘긴다).
//    성공하면 답의 화면(go, 없으면 지금 화면)을 ?did=<알림 코드> 로 다시 연다. 실패하면 단추 줄 아래 알림 칸에 까닭을 적는다.
// 브라우저 대화 상자(alert·confirm·prompt)는 쓰지 않는다.
(()=>{
const SAY={
 version_conflict:"확인한 뒤 노트가 바뀌었어요. 새로 고침해서 다시 확인해 주세요.",
 send_changed:"확인한 뒤 나갈 글이 바뀌었어요. 새로 고침해서 다시 확인해 주세요.",
 link_off:"리베레토 연결이 꺼져 있어요. 리베레토 화면에서 켠 뒤 보내 주세요.",
 link_not_ready:"리베레토로 보낼 준비가 안 됐어요. 설정 파일 [libretto] 에 url 과 token_file 이 있어야 해요.",
 link_sensitive:"민감 태그가 있거나 숨긴 영역에 든 노트라 보내지 않아요.",
 link_secret:"비밀번호나 토큰처럼 보이는 글이 있어 보내지 않아요.",
 link_not_note:"노트만 보내요.",
 link_no_title:"제목이 없어 보내지 않아요.",
 link_empty:"본문이 없어 보내지 않아요.",
 link_too_long:"글이 너무 길어 보내지 않아요.",
 send_open:"이 노트의 보내기가 아직 끝나지 않았어요. 새로 고침해서 확인해 주세요.",
 already_sent:"지난번에 보낸 글과 같아 다시 보내지 않아요.",
 not_sent:"아직 리베레토가 받은 적 없는 노트라 안 보내기로 할 것이 없어요.",
 send_busy:"지금 보내는 중이라 바꾸지 않았어요. 잠시 뒤 새로 고침해 주세요.",
 send_closed:"이미 끝났거나 취소한 보내기예요. 새로 고침해서 확인해 주세요.",
 not_found:"찾지 못했어요. 새로 고침해서 확인해 주세요.",
 not_owner:"주인 기기에서만 할 수 있어요.",
 view_only:"이 기기에서는 보기만 돼요.",
 edit_off:"수정 기능이 꺼져 있어요. 설정을 확인해 주세요.",
 forbidden:"소유자 토큰이 없거나 범위가 모자라요.",
 unauthorized:"소유자 토큰이 없거나 범위가 모자라요.",
 token_required:"소유자 토큰이 없거나 범위가 모자라요.",
 token_scope:"소유자 토큰이 없거나 범위가 모자라요.",
 bad_request:"보낸 값이 맞지 않아요. 새로 고침해서 다시 해 주세요.",
 api_timeout:"처리됐을 수 있어요. 새로 고침해서 확인해 주세요.",
 internal:"처리됐을 수 있어요. 새로 고침해서 확인해 주세요.",
 api_down:"Engram에 연결할 수 없어요. 잠시 뒤 다시 해 주세요.",
 "":"Engram에 연결할 수 없어요. 잠시 뒤 다시 해 주세요."};
const why=(j,code)=>{const e=j?.error||"";return SAY[e]||(code?`처리하지 못했어요(${e||code}).`:SAY[""])};

// 노트 곁 칸의 리베레토 칸
const slot=document.getElementById("libside");
if(slot&&/^\d{1,18}$/.test(slot.dataset.item||"")){
 fetch("/libretto/side?item="+slot.dataset.item,{cache:"no-store"}).then(r=>r.ok?r.json():null).then(j=>{
  if(j&&typeof j.html==="string"&&j.html.trim())slot.outerHTML=j.html}).catch(()=>{});
}

// 단추
const call=async b=>{try{const r=await fetch("/libretto/act",{method:"POST",cache:"no-store",headers:{"X-Engram-Edit":"1","Content-Type":"application/json"},body:JSON.stringify(b)});return[r.status,await r.json().catch(()=>({}))]}catch{return[0,{}]}};
const num=s=>/^\d{1,15}$/.test(s||"")?Number(s):s;
document.addEventListener("click",async e=>{
 const b=e.target.closest("button[data-lib]");if(!b||b.disabled)return;
 const d=b.dataset,body={op:d.lib};
 if(d.lib==="switch")body.on=d.on==="true";
 for(const k of["item","version","id"])if(d[k]!==undefined)body[k]=num(d[k]);
 if(d.print!==undefined)body.print=d.print;
 if(d.resend==="true")body.resend=true;
 const row=b.closest(".btnrow"),said=row?.nextElementSibling?.matches?.(".said")?row.nextElementSibling:null;
 const btns=row?[...row.querySelectorAll("button")]:[b];
 btns.forEach(x=>x.disabled=true);b.setAttribute("aria-busy","true");
 if(said){said.textContent="보내는 중";said.classList.add("note")}
 const[code,j]=await call(body);
 if(code===200&&j.ok){
  const go=typeof j.go==="string"&&j.go.startsWith("/libretto/")?j.go:location.pathname;
  location.assign(go+"?did="+encodeURIComponent(j.did||""));return}
 btns.forEach(x=>x.disabled=false);b.removeAttribute("aria-busy");
 if(said){said.textContent=why(j,code);said.classList.remove("note")}
});
})();
