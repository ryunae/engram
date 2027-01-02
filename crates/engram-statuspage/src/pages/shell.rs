//! 메뉴, 검색 칸, 문서 틀.

use super::*;
use engram_core::module::Modules;
use std::sync::{LazyLock, OnceLock};

use crate::assets::{
    self, CANVAS_JS, COMPOSE, CSS_TYPE, DEVBOARD_JS, EDIT, EDITOR, ICON_HEAD, ICON_SPRITE, JS_TYPE, LEDGER_JS, LEDGER_TAG, LIBRETTO_JS,
    LIBRETTO_TAG, MOTION, MOTION_TAG, REFRESH, SHEETS, WLIST_JS, WLIST_TAG, WRITE_JS, WRITE_TAG, ZONE,
};

/// 1분 새로 고침. 5분 넘게 아무도 건드리지 않은 화면은 5분에 한 번만 다시 받는다(밤새 켜 둔 화면이 매분 API 를 부르지 않게).
/// 다시 건드리거나 가려졌던 화면이 다시 보이면, 마지막으로 받은 지 1분이 넘었을 때 곧바로 다시 받는다.
/// `act` 는 마지막으로 건드린 때(처음에는 연 때), `last` 는 마지막으로 다시 받은 때다. 쓰는 중(`busy`)이면 예전처럼 건너뛴다.
const TICK: &str = r#"(()=>{const IDLE=300000;let act=Date.now(),last=act,pend=0;
const tick=()=>{const n=Date.now();if(busy()||(n-act>=IDLE&&n-last<IDLE))return;last=n;return reload(1)},
soon=ms=>{if(!pend&&typeof setTimeout==="function")pend=setTimeout(()=>{pend=0;tick()},ms)},
touch=()=>{const n=Date.now(),was=act;act=n;if(n-was>=IDLE&&n-last>=60000)soon(5100)};
for(const t of["keydown","pointerdown","scroll"])addEventListener(t,touch,{capture:true,passive:true});
document.addEventListener("visibilitychange",()=>{if(!document.hidden&&Date.now()-last>=60000)soon(1000)});
setInterval(tick,60000)})();"#;
/// 연 기록(`/seen`). 화면이 뜰 때, 탭으로 돌아올 때, 쪽을 옮기지 않고 노트를 바꿔 끼웠을 때(`engram:opened`) 보낸다.
/// `/notes` 의 미리 읽기 칸은 주소가 그대로라, 고른 노트의 주소를 알림에 실어 보낸다(`detail`). 그래야 미리 읽은 노트도 「최근」 에 쌓인다.
const SEEN: &str = r#"(()=>{const seen=(how,p)=>fetch("/seen?p="+encodeURIComponent(p||location.pathname),{headers:{"X-Engram-Seen":how},cache:"no-store"}).catch(()=>{});
seen("load");document.addEventListener("visibilitychange",()=>{if(!document.hidden)seen("back")});document.addEventListener("engram:opened",e=>seen("load",e.detail))})();"#;
const MORE_CLOSE: &str = r#"document.addEventListener("click",e=>{const m=document.querySelector("details.more[open]");if(m&&!m.contains(e.target))m.open=false});document.addEventListener("keydown",e=>{const m=e.key==="Escape"&&document.querySelector("details.more[open]");if(m)m.open=false});"#;
const WEEK_SCROLL: &str = r#"matchMedia("(max-width:1199px)").matches&&document.querySelector(".week .day.today")?.scrollIntoView();"#;
/// 검색 화면은 글자로 찾은 목록을 먼저 보이고, 뜬 뒤 `more=1` 로 뜻으로만 찾은 줄까지 든 목록을 받아 갈아 끼운다.
/// 갈아 끼운 목록에는 `more` 를 붙여 1분 새로 고침(refresh.js 의 busy)이 되돌리지 않게 한다.
const FIND_MORE: &str = r#"{const u=new URL(location.href);if((u.searchParams.get("q")||"").trim()&&!u.searchParams.has("more")){u.searchParams.set("more","1");fetch(u,{cache:"no-store"}).then(r=>r.ok?r.text():"").then(t=>{const n=new DOMParser().parseFromString(t,"text/html").querySelector("main .sheet"),o=document.querySelector("main .sheet");if(n&&o){n.classList.add("more");o.replaceWith(n)}}).catch(()=>{})}}"#;
const SKIP: &str = r##"<a class="skip" href="#main">본문으로 건너뛰기</a>"##;
const BRAND: &str = r#"<a class="brand" href="/"><img src="/logo.png" alt="" width="20" height="20">Engram</a>"#;
const FIND: &str = r#"<form class="nfind" method="get" action="/search" role="search"><input type="search" name="q" maxlength="200" placeholder="검색 /" aria-label="검색"></form>"#;
/// `/` 는 옆 메뉴의 검색 칸으로 간다. 메뉴가 접혀 있으면(넓은 화면의 좁은 메뉴) 먼저 펼친다. 폰에는 검색 칸이 없어 아무 일도 없다.
/// `/notes` 에서는 그 화면의 「노트 검색」 칸으로 간다(노트 1-6): 지금 목록의 조건 안에서 좁히는 칸이다.
const SLASH: &str = r#"document.addEventListener("keydown",e=>{const i=e.key==="/"&&!e.metaKey&&!e.ctrlKey&&!e.altKey&&!e.target.closest?.("input,textarea,select,[contenteditable]")&&document.querySelector("nav .nfind input");if(!i)return;const n=document.querySelector('main form[action="/notes"] input[name=q]');if(n?.offsetParent){e.preventDefault();return n.focus()}const d=document.querySelector("nav details.navall");if(!i.offsetParent&&d&&d.offsetParent)d.open=true;if(i.offsetParent){e.preventDefault();i.focus()}});"#;
/// 펼친 옆 메뉴는 메뉴 바깥을 누르거나 Esc 로 접힌다. Esc 로 접으면 초점은 「더보기」로 돌아간다.
/// 오프라인 읽기(`assets/sw.js`). 서비스 워커는 HTTPS 에서만 되고, HTTPS 는 tailscale serve 문뿐이다. 127.0.0.1·tailnet IP 쪽(http)은 등록하지 않는다.
const OFFLINE: &str =
    r#"if(location.protocol==="https:"&&navigator.serviceWorker)navigator.serviceWorker.register("/sw.js").catch(()=>{});"#;
