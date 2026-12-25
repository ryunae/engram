//! 찾기(`/find?q=`). 입력 칸에 `?낱말` 을 적으면 여기로 온다. API `GET /find` 의 줄을 그대로 보인다.
//! 항목 화면은 아직 새 화면에 없어서 제목은 옛 화면의 항목으로 잇는다(`[web] old_url` 이 있을 때).

use engram_core::json::Value;
use engram_core::py::quote_plus;

use crate::Web;
use crate::api::bearer;
use crate::doc::{Block, Doc, Group, Kind, Row, Section, Style, Tab, Who, You};
use crate::guard::Caller;
use crate::{role, words};

pub const PATH: &str = "/find";
/// 한 번에 보이는 줄 수(API 한도 50 안).
const LIMIT: usize = 30;
/// 찾는 글 길이 한도.
pub const QUERY_MAX: usize = 200;

fn get<'a>(v: &'a Value, k: &str) -> Option<&'a Value> {
    match v {
        Value::Dict(m) => m.get(k),
        _ => None,
    }
}

fn s<'a>(v: &'a Value, k: &str) -> Option<&'a str> {
    match get(v, k) {
        Some(Value::Str(x)) => Some(x),
        _ => None,
    }
}

fn id(v: &Value, k: &str) -> Option<String> {
    match get(v, k) {
        Some(Value::Int(n)) => Some(n.clone()),
        _ => None,
    }
}

/// 찾기 답에는 종류가 없다. 상태로 할 일만 가르고 나머지는 노트 아이콘이다.
fn kind_of(status: Option<&str>) -> Kind {
    match status {
        Some("todo" | "blocked") => Kind::Task,
        Some("done" | "cancelled") => Kind::TaskDone,
        _ => Kind::Note,
    }
}

fn row(web: &Web, r: &Value) -> Option<Row> {
    let item = id(r, "item_id")?;
    let mut row = Row::new(kind_of(s(r, "status")), s(r, "title").unwrap_or(""));
    row.done = matches!(s(r, "status"), Some("done" | "cancelled"));
    if let Some(e) = s(r, "excerpt").filter(|e| !e.trim().is_empty() && Some(e.trim()) != s(r, "title")) {
        row.body = Some(words::clip(e, 160));
    }
    if let Some(a) = s(r, "actor").filter(|a| !a.is_empty() && s(r, "said_by") == Some("bot")) {
        let b = web.cfg.bot(a);
        row.who = Some(Who::Bot { actor: a.to_owned(), name: b.name, badge: b.badge });
    }
    // 영역 이름표(「큰 › 작은」). 키보드에 없는 꺾쇠는 > 로 바꾼다
    if let Some(p) = s(r, "area_path").filter(|p| !p.is_empty()) {
        row.meta.push(p.replace('\u{203a}', ">"));
    }
    row.href = web.cfg.old_url.as_ref().map(|u| format!("{}/item/{item}", u.trim_end_matches('/')));
    row.id = Some(item);
    Some(row)
}

pub async fn load(web: &Web, who: &Caller, q: &str) -> Doc {
    let q = q.trim();
    let mut d = Doc::page(
        PATH,
        if q.is_empty() { words::FIND_TITLE.to_owned() } else { format!("{} | {q}", words::FIND_TITLE) },
        Tab::Now,
        You::of(who),
    );
    d.capture_key = Some(engram_cli::ids::uuid4().replace('-', ""));
    let mut rows = Vec::new();
    let mut empty = words::EMPTY_FIND_ASK;
    if q.chars().count() > QUERY_MAX {
        return Doc::fail(422, "too_long", None);
    }
    if !q.is_empty() {
        empty = words::EMPTY_FOUND;
        let got = web.api.get(bearer(who, || web.cfg.owner_token()), format!("/find?q={}&limit={LIMIT}", quote_plus(q))).await;
        let got = match got {
            Ok(v) => v,
            Err(e) => {
                let (code, why) = e.status();
                return Doc::fail(code, why, None);
            }
        };
        if let Some(Value::List(l)) = get(&got, "rows") {
            rows = l.iter().filter_map(|r| row(web, r)).collect();
        }
    }
    d.blocks.push(Block::Section(Section {
        role: role::SEC_FOUND,
        title: words::SEC_FOUND,
        note: None,
        style: Style::List,
        groups: vec![Group { label: None, rows }],
        empty,
        more: 0,
    }));
    d
}
