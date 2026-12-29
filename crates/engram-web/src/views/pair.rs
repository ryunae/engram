//! 넓은 화면(1200 이상)의 두 칸: 목록 | 내용. 세 칸 틀(`Tri`)에 모양(`Pair`)을 더해 오른쪽 기다림 칸 없이 그린다.
//! 목록 넓게(할 일 다 보기, 인박스): 목록 화면은 오른쪽에 맨 위 할 일을 열고, 그 목록에서 연 할 일 화면은 왼쪽에 그 목록을 싣는다.
//! 「그 목록에서 열었다」는 앞 화면 주소(Referer, 같은 곳에서 온 것만 실린다)로 안다. 할 일 화면 안에서 옮겨도(고치기, 저장,
//! 왼쪽 목록의 다른 줄) 그 목록에 머물게 쿠키에 담고, 다른 화면(지금, 일정)에서 열면 쿠키를 지워 지금처럼 세 칸이다.
//! 찾기(내용 넓게)도 같다: 찾은 것 화면은 오른쪽에 맨 위 줄을 열고, 거기서 연 항목 화면은 왼쪽에 같은 물음의 찾은 것을 싣는다
//! (물음은 앞 화면 주소에서 읽어 쿠키에 담는다). 원고(차례 | 글)는 `views::ms` 가 짓는다.
//! 노트(내용 넓게)는 노트 목록의 물음을 주소에 싣는다(`tri::note_page`). 1200 아래는 어느 쪽이든 지금처럼 한 칸이다.

use axum::http::HeaderMap;
use axum::http::header::REFERER;

use crate::Web;
use crate::doc::{Block, Close, Doc, Kind, Pair, Tab, Tri};
use crate::guard::{Caller, Door};
use crate::icons::Icon;
use crate::views::{find, inbox, item, now, tasks, tri};
use crate::words;

/// 항목 화면을 연 목록(`tasks`, `inbox`, `find:q=..&k=..`). 항목 화면에만 보낸다(Path=/items). 브라우저를 닫으면 사라진다.
pub const FROM_COOKIE: &str = "engram-from";

const TASK_KINDS: &[Kind] = &[Kind::Task, Kind::TaskDone];
const FIND_CODE: &str = "find:";

/// 항목 화면 왼쪽에 싣는 목록.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum List {
    Tasks,
    Inbox,
    /// 찾은 것. 찾는 말과 종류(`k`)로 다시 지은 첫 쪽 주소(`/find?q=..`)를 담는다.
    Find(String),
}

impl List {
    fn code(&self) -> String {
        match self {
            List::Tasks => "tasks".to_owned(),
            List::Inbox => "inbox".to_owned(),
            List::Find(href) => format!("{FIND_CODE}{}", href.split_once('?').map_or("", |x| x.1)),
        }
    }

    pub fn path(&self) -> &str {
        match self {
            List::Tasks => tasks::PATH,
            List::Inbox => inbox::PATH,
            List::Find(href) => href,
        }
    }

    fn of_code(s: &str) -> Option<List> {
        match s {
            "tasks" => Some(List::Tasks),
            "inbox" => Some(List::Inbox),
            _ => s.strip_prefix(FIND_CODE).and_then(find_of),
        }
    }

    fn of_path(p: &str) -> Option<List> {
        [List::Tasks, List::Inbox].into_iter().find(|l| l.path() == p)
    }

    /// 할 일 목록이면 할 일 화면에만 싣는다. 찾은 것은 어느 항목이든 싣는다.
    fn takes(&self, k: Kind) -> bool {
        match self {
            List::Tasks | List::Inbox => TASK_KINDS.contains(&k),
            List::Find(_) => tri::ITEM_KINDS.contains(&k),
        }
    }
}

/// 찾는 말과 종류를 읽어 찾은 것 첫 쪽 주소로 다시 짓는다. 찾는 말이 없거나 너무 길거나 종류가 틀리면 없다.
fn find_of(query: &str) -> Option<List> {
    let m = engram_core::url::parse_qs(query);
    let one = |k: &str| m.get(k).and_then(|v| v.first()).map(String::as_str);
    let q = one("q").unwrap_or("").trim();
    if q.is_empty() || q.chars().count() > find::QUERY_MAX {
        return None;
    }
    let k = find::kind_of(one("k")).ok()?;
    Some(List::Find(find::list_href(q, k)))
}