/// 늦게 채우는 칸(2026-12-30). `data-part="<주소>"` 자리를 그 주소의 `{"html"}` 로 바꾼다. 못 읽으면 자리를 치운다.
/// 1분 새로 고침(`engram:reloaded`)으로 자리가 다시 오면 5분 안에 읽은 것을 다시 쓴다.
const PARTS: &str = r#"{const got=new Map,fill=()=>document.querySelectorAll("[data-part]").forEach(x=>{const u=x.dataset?.part,old=got.get(u),put=h=>{if(!x.isConnected)return;const t=document.createElement("template");t.innerHTML=h;x.replaceWith(t.content)};
if(!u)return;if(old&&Date.now()-old.at<300000)return old.p.then(put);const p=fetch(u,{cache:"no-store"}).then(r=>r.ok?r.json():null).then(j=>typeof j?.html==="string"?j.html:null).catch(()=>null);
got.set(u,{at:Date.now(),p});p.then(h=>{if(h===null)got.delete(u);put(h||"")})});fill();document.addEventListener("engram:reloaded",fill)}"#;
const NAV_CLOSE: &str = r#"document.addEventListener("click",e=>{const d=document.querySelector("nav details.navall[open]");if(d&&!e.target.closest?.("nav"))d.open=false});document.addEventListener("keydown",e=>{const d=e.key==="Escape"&&document.querySelector("nav details.navall[open]");if(d){d.open=false;d.querySelector("summary").focus()}});{const d=document.querySelector("nav details.navall");if(d&&typeof MutationObserver==="function")new MutationObserver(()=>{const n=d.closest("nav");n.classList.remove("mv");void n.offsetWidth;n.classList.add("mv")}).observe(d,{attributes:true,attributeFilter:["open"]})}"#;
/// 좁은 옆 메뉴에 늘 보이는 화면. 나머지는 「더보기」를 눌러 펼쳐야 보인다(지금 화면은 늘 보인다). 폰 「더보기」 안에서는 이 가운데 탭에 없는 것이 맨 위다.
/// 옆 메뉴에서는 page.css 가 같은 주소 일곱을 `href` 로 고른다(링크의 class 는 그대로 둔다). 여기를 바꾸면 거기도 바꾼다.
const PRIMARY: [&str; 7] = ["/", "/inbox", "/tasks", "/events", "/notes", "/memory", "/write"];
const TABS: [&str; 4] = ["/", "/tasks", "/events", "/notes"];

