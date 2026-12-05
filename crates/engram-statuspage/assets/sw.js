// 오프라인 읽기(2026-11-28). HTTPS 문(`[status] serve_port`, tailscale serve 뒤)에서만 등록된다. 127.0.0.1·tailnet IP 쪽은 http 라 등록하지 않는다.
// 화면(페이지)은 늘 맥에 먼저 묻는다. 답이 오면 그 답을 보이고 사본을 남긴다. 답이 없을 때만 남긴 사본에 「저장한 화면」 띠를 얹어 보인다.
// 해시 주소 파일(/a/…), 이미지(/img/…), 아이콘·글꼴은 바뀌지 않으므로 사본을 먼저 쓴다. 고치기(/edit)와 그 밖의 요청은 손대지 않는다.
// 이 파일을 고쳐도 브라우저는 다음 열 때 새 판을 받는다(/sw.js 는 no-cache). 판을 올리면 옛 사본 상자를 지운다.
const PAGES="engram-pages-v1",FILES="engram-files-v1",KEEP=150,WAIT=8000;
const SKIP=["/edit","/seen","/sw.js","/image","/file","/preview","/restore-check","/calendar.ics","/canvas.json"];
const fixed=p=>p.startsWith("/a/")||p.startsWith("/img/")||/^\/[\w.-]+\.(png|ico|woff2|webmanifest)$/.test(p);
const kept=r=>r.ok&&!/no-store/.test(r.headers.get("Cache-Control")||"");
self.addEventListener("install",()=>self.skipWaiting());
self.addEventListener("activate",e=>e.waitUntil((async()=>{for(const k of await caches.keys())if(k!==PAGES&&k!==FILES)await caches.delete(k);await self.clients.claim()})()));
self.addEventListener("fetch",e=>{const r=e.request,u=new URL(r.url);
if(r.method!=="GET"||u.origin!==location.origin||SKIP.some(s=>u.pathname===s||u.pathname.startsWith(s+"/"))||u.pathname.endsWith("/export"))return;
if(fixed(u.pathname))e.respondWith(file(r));else if(r.mode==="navigate")e.respondWith(page(r))});
async function file(r){const c=await caches.open(FILES),hit=await c.match(r);if(hit)return hit;
const res=await fetch(r);if(kept(res))c.put(r,res.clone()).catch(()=>{});return res}
async function page(r){const c=await caches.open(PAGES);let res=null;
try{const stop=new AbortController(),t=setTimeout(()=>stop.abort(),WAIT);res=await fetch(r,{signal:stop.signal});clearTimeout(t)}catch(_){res=null}
if(res){if(res.status===200&&(res.headers.get("Content-Type")||"").startsWith("text/html"))save(c,r,res.clone());return res}
const hit=await c.match(r);if(hit)return marked(hit);
return new Response('<!doctype html><html lang="ko"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>연결 안 됨 - Engram</title></head><body><main><h1>연결이 안 돼요</h1><p>맥에 닿지 않고, 이 화면은 이 기기에 저장한 적이 없어요. Tailscale 이 켜져 있는지 보고 다시 열어 주세요.</p></main></body></html>',{status:503,headers:{"Content-Type":"text/html; charset=utf-8","Cache-Control":"no-store","Content-Security-Policy":"default-src 'none'"}})}
async function save(c,r,res){try{const h=new Headers(res.headers);h.set("X-Engram-Saved",String(Date.now()));h.delete("Content-Encoding");h.delete("Content-Length");
await c.delete(r);await c.put(r,new Response(await res.blob(),{status:200,headers:h}));
const keys=await c.keys();for(const k of keys.slice(0,Math.max(0,keys.length-KEEP)))await c.delete(k)}catch(_){}}
async function marked(hit){const at=new Date(Number(hit.headers.get("X-Engram-Saved"))||0),two=n=>String(n).padStart(2,"0");
const when=`${at.getMonth()+1}/${at.getDate()} ${two(at.getHours())}:${two(at.getMinutes())}`;
const html=(await hit.text()).replace('<main id="main">',`<main id="main"><p class="offline" role="status">연결이 끊겨 ${when}에 저장한 화면이에요. 고친 내용은 연결되면 저장돼요.</p>`);
const h=new Headers(hit.headers);h.set("Cache-Control","no-store");h.delete("Content-Length");return new Response(html,{status:200,headers:h})}