/// 앞 화면 주소의 길(`/tasks`)과 물음 칸. 조각은 뺀다. 주소 모양이 아니면 없다.
fn referer(h: &HeaderMap) -> Option<(&str, Option<&str>)> {
    let r = h.get(REFERER)?.to_str().ok()?;
    let rest = r.split_once("://")?.1;
    let path = &rest[rest.find('/')?..];
    let path = path.split('#').next()?;
    Some(match path.split_once('?') {
        Some((p, q)) => (p, Some(q)),
        None => (path, None),
    })
}

/// 할 일 화면 왼쪽에 실을 목록: 그 목록 화면에서 왔으면 그 목록, 항목 화면에서 옮겨 왔으면(고치기, 저장, 다른 줄) 쿠키에 담긴 목록.
/// 다른 화면에서 왔거나 앞 화면 주소가 없으면 없다(지금 선을 싣는 세 칸).
pub fn from(h: &HeaderMap) -> Option<List> {
    let (p, q) = referer(h)?;
    if p == find::PATH {
        return q.and_then(find_of);
    }
    if let Some(l) = List::of_path(p) {
        return Some(l);
    }
    if p.starts_with(item::PREFIX) {
        return crate::seat::cookie(h, FROM_COOKIE).and_then(List::of_code);
    }
    None
}

/// 실은 목록을 쿠키에 담는다. 안 실었는데 쿠키가 남아 있으면 지운다(다음 할 일 화면이 옛 목록을 싣지 않게).
pub fn cookie(list: Option<&List>, h: &HeaderMap, door: Door) -> Option<String> {
    let secure = if door == Door::Served { "; Secure" } else { "" };
    let path = item::PREFIX.trim_end_matches('/');
    match list {
        Some(l) => Some(format!("{FROM_COOKIE}={}; Path={path}; HttpOnly; SameSite=Strict{secure}", l.code())),
        None if crate::seat::cookie(h, FROM_COOKIE).is_some() => {
            Some(format!("{FROM_COOKIE}=; Path={path}; Max-Age=0; HttpOnly; SameSite=Strict{secure}"))
        }
        None => None,
    }
}

/// 첫 할 일 줄의 번호(목록 화면 오른쪽에 먼저 연다).
fn first_task(blocks: &[Block]) -> Option<String> {
    blocks.iter().find_map(|b| match b {
        Block::Section(s) => s.rows().find(|r| r.kind == Kind::Task).and_then(|r| r.id.clone()).filter(|i| item::digits(i)),
        _ => None,
    })
}

/// 할 일의 상태 동작(끝내기, 그만두기, 다시 열기)이 그 목록 화면으로 돌아오게 한다.
fn come_back(blocks: &mut [Block], list: &List) {
    for b in blocks {
        if let Block::Item(it) = b {
            it.acts = std::mem::take(&mut it.acts).into_iter().map(|a| a.with("back", Some(list.path().to_owned()))).collect();
        }
    }
}

/// 목록 화면(할 일 다 보기, 인박스): 맨 위 할 일을 오른쪽에 열고 그 줄에 표시를 단다. 줄이 없거나 못 읽으면 오른쪽은 안내 한 줄이다.
pub async fn list_page(web: &Web, who: &Caller, d: &mut Doc, list: List) {
    if d.status != 200 {
        return;
    }
    let mut detail = Vec::new();
    if let Some(id) = first_task(&d.blocks) {
        let mut it = item::load(web, who, &id, &item::Ask::default(), None).await;
        if it.status == 200 {
            come_back(&mut it.blocks, &list);
            detail = it.blocks;
            tri::mark(&mut d.blocks, &id, TASK_KINDS);
        }
    }
    d.tri = Some(Tri { detail, label: words::DETAIL_TASK, pair: Some(Pair::List), ..Default::default() });
}

fn note_rows(d: &mut Doc) -> Option<&mut Vec<crate::doc::Row>> {
    d.blocks.iter_mut().find_map(|b| match b {
        Block::NoteList(v) => Some(&mut v.rows),
        _ => None,
    })
}