/// 끌어서 정한 순서로 놓는다. 저장 뒤에 새로 생긴 것은 기본 차례대로 뒤에 붙는다. 같은 값이 여러 번이면 마지막 자리다.
pub fn in_order<T>(rows: Vec<T>, saved: &Value, key: impl Fn(&T) -> &str) -> R<Vec<T>> {
    let saved = if truthy(saved) { items(saved)? } else { &[] };
    let tail = saved.iter().map(|k| json::dumps(k, false, false)).collect::<IndexSet<_>>().len();
    sort_keyed(rows, |r| Ok(saved.iter().rposition(|k| is(k, key(r))).unwrap_or(tail)))
}

/// 메뉴 묶음. 0 은 이름 없는 맨 위(대시보드, 받은 것), 그 뒤로 기록·정리·운영. 모듈 화면(`/m/…`)은 기록이다.
const GROUPS: [&str; 4] = ["", "기록", "정리", "운영"];

fn group_of(href: &str) -> usize {
    match href {
        "/" | "/inbox" => 0,
        "/projects" | "/people" | "/canvas" | "/ledger" => 2,
        "/dev" | "/bots" | "/ai" | "/status" => 3,
        _ => 1,
    }
}

/// 묶음 이름 줄. 링크가 아니라서 끌기(edit.js 의 orderSpot)와 순서 저장에 잡히지 않는다. 끌기는 이 줄을 넘지 못한다(edit.js 의 band).
fn group_head(g: usize) -> String {
    format!(r#"<span class="h">{}</span>"#, GROUPS[g])
}

/// 메뉴의 화면 전부(주소, 이름). 끌어 정한 순서를 묶음 안에서 따른다.
fn menu<'a>(tiles: &'a Value, order: &Value, mods: &Modules) -> R<Vec<(&'a str, &'a str)>> {
    let mut listed = Vec::new();
    for t in items(tiles)? {
        if cli::get_key(t, "nav")?.is_none_or(truthy) {
            listed.push((s_of(at(t, "href")?)?, s_of(at(t, "name")?)?));
        }
    }
    let retro = listed.iter().position(|(h, _)| *h == "/retro").map_or(0, |k| k + 1); // 태그는 노트와 회고 곁이다
    listed.insert(retro, ("/tags", "태그"));
    listed.insert(retro + 1, ("/memory", "기억")); // 기억은 노트의 한 갈래라 노트·태그 곁이다
    listed.insert(retro + 2, ("/write", crate::edits::MS_BOOK)); // 원고는 대시보드가 아니라 이 메뉴로만 들어간다
    listed.insert(retro + 3, ("/libretto", "리베레토")); // 리베레토는 노트를 내보내는 곳이라 원고 곁이다(모듈이 켜졌을 때만)
    let after = listed.iter().position(|(h, _)| *h == "/projects").map_or(listed.len(), |k| k + 1); // 사람, 캔버스는 프로젝트 바로 뒤
    let mut pairs = vec![("/", "대시보드"), ("/inbox", INBOX)];
    pairs.extend_from_slice(&listed[..after]);
    pairs.extend([("/people", "사람"), ("/canvas", CANVAS), ("/ledger", "회계"), ("/dev", "개발")]);
    pairs.extend_from_slice(&listed[after..]);
    pairs.extend([("/ai", "AI 담당"), ("/status", "시스템")]);
    pairs.retain(|p| !mods.screen_off(p.0)); // 꺼진 모듈의 화면은 메뉴에 없다
    let mut pairs = in_order(pairs, order, |p| p.0)?;
    pairs.sort_by_key(|p| group_of(p.0)); // 끌어 정한 순서는 묶음 안에서만 산다
    Ok(pairs)
}

