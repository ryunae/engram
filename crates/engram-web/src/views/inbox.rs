//! 인박스(`/tasks/inbox`, 할 일 다 보기 아래 「인박스」). 옛 화면의 인박스(`/inbox`)를 옮겼다(2026-12-29). 옛 주소로 들어오면 이 화면으로 넘긴다.
//!
//! 프로젝트도 영역도 없는 할 일(작업판 일은 뺀다)을 한 장에 본다: 인박스(남은 할 일과 막힘, 날 빠른 것부터, 날짜 없는 것은 뒤),
//! 끝낸 일과 그만둔 일(최근 것부터 20개씩, 넘으면 「n개 더」. API 는 50개씩 준다). 옛 화면과 같은 API `GET /project?name=(없음)`(`core.no_project_page`)를 읽는다.
//! 남은 일 줄은 할 일 다 보기와 같은 공용 줄이고(끝내기, 그만두기) 끝낸 일과 그만둔 일 줄은 다시 열기가 있다. 동작 뒤에는 이 화면으로 돌아온다.
//! 프로젝트 달기는 줄을 눌러 항목 화면에서 한다. 새 할 일은 아래 입력 칸으로 넣는다(프로젝트 없이 넣으면 인박스에 든다).

use engram_core::json::Value;
use engram_core::py::urlencode;

use crate::Web;
use crate::actions::find;
use crate::api::bearer;
use crate::doc::{Act, Block, Doc, Group, Kind, Row, Section, Style, Tab, You};
use crate::guard::Caller;
use crate::role;
use crate::views::now::{self, Ctx, Flash};
use crate::words;

pub const PATH: &str = "/tasks/inbox";
/// 옛 화면 주소. 들어오면 이 화면으로 넘긴다.
pub const OLD_PATH: &str = "/inbox";
/// 끝낸 일과 그만둔 일을 보이는 수. 지난 것이라 한 장을 길게 늘이지 않는다.
pub const CLOSED_TOP: usize = 20;

/// 줄의 동작이 이 화면으로 돌아오게 한다.
fn come_back(mut r: Row) -> Row {
    r.acts = r.acts.into_iter().map(|a| a.with("back", Some(PATH.to_owned()))).collect();
    r
}

fn section(role: &'static str, title: &'static str, style: Style, rows: Vec<Row>, empty: &'static str, more: usize) -> Section {
    Section { role, title, note: None, style, groups: vec![Group { label: None, rows }], empty, more, next: None, more_href: None }
}

fn total(v: &Value, key: &str) -> usize {
    match now::get(v, key) {
        Some(Value::Int(n)) => n.parse().unwrap_or(0),
        _ => 0,
    }
}

/// 날 빠른 것부터, 날짜 없는 것은 뒤, 같으면 번호 차례(옛 화면과 같다).
fn open_rows(c: &Ctx, page: &Value) -> Vec<Row> {
    let mut got: Vec<(Option<jiff::civil::Date>, String, Row)> = ["todo", "blocked"]
        .iter()
        .flat_map(|k| now::list(page, k))
        .map(|t| {
            let id = now::id(t).unwrap_or_default();
            (now::day(t, "day"), format!("{id:0>20}"), come_back(now::task_row(c, t)))
        })
        .collect();
    got.sort_by(|a, b| (a.0.is_none(), a.0, &a.1).cmp(&(b.0.is_none(), b.0, &b.1)));
    got.into_iter().map(|(_, _, r)| r).collect()
}

/// 끝낸 일이나 그만둔 일, 최근 것(번호 큰 것)부터. 줄마다 다시 열기가 있다.
fn closed_rows(page: &Value, key: &str) -> Vec<Row> {
    let mut got: Vec<(String, Row)> = now::list(page, key)
        .iter()
        .map(|t| {
            let mut r = Row::new(Kind::TaskDone, now::s(t, "title").unwrap_or(""));
            r.id = now::id(t);
            r.done = true;
            if let Some(i) = &r.id {
                r.acts = Act::new(find("task_reopen"), &[i], false).into_iter().collect();
            }
            (format!("{:0>20}", r.id.as_deref().unwrap_or("")), come_back(r))
        })
        .collect();
    got.sort_by(|a, b| b.0.cmp(&a.0));
    got.into_iter().take(CLOSED_TOP).map(|(_, r)| r).collect()
}

pub async fn load(web: &Web, who: &Caller, flash: &Flash<'_>) -> Doc {
    let b = bearer(who, || web.cfg.owner_token());
    let c = Ctx::at(web);
    let q = urlencode(&[("name", engram_core::NO_PROJECT)]);
    let page = match web.api.get(b, format!("/project?{q}")).await {
        Ok(v) => v,
        Err(e) => {
            let (code, why) = e.status();
            return Doc::fail(code, why, None);
        }
    };
    let open = open_rows(&c, &page);
    let done = closed_rows(&page, "done");
    let dropped = closed_rows(&page, "cancelled");
    let (done_more, dropped_more) =
        (total(&page, "done_total").saturating_sub(done.len()), total(&page, "cancelled_total").saturating_sub(dropped.len()));
    let mut d = Doc::page(PATH, words::INBOX_TITLE, Tab::Now, You::of(who));
    d.capture_key = Some(engram_cli::ids::uuid4().replace('-', ""));
    d.blocks = vec![
        Block::Section(section(role::SEC_INBOX_OPEN, words::INBOX_TITLE, Style::List, open, words::INBOX_EMPTY, 0)),
        Block::Section(section(role::SEC_INBOX_DONE, words::INBOX_DONE, Style::Past, done, words::INBOX_DONE_EMPTY, done_more)),
        Block::Section(section(
            role::SEC_INBOX_DROPPED,
            words::INBOX_DROPPED,
            Style::Past,
            dropped,
            words::INBOX_DROPPED_EMPTY,
            dropped_more,
        )),
    ];
    d.toast = now::toast_at(&d, flash, Some(PATH));
    d
}
