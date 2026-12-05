// 기기 시간대(2026-11-24). 일정의 날짜·시각은 시간대 없는 벽시계 값이고 서버에는 시간대 자료가 없다.
// 이 기기의 시간대 이름과 지금 UTC 와의 차이(분)를 ez 쿠키로 알려 주면 서버가 「오늘」과 기록 시각을 이 기기 기준으로 그리고,
// 집(서울)이 아닌 곳에서는 시각 일정 옆에 표시(.evz, data-at 는 그 일정의 벽시계, data-tz 는 그 시간대)를 단다. 그 표시에 이 기기의 시각을 곁들인다.
(()=>{try{
const D=Intl.DateTimeFormat().resolvedOptions().timeZone,H="Asia/Seoul";if(!/^[A-Za-z_]+(\/[A-Za-z0-9_+-]+){1,2}$/.test(D||""))return;
const v=`${D}~${-new Date().getTimezoneOffset()}`,had=/(?:^|; )ez=([^;]*)/.exec(document.cookie)?.[1];
if(had!==v){document.cookie=`ez=${v};path=/;max-age=31536000;samesite=lax`;
// 서버가 그린 화면은 옛 값 기준이다. 쿠키가 실제로 심겼을 때만, 집 시간대로 처음 온 때(그릴 것이 같다)는 빼고 한 번 다시 연다
if(document.cookie.includes(`ez=${v}`)&&(had||v!==H+"~540"))return location.reload()}
// t(UTC ms, 분 단위)에 z 의 벽시계를 UTC 인 것처럼 읽은 값
const wall=(t,z)=>{const p={};for(const x of new Intl.DateTimeFormat("en-US",{timeZone:z,hourCycle:"h23",year:"numeric",month:"numeric",day:"numeric",hour:"numeric",minute:"numeric"}).formatToParts(new Date(t)))p[x.type]=+x.value;
return Date.UTC(p.year,p.month-1,p.day,p.hour,p.minute)},
// z 의 벽시계 w 가 가리키는 순간. 서머타임이 바뀌는 날에도 맞게 두 번 맞춘다
inst=(w,z)=>{const t=w-(wall(w,z)-w);return w-(wall(t,z)-t)},p2=n=>String(n).padStart(2,"0"),
mark=()=>{for(const x of document.querySelectorAll(".evz[data-at]"))try{const base=x.dataset.z??=x.textContent,w=Date.parse(x.dataset.at+":00Z"),here=wall(inst(w,x.dataset.tz),D);
if(!(here>=0)||here===w){x.textContent=base;continue}const d=Math.floor(here/864e5)-Math.floor(w/864e5),t=new Date(here);
x.textContent=`${base} | 여기 ${p2(t.getUTCHours())}:${p2(t.getUTCMinutes())}${d<0?" 전날":d>0?" 다음 날":""}`}catch{}
// 일정의 시간대 칸에 이 기기가 있는 곳을 더한다
if(D!==H)for(const s of document.querySelectorAll('select[name=tz]'))if(![...s.options].some(o=>o.value===D))s.append(new Option(D.split("/").pop().replace(/_/g," ")+" (여기)",D))};
mark();document.addEventListener("engram:reloaded",mark)}catch{}})();