/// 폰 아래 탭 넷. 사람이 고른 것(`/prefs` 의 `tabs`) 가운데 메뉴에 있는 화면을 앞에서부터 쓰고, 모자라면 기본 탭으로 채운다.
fn tab_set<'a>(pairs: &[(&'a str, &'a str)], saved: &Value) -> R<Vec<&'a str>> {
    let saved = if truthy(saved) { items(saved)? } else { &[] };
    let mut out: Vec<&str> = Vec::new();
    let picked = saved.iter().filter_map(|k| pairs.iter().find(|p| is(k, p.0)).map(|p| p.0));
    for h in picked.chain(TABS.iter().filter_map(|t| pairs.iter().find(|p| p.0 == *t).map(|p| p.0))) {
        if out.len() < TABS.len() && !out.contains(&h) {
            out.push(h);
        }
    }
    Ok(out)
}

/// 「탭 바꾸기」 화면(`/tabs`). 폰 아래 탭 네 자리에 둘 화면을 고른다. 저장은 edit.js 가 `order` 동작(이름 `tabs`)으로 보낸다.
pub fn tabs_page(tiles: &Value, order: &Value, saved: &Value, mods: &Modules) -> R<String> {
    let pairs = menu(tiles, order, mods)?;
    let now = tab_set(&pairs, saved)?;
    let mut rows = String::new();
    for (k, on) in now.iter().enumerate() {
        let options: String = pairs
            .iter()
            .map(|(h, n)| format!(r#"<option value="{}"{}>{}</option>"#, e(h), if h == on { " selected" } else { "" }, e(n)))
            .collect();
        rows += &format!(r#"<label>탭 {} <select name="tab">{options}</select></label>"#, k + 1);
    }
    Ok(format!(
        r#"<h1>탭 바꾸기</h1><section class="card"><form class="tabset fields">{rows}<p class="acts"><button type="submit" class="pri">저장</button><button type="button" data-reset>기본값으로</button></p><p class="msg" role="status"></p></form></section>"#
    ))
}

pub fn nav(tiles: &Value, path: &str, order: &Value, tabs_saved: &Value, mods: &Modules) -> R<String> {
    let here = if path.starts_with("/project/") {
        "/projects"
    } else if path.starts_with("/bots/") || path.starts_with("/sets/") {
        "/bots"
    } else if path.starts_with("/canvas/") {
        "/canvas"
    } else if path.starts_with("/write/") {
        "/write"
    } else if path.starts_with("/ledger/") {
        "/ledger"
    } else if path.starts_with("/libretto/") {
        "/libretto"
    } else {
        path
    };
    let pairs = menu(tiles, order, mods)?;
    let mut out = String::new();
    let mut last = 0;
    for (href, text) in &pairs {
        let g = group_of(href);
        if g != last {
            out += &group_head(g);
            last = g;
        }
        let on = *href == here;
        out += &format!(
            r#"<a href="{}" class="{}"{}>{}{}</a>"#,
            e(href),
            if on { "on" } else { "" },
            if on { r#" aria-current="page""# } else { "" },
            nav_icon(href),
            e(text)
        );
    }
    // 좁은 메뉴의 아래쪽: 검색 화면으로 가는 링크와 메뉴를 펼치는 「더보기」. 링크를 감싸 둬 메뉴 순서 끌기에 잡히지 않는다
    out += &format!(
        r#"<div class="nfoot"><a href="/search"{}>{}검색</a><details class="navall"><summary>{}더보기</summary></details></div>"#,
        if here == "/search" { r#" class="on" aria-current="page""# } else { "" },
        icon("search"),
        icon("ellipsis")
    );
    let shown = tab_set(&pairs, tabs_saved)?;
    Ok(out + &tabs(&pairs, &shown, here))
}

/// 좁은 화면(1199px 이하) 아래 탭 막대. 대시보드·할 일·일정·노트와 「더보기」(나머지 메뉴 전부). 넓은 화면에서는 숨는다.
/// 「더보기」 안은 늘 보이던 화면(인박스, 원고)이 묶음 이름 없이 맨 위이고 그 아래가 묶음별이다.
fn tabs(pairs: &[(&str, &str)], shown: &[&str], here: &str) -> String {
    let on = |h: &str| if h == here { r#" class="on" aria-current="page""# } else { "" };
    let names: IndexMap<&str, &str> = pairs.iter().copied().collect();
    let main: String =
        shown.iter().filter_map(|h| names.get(h).map(|n| format!(r#"<a href="{}"{}>{}{}</a>"#, e(h), on(h), nav_icon(h), e(n)))).collect();
    let rest: Vec<_> = pairs.iter().filter(|(h, _)| !shown.contains(h)).collect();
    let link = |h: &str, n: &str| format!(r#"<a href="{}"{}>{}{}</a>"#, e(h), on(h), nav_icon(h), e(n));
    let mut more: String = rest.iter().filter(|(h, _)| PRIMARY.contains(h)).map(|(h, n)| link(h, n)).collect();
    let mut last = 0;
    for (h, n) in rest.iter().filter(|(h, _)| !PRIMARY.contains(h)) {
        let g = group_of(h);
        if g != last {
            more += &group_head(g);
            last = g;
        }
        more += &link(h, n);
    }
    more += &format!(r#"<a class="set" href="/tabs"{}>{}탭 바꾸기</a>"#, on("/tabs"), icon("ellipsis"));
    let open = if here == "/tabs" || rest.iter().any(|(h, _)| *h == here) { " on" } else { "" };
    format!(
        r#"<div class="tabs" role="navigation" aria-label="아래 메뉴">{main}<button type="button" class="gobtn" aria-label="빠른 열기">{}검색</button><details class="more{open}"><summary>{}더보기</summary><div class="menu">{more}</div></details></div>"#,
        icon("search"),
        icon("ellipsis")
    )
}

/// 보기 전환이 있는 머리면 `(보기, lo, hi, 오늘)` 을 준다.
pub fn search_bar(q: &str, view: Option<(&str, Date, Date, Date)>) -> String {
    let form = format!(
        r#"<form method="get" action="/search"><input type="search" name="q" value="{}" maxlength="200" placeholder="할 일, 노트, 일정 검색" aria-label="검색"></form>"#,
        e(q)
    );
    let Some((view, lo, hi, today)) = view else { return format!(r#"<div class="bar">{form}</div>"#) };
    let anchor = if view == "day" || today < lo || today > hi { lo } else { today };
    let day_href = if anchor == today { "/".to_owned() } else { format!("/?view=day&at={anchor}") };
    let links =
        [(day_href.as_str(), "일간", view == "day"), ("/?view=week", "주간", view == "week"), ("/?view=month", "월간", view == "month")];
    let seg: String = links
        .iter()
        .map(|(href, name, on)| format!(r#"<a href="{}"{}>{}</a>"#, e(href), if *on { r#" class="on""# } else { "" }, e(name)))
        .collect();
    format!(
        r#"<div class="bar"><details class="find"><summary aria-label="검색">{}</summary>{form}</details><div class="seg">{seg}</div></div>"#,
        icon("search")
    )
}

/// `doc` 의 이름 인자. refresh 는 1분마다 다시 받기와 고치기, edit 은 다시 받기 없이 고치기만(긴 글을 읽는 항목 페이지).
#[derive(Clone, Copy)]
pub struct Doc {
    pub refresh: bool,
    pub board: bool,
    pub seen: bool,
    pub scroll: bool,
    pub edit: bool,
    pub canvas: bool,
    /// 개발 보드(/dev): devboard.js·css 를 싣는다.
    pub dev: bool,
    /// 검색 화면(/search): 뜬 뒤 뜻으로 찾은 줄을 잇는다.
    pub find: bool,
    /// 원고 화면(/write): write.css 와 write.js 를 더 싣는다. 묶음 비트에는 들지 않는다(따로 내는 파일이다).
    pub write: bool,
    /// 장부 화면(/ledger…): ledger.css 와 ledger.js 를 더 싣는다. 묶음 비트에는 들지 않는다.
    pub ledger: bool,
    /// 리베레토 화면(/libretto…)과 노트 화면: libretto.js 를 더 싣는다. 묶음 비트에는 들지 않는다.
    pub libretto: bool,
}

impl Default for Doc {
    fn default() -> Doc {
        Doc {
            refresh: true,
            board: false,
            seen: true,
            scroll: false,
            edit: false,
            canvas: false,
            dev: false,
            find: false,
            write: false,
            ledger: false,
            libretto: false,
        }
    }
}

impl Doc {
    /// 스크립트 묶음 주소에 넣는 8비트. 스크립트 글은 이 값만으로 정해진다.
    fn bits(self) -> u8 {
        [self.refresh, self.board, self.seen, self.scroll, self.edit, self.canvas, self.dev, self.find]
            .iter()
            .enumerate()
            .fold(0, |n, (i, on)| n | (u8::from(*on) << i))
    }

    fn of_bits(n: u8) -> Doc {
        let on = |i: u8| n & (1 << i) != 0;
        Doc {
            refresh: on(0),
            board: on(1),
            seen: on(2),
            scroll: on(3),
            edit: on(4),
            canvas: on(5),
            dev: on(6),
            find: on(7),
            write: false,
            ledger: false,
            libretto: false,
        }
    }
}

/// 페이지에 싣는 스크립트 글. 조각을 늘 같은 차례로 이어 한 파일로 낸다(나눠 실으면 앞 조각이 뒤 조각의 이름을 부르는 차례가 달라진다).
fn script(o: Doc) -> String {
    let writes = o.refresh || o.edit;
    let mut js = String::new();
    if o.seen {
        js += SEEN;
    }
    if o.board {
        js += MORE_CLOSE;
    }
    if o.scroll {
        js += WEEK_SCROLL;
    }
    if o.find {
        js += FIND_MORE;
    }
    if writes {
        js += ZONE;
        js += REFRESH;
        if o.refresh {
            js += TICK;
        }
        js += EDIT;
        js += COMPOSE;
    }
    if o.canvas {
        js += CANVAS_JS;
    }
    if o.dev {
        js += DEVBOARD_JS;
    }
    if !js.is_empty() {
        js += SLASH;
        js += NAV_CLOSE;
        js += PARTS;
        js += assets::GO;
        js += assets::PULL;
        js += assets::MERMAID_DRAW;
        js += OFFLINE;
    }
    js
}

/// 묶음 `(글, 해시)`. 처음 쓸 때 한 번 만든다.
fn bundle(bits: u8) -> &'static (String, String) {
    static ALL: [OnceLock<(String, String)>; 256] = [const { OnceLock::new() }; 256];
    ALL[usize::from(bits)].get_or_init(|| {
        let js = script(Doc::of_bits(bits));
        let hash = assets::tag(&js);
        (js, hash)
    })
}

/// 이 실행 파일의 화면 글(CSS·스크립트) 판. 페이지 `<meta name="engram-build">` 에 싣는다.
/// 1분 새로 고침(refresh.js)이 받은 페이지의 판이 다르면(새 배포나 되돌리기) 페이지를 통째로 다시 연다.
pub static BUILD: LazyLock<String> = LazyLock::new(|| {
    let mut all: String = SHEETS.iter().map(|s| s.2.as_str()).collect();
    all += &bundle(u8::MAX).1;
    all += &MOTION_TAG;
    all += &WRITE_TAG;
    all += &WLIST_TAG;
    all += &LEDGER_TAG;
    all += &LIBRETTO_TAG;
    assets::tag(&all)
});

/// 해시 주소 `/a/<이름>.<해시>.<css|js>` 의 `(글, Content-Type, 해시가 지금 것인가)`. 모르는 이름이면 None.
/// 해시가 다르면(배포 앞뒤로 열려 있던 페이지, 되돌린 판) 지금 글을 준다. 그 답은 오래 두지 않는다(`http.rs`).
pub fn asset(path: &str) -> Option<(&'static str, &'static str, bool)> {
    let (stem, ext) = path.strip_prefix("/a/")?.rsplit_once('.')?;
    let (name, hash) = stem.rsplit_once('.')?;
    if hash.len() != 16 || !hash.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) {
        return None;
    }
    match ext {
        "css" => SHEETS.iter().find(|s| s.0 == name).map(|s| (s.1, CSS_TYPE, s.2 == hash)),
        "js" if name == "motion" => Some((MOTION, JS_TYPE, *MOTION_TAG == hash)),
        "js" if name == "write" => Some((WRITE_JS, JS_TYPE, *WRITE_TAG == hash)),
        "js" if name == "wlist" => Some((WLIST_JS, JS_TYPE, *WLIST_TAG == hash)),
        "js" if name == "mermaid" => Some((assets::MERMAID_JS, JS_TYPE, *assets::MERMAID_TAG == hash)),
        "js" if name == "mermaid-frame" => Some((assets::MERMAID_FRAME, JS_TYPE, *assets::MERMAID_FRAME_TAG == hash)),
        "js" if name == "ledger" => Some((LEDGER_JS, JS_TYPE, *LEDGER_TAG == hash)),
        "js" if name == "libretto" => Some((LIBRETTO_JS, JS_TYPE, *LIBRETTO_TAG == hash)),
        "js" => {
            let bits = name.strip_prefix("js-").filter(|b| b.len() == 2 && b.bytes().all(|c| matches!(c, b'0'..=b'9' | b'a'..=b'f')))?;
            let (js, now) = bundle(u8::from_str_radix(bits, 16).ok()?);
            (!js.is_empty()).then_some((js.as_str(), JS_TYPE, now == hash))
        }
        _ => None,
    }
}

/// `(문서, 정책)`. CSS·스크립트는 해시 주소의 파일이라 정책은 같은 출처(`'self'`)만 연다. 인라인 스크립트·스타일은 막힌 채다.
pub fn doc(title: &str, nav_html: &str, main_html: &str, o: Doc) -> (String, String) {
    let writes = o.refresh || o.edit;
    let bits = o.bits();
    let (js, hash) = bundle(bits);
    // 움직임 공용은 머리에 싣고, 글 칸(main)과 그 아래 글(스크립트)까지 끝난 뒤에 첫 그림을 그리게 한다(맨 끝 표시 #ready): 쪽 사이 전환은
    // 첫 그림 바로 앞에서 정해져 그때 제목이 없으면 누른 줄의 이름이 이어지지 않고, 글이 늦게 와서 단추나 칸을 더하면 화면이 밀린다.
    // 글은 한 덩어리로 내려오고 스크립트는 기기에 오래 남아 기다림은 짧다. 받지 못하면 기다리지 않는다
    let (motion, script, runs) = if js.is_empty() {
        (String::new(), String::new(), "'none'")
    } else {
        let more = if o.write {
            format!(r#"<script src="/a/write.{}.js"></script><script src="/a/wlist.{}.js"></script>"#, *WRITE_TAG, *WLIST_TAG)
        } else if o.ledger {
            format!(r#"<script src="/a/ledger.{}.js"></script>"#, *LEDGER_TAG)
        } else if o.libretto {
            format!(r#"<script src="/a/libretto.{}.js"></script>"#, *LIBRETTO_TAG)
        } else {
            String::new()
        };
        (
            format!(r##"<link rel="expect" href="#ready" blocking="render"><script src="/a/motion.{}.js"></script>"##, *MOTION_TAG),
            format!(r#"<script src="/a/js-{bits:02x}.{hash}.js"></script>{more}<i id="ready" hidden></i>"#),
            "'self'",
        )
    };
    let policy =
        format!("default-src 'self'; script-src {runs}; style-src 'self'; base-uri 'none'; form-action 'self'; frame-ancestors 'none'");
    let link = |name: &str| format!(r#"<link rel="stylesheet" href="{}">"#, assets::sheet_href(name));
    let page = format!(
        "<!doctype html><html lang=\"ko\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1,viewport-fit=cover\">\n{ICON_HEAD}<meta name=\"engram-build\" content=\"{}\"><title>{} - Engram</title>{}{}{motion}</head><body{}>{SKIP}{ICON_SPRITE}<nav>{BRAND}{FIND}{nav_html}</nav><main id=\"main\">{main_html}</main>{}{script}</body></html>",
        *BUILD,
        e(title),
        link("page"),
        if o.canvas {
            link("canvas")
        } else if o.dev {
            link("devboard")
        } else if o.write {
            link("write") + &link("wlist")
        } else if o.ledger {
            link("ledger")
        } else {
            String::new()
        },
        if o.board { r#" class="board""# } else { "" },
        if writes { EDITOR } else { "" }
    );
    (page, policy)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 스크립트가 있는 페이지는 모두 오프라인 읽기를 등록하려 하고, 등록은 HTTPS 에서만 한다.
    #[test]
    fn offline_registers_only_over_https() {
        for bits in [Doc::of_bits(0b100).bits(), u8::MAX] {
            let (js, _) = bundle(bits);
            assert_eq!(js.matches(OFFLINE).count(), 1, "{bits}");
        }
        assert!(OFFLINE.starts_with(r#"if(location.protocol==="https:"&&"#));
        assert!(bundle(0).0.is_empty());
    }

    /// 꺼진 모듈의 화면은 옆 메뉴·아래 탭·탭 바꾸기 어디에도 없다.
    #[test]
    fn off_modules_leave_the_menu() {
        let tiles = board_tiles(&Value::List(Vec::new())).unwrap();
        let all = Modules::all_on();
        let none = Modules::from_config(&"[modules]\nenabled = []\n".parse().unwrap()).0;
        let on = nav(&tiles, "/", &Value::Null, &Value::Null, &all).unwrap();
        assert!(on.contains(r#"href="/write""#) && on.contains(r#"href="/dev""#));
        let off = nav(&tiles, "/", &Value::Null, &Value::Null, &none).unwrap();
        assert!(!off.contains(r#"href="/write""#) && !off.contains(r#"href="/dev""#));
        assert!(off.contains(r#"href="/notes""#) && off.contains(r#"href="/status""#));
        // 기억(/memory)은 옆 메뉴에서 태그와 원고 사이(접힌 메뉴에도 늘 보인다), 폰에서는 「더보기」 맨 위 줄에 있다
        let spot = |s: &str| on.find(s).unwrap_or_else(|| panic!("{s} 없음: {on}"));
        assert!(
            spot(r#"href="/tags""#) < spot(r#"<a href="/memory" class="">"#) && spot(r#"href="/memory""#) < spot(r#"href="/write""#),
            "{on}"
        );
        let more = on.split(r#"<div class="menu">"#).nth(1).unwrap();
        let link = format!(r#"<a href="/memory">{}기억</a>"#, icon("bookmark"));
        assert!(more.find(&link).unwrap_or(usize::MAX) < more.find(r#"<span class="h">"#).unwrap(), "{more}");
        assert!(PRIMARY.iter().all(|h| SHEETS[0].1.contains(&format!(r#"[href="{h}"]"#))), "page.css 의 늘 보이는 주소");
        let at_memory = nav(&tiles, "/memory", &Value::Null, &Value::Null, &all).unwrap();
        assert!(at_memory.contains(r#"<a href="/memory" class="on" aria-current="page">"#), "{at_memory}");
        let tabs = tabs_page(&tiles, &Value::Null, &Value::Null, &none).unwrap();
        assert!(!tabs.contains(r#"value="/write""#) && !tabs.contains(r#"value="/dev""#));
    }
}