/// 노트 목록 화면: 맨 위 노트를 오른쪽에 연다(내용 넓게). 노트가 없거나 못 읽으면 오른쪽은 안내 한 줄이다.
/// 노트 줄을 누르면 그 노트 화면이 같은 목록을 왼쪽에 싣는다(`tri::note_page`).
pub async fn notes_page(web: &Web, who: &Caller, d: &mut Doc) {
    if d.status != 200 {
        return;
    }
    let first = note_rows(d).and_then(|r| r.first()).and_then(|r| r.id.clone()).filter(|i| item::digits(i));
    let mut detail = Vec::new();
    if let Some(id) = first {
        let it = item::load(web, who, &id, &item::Ask::default(), None).await;
        if it.status == 200 {
            detail = it.blocks;
            if let Some(r) = note_rows(d).and_then(|r| r.first_mut()) {
                r.sel = true;
            }
        }
    }
    d.tri = Some(Tri { detail, label: words::DETAIL_NOTE, pair: Some(Pair::Detail), ..Default::default() });
}

/// 찾은 것 화면: 맨 위 줄을 오른쪽에 열고 그 줄에 표시를 단다(내용 넓게). 찾는 말이 없으면 한 칸 그대로다.
/// 줄이 없거나 못 읽으면 오른쪽은 안내 한 줄이다. 줄을 누르면 그 항목 화면이 같은 찾은 것을 왼쪽에 싣는다(`item_page`).
pub async fn find_page(web: &Web, who: &Caller, d: &mut Doc) {
    if d.status != 200 || !d.blocks.iter().any(|b| matches!(b, Block::FindBar(f) if !f.q.trim().is_empty())) {
        return;
    }
    let first = d.blocks.iter().find_map(|b| match b {
        Block::Section(s) if s.role == crate::role::SEC_FOUND => s.rows().find_map(|r| r.id.clone()).filter(|i| item::digits(i)),
        _ => None,
    });
    let mut detail = Vec::new();
    if let Some(id) = first {
        let it = item::load(web, who, &id, &item::Ask::default(), None).await;
        if it.status == 200 {
            detail = it.blocks;
            tri::mark(&mut d.blocks, &id, tri::ITEM_KINDS);
        }
    }
    d.tri = Some(Tri { detail, label: words::DETAIL_FOUND, pair: Some(Pair::Detail), ..Default::default() });
}

/// 그 목록에서 연 항목 화면: 왼쪽에 그 목록을 싣고 그 줄에 표시를 단다. 목록을 못 읽으면 거짓(다른 항목처럼 지금 선을 싣는다).
pub async fn item_page(web: &Web, who: &Caller, d: &mut Doc, id: &str, list: &List) -> bool {
    if d.status != 200 {
        return true;
    }
    if !d.blocks.iter().any(|b| matches!(b, Block::Item(it) if list.takes(it.kind))) {
        return false;
    }
    let flash = now::Flash::default();
    let mut l = match list {
        List::Tasks => tasks::load(web, who, &flash, false).await,
        List::Inbox => inbox::load(web, who, &flash).await,
        List::Find(href) => {
            let m = engram_core::url::parse_qs(href.split_once('?').map_or("", |x| x.1));
            let one = |k: &str| m.get(k).and_then(|v| v.first()).map(String::as_str);
            // 뜻이 비슷한 것은 싣지 않는다(1~2초, 왼쪽 칸은 찾은 것만)
            let mut f = find::load(web, who, &find::Ask { q: one("q").unwrap_or(""), k: one("k"), n: None }, true).await;
            f.blocks.retain(|b| !matches!(b, Block::Later(_)));
            item::link_rows(&mut f);
            f
        }
    };
    if l.status != 200 {
        return false;
    }
    item::link_blocks(&mut l.blocks);
    let (label, pair, icon) = match list {
        List::Find(_) => {
            tri::mark(&mut l.blocks, id, tri::ITEM_KINDS);
            (words::DETAIL_FOUND, Pair::Detail, Icon::Search)
        }
        _ => {
            tri::mark(&mut l.blocks, id, TASK_KINDS);
            come_back(&mut d.blocks, list);
            (words::DETAIL_TASK, Pair::List, Icon::Task)
        }
    };
    let close = Close { href: list.path().to_owned(), label: words::DETAIL_LIST, icon };
    d.tri = Some(Tri { line: l.blocks, label, close: Some(close), pair: Some(pair), ..Default::default() });
    // 할 일 다 보기와 인박스는 「지금」 아래 화면이다
    d.tab_wide = Some(Tab::Now);
    d.wide = false;
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::HeaderValue;
    use axum::http::header::COOKIE;

    fn h(referer: Option<&str>, cookie: Option<&str>) -> HeaderMap {
        let mut h = HeaderMap::new();
        if let Some(r) = referer {
            h.insert(REFERER, HeaderValue::from_str(r).unwrap());
        }
        if let Some(c) = cookie {
            h.insert(COOKIE, HeaderValue::from_str(c).unwrap());
        }
        h
    }

    #[test]
    fn from_reads_the_list_page_or_the_kept_list() {
        assert_eq!(from(&h(Some("http://127.0.0.1:8772/tasks"), None)), Some(List::Tasks));
        assert_eq!(from(&h(Some("https://x.example/tasks/inbox?did=done"), None)), Some(List::Inbox));
        // 할 일 화면 안에서 옮기면(고치기, 저장) 쿠키의 목록
        assert_eq!(from(&h(Some("http://x/items/7?edit=1"), Some("engram-from=inbox"))), Some(List::Inbox));
        assert_eq!(from(&h(Some("http://x/items/7"), None)), None);
        // 다른 화면에서 열면 쿠키가 있어도 싣지 않는다
        assert_eq!(from(&h(Some("http://x/now"), Some("engram-from=tasks"))), None);
        assert_eq!(from(&h(None, Some("engram-from=tasks"))), None);
        assert_eq!(from(&h(Some("http://x/tasks2"), None)), None);
        assert_eq!(from(&h(Some("http://x/items/7"), Some("engram-from=../now"))), None);
    }

    #[test]
    fn find_list_is_rebuilt_from_the_query() {
        let found = |r: &str| from(&h(Some(r), None));
        // 찾는 말과 종류만 남기고 첫 쪽 주소로 다시 짓는다(n 은 버린다)
        let f = found("http://x/find?q=%ED%9A%8C%EC%9D%98&k=note&n=100#top").unwrap();
        assert_eq!(f.path(), "/find?q=%ED%9A%8C%EC%9D%98&k=note");
        assert_eq!(f.code(), "find:q=%ED%9A%8C%EC%9D%98&k=note");
        // 쿠키로 다시 읽어도 같다(항목 화면 안에서 옮길 때)
        assert_eq!(from(&h(Some("http://x/items/7?edit=1"), Some(&format!("engram-from={}", f.code())))), Some(f));
        // 찾는 말이 없거나 종류가 틀리면 싣지 않는다
        assert_eq!(found("http://x/find"), None);
        assert_eq!(found("http://x/find?q=+"), None);
        assert_eq!(found("http://x/find?q=a&k=junk"), None);
        assert_eq!(found(&format!("http://x/find?q={}", "a".repeat(201))), None);
        assert_eq!(from(&h(Some("http://x/items/7"), Some("engram-from=find:k=note"))), None);
        // 찾는 말 안의 기호는 다시 적어 쿠키 값에 쓸 수 없는 글자(; , 빈칸)가 없다
        let odd = found("http://x/find?q=a;b,c%20d").unwrap();
        assert!(!odd.code().contains([';', ',', ' ']), "{}", odd.code());
        // 찾은 것은 어느 항목이든 싣고, 할 일 목록은 할 일만 싣는다
        assert!(odd.takes(Kind::Note) && odd.takes(Kind::Event) && !List::Tasks.takes(Kind::Note));
    }

    #[test]
    fn cookie_keeps_or_clears() {
        let none = h(None, None);
        assert_eq!(
            cookie(Some(&List::Tasks), &none, Door::Served).as_deref(),
            Some("engram-from=tasks; Path=/items; HttpOnly; SameSite=Strict; Secure")
        );
        assert_eq!(cookie(None, &none, Door::Local), None);
        assert_eq!(
            cookie(None, &h(None, Some("engram-from=tasks")), Door::Local).as_deref(),
            Some("engram-from=; Path=/items; Max-Age=0; HttpOnly; SameSite=Strict")
        );
    }
}
