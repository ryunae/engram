//! 론도 작업 목록(board.read.v1). API 가 론도 작업실에서 읽어 둔 목록을 그린다(엔그램이 읽어 가고 론도는 보내지 않는다).
//!
//! - 「론도」 칸([`board_blocks`], API `GET /rondo/board`): 나를 기다림, 하는 중, 끝남(최근 [`DONE_MOST`]개). 줄을 누르면 작업실의
//!   그 일로 간다(작업실 주소 안의 https 만, 같은 창). 승인은 작업실에서만 하고 엔그램에는 단추가 없다. 사람이 HTML 로 열면 먼저 물어
//!   보고(1분에 한 번까지), 읽는 동안은 잠시 뒤 다시 읽는다.
//! - 「할 일」의 한 구역([`task_lines`], API `GET /rondo/lines`): 연결을 켠 뒤에 끝난 일 한 줄씩(제목, 저장소, PR 링크). 줄은 연결의
//!   표에 있고 주인 화면에서만 할 일 화면에 붙인다. 봇은 부르지 않는다(API 도 주인만).
//!
//! 받은 글자(제목, 상태)는 글자로만 그린다.

use engram_core::json::Value;

use crate::Web;
use crate::api::bearer;
use crate::doc::{Block, Group, Kind, Level, Notice, Row, Section, Style};
use crate::guard::Caller;
use crate::role;
use crate::views::proposal::when;
use crate::words;

/// 연결 모듈 이름(설정 `[modules] enabled`, API 길 `/rondo`).
pub const MODULE: &str = "rondo";
/// API `GET /rondo` 의 `reads` 안에서 작업 목록의 칸 이름.
pub const BOARD_KIND: &str = "board.read.v1";
/// 작업 목록을 읽는 동안 다시 읽는 간격(초).
pub const BOARD_POLL: u16 = 5;
/// 「끝남」에 보이는 줄 수(최근 것부터). 나머지는 수만 적는다.
pub const DONE_MOST: usize = 5;
/// 「할 일」에 붙는 줄 수.
const LINES: usize = 20;
/// 다른 구역 하나에 보이는 줄 수.
const LIST: usize = 50;

fn get<'a>(v: &'a Value, k: &str) -> Option<&'a Value> {
    match v {
        Value::Dict(m) => m.get(k),
        _ => None,
    }
}

fn s<'a>(v: &'a Value, k: &str) -> Option<&'a str> {
    match get(v, k) {
        Some(Value::Str(t)) => Some(t.as_str()),
        _ => None,
    }
}

fn yes(v: &Value, k: &str) -> bool {
    matches!(get(v, k), Some(Value::Bool(true)))
}

fn rows(v: Option<&Value>) -> &[Value] {
    match v {
        Some(Value::List(l)) => l,
        _ => &[],
    }
}

fn today(web: &Web) -> jiff::civil::Date {
    web.clock.now().to_zoned_datetime(web.cfg.tz.clone()).date()
}

fn stamp(v: &Value) -> Option<jiff::Timestamp> {
    s(v, "at")?.parse().ok()
}

/// 받은 주소를 링크로 쓸 수 있는가. API 가 작업실 주소 안의 것만, PR 은 GitHub 모양만 남기지만 여기서도 https 만 쓴다.
fn link(url: Option<&str>) -> Option<String> {
    url.filter(|u| u.starts_with("https://") && u.len() <= 300 && !u.chars().any(|c| c.is_whitespace() || c.is_control()))
        .map(str::to_owned)
}

/// PR 주소 끝의 번호(`…/pull/32` 의 `32`).
fn pr_number(url: &str) -> Option<&str> {
    let n = url.rsplit_once("/pull/")?.1;
    (!n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())).then_some(n)
}

fn title_of(v: &Value) -> String {
    match s(v, "title").map(str::trim) {
        Some(t) if !t.is_empty() => t.to_owned(),
        _ => words::LIB_NO_TITLE.to_owned(),
    }
}

fn notice(level: Level, code: &'static str, text: String) -> Block {
    Block::Notice(Notice { level, code, text, link: None })
}

fn section(role: &'static str, title: &'static str, rows: Vec<Row>, most: usize, empty: &'static str) -> Block {
    let more = rows.len().saturating_sub(most);
    Block::Section(Section {
        role,
        title,
        note: None,
        style: Style::List,
        groups: vec![Group { label: None, rows: rows.into_iter().take(most).collect() }],
        empty,
        more,
        next: None,
        more_href: None,
    })
}

/// 작업 목록의 일 한 줄: 제목, 저장소, 상태, 단계, 바뀐 때, PR 번호. 누르면 작업실의 그 일(같은 창).
fn job_row(web: &Web, j: &Value, done: bool, today: jiff::civil::Date) -> Row {
    let mut r = Row::new(if done { Kind::TaskDone } else { Kind::Task }, title_of(j));
    if let Some(repo) = s(j, "repo").filter(|x| !x.trim().is_empty()) {
        r.meta.push(repo.to_owned());
    }
    if let Some(st) = s(j, "state").filter(|x| !x.trim().is_empty()) {
        r.meta.push(st.to_owned());
    }
    if let Some(Value::Int(n)) = get(j, "step")
        && let Ok(n) = n.parse::<i64>()
    {
        r.meta.push(words::board_step(n));
    }
    if let Some(t) = when(web, s(j, "at"), today) {
        r.meta.push(t);
    }
    if let Some(n) = s(j, "pr").and_then(pr_number) {
        r.meta.push(words::board_pr(n));
    }
    r.href = link(s(j, "url"));
    r
}

/// 작업 목록의 알림: 못 읽음(마지막 목록은 그대로 보인다), 읽는 중, 아직 못 읽음, 설정에 주소 없음.
fn board_note(web: &Web, v: &Value, today: jiff::civil::Date) -> Option<Block> {
    let read_at = when(web, s(v, "read_at"), today);
    let reading = yes(v, "reading");
    if let Some(e) = s(v, "error").filter(|e| !e.is_empty() && !reading) {
        let status = match get(v, "status") {
            Some(Value::Int(n)) => n.parse().ok(),
            _ => None,
        };
        let why = words::board_why(e, status, s(v, "detail").filter(|d| !d.is_empty()));
        return Some(notice(Level::Warn, "rondo_board_failed", words::board_failed(&why, read_at.as_deref())));
    }
    if !yes(v, "ready") {
        return Some(notice(Level::Info, "rondo_board_unset", words::BOARD_UNSET.to_owned()));
    }
    match (read_at, reading) {
        (Some(_), _) => None,
        (None, true) => Some(notice(Level::Info, "rondo_board_reading", words::BOARD_READING.to_owned())),
        (None, false) => Some(notice(Level::Info, "rondo_board_none", words::BOARD_NONE.to_owned())),
    }
}

/// 「론도」 칸의 작업 목록. 두 번째 값은 지금 읽는 중인가(화면이 잠시 뒤 다시 읽는다).
pub async fn board_blocks(web: &Web, who: &Caller, fresh: bool) -> (Vec<Block>, bool) {
    let b = bearer(who, || web.cfg.owner_token());
    let v = match web.api.get(b, format!("/rondo/board{}", if fresh { "?fresh=1" } else { "" })).await {
        Ok(v) => v,
        Err(e) => {
            let code = e.status().1;
            return (vec![notice(Level::Warn, code, words::reason(code).to_owned())], false);
        }
    };
    let today = today(web);
    let mut out: Vec<Block> = board_note(web, &v, today).into_iter().collect();
    let reading = yes(&v, "reading");
    let Some(answer) = get(&v, "answer").filter(|a| !matches!(a, Value::Null)) else { return (out, reading) };
    let jobs = rows(get(answer, "jobs"));
    let group = |name: &str| -> Vec<&Value> {
        let mut g: Vec<&Value> = jobs.iter().filter(|j| s(j, "group") == Some(name)).collect();
        // 바뀐 때가 새것부터, 같으면 제목 차례
        g.sort_by(|a, b| stamp(b).cmp(&stamp(a)).then_with(|| title_of(a).cmp(&title_of(b))));
        g
    };
    let me: Vec<Row> = group("me").into_iter().map(|j| job_row(web, j, false, today)).collect();
    let on: Vec<Row> = group("on").into_iter().map(|j| job_row(web, j, false, today)).collect();
    let done: Vec<Row> = group("done").into_iter().map(|j| job_row(web, j, true, today)).collect();
    out.push(section("rondo-me", words::BOARD_ME, me, LIST, words::BOARD_ME_EMPTY));
    out.push(section("rondo-on", words::BOARD_ON, on, LIST, words::BOARD_ON_EMPTY));
    out.push(section("rondo-done", words::BOARD_DONE, done, DONE_MOST, words::BOARD_DONE_EMPTY));
    (out, reading)
}

/// 설정 `[modules] enabled` 에 론도가 켜져 있는가. 없으면 「할 일」이 API 를 부르지 않는다.
fn enabled(web: &Web) -> bool {
    web.cfg.modules.iter().any(|m| m.name == MODULE && m.on)
}

/// 「할 일」의 「론도가 끝낸 일」 구역: 연결을 켠 뒤에 끝난 일(최근 7일, 새것부터), 줄마다 제목, 저장소, 끝난 때, PR 링크(새 창).
/// 연결이 꺼졌거나 줄이 없거나 못 읽으면 구역이 없다. 봇에게는 부르지도 않는다.
pub async fn task_lines(web: &Web, who: &Caller, fresh: bool) -> Option<Block> {
    if who.is_bot() || !enabled(web) {
        return None;
    }
    let b = bearer(who, || web.cfg.owner_token());
    let path = format!("/rondo/lines?limit={LINES}{}", if fresh { "&fresh=1" } else { "" });
    let v = web.api.get(b, path).await.ok()?;
    if !yes(&v, "on") {
        return None;
    }
    let today = today(web);
    let rows: Vec<Row> = rows(get(&v, "lines"))
        .iter()
        .map(|l| {
            let mut r = Row::new(Kind::TaskDone, title_of(l));
            if let Some(repo) = s(l, "repo").filter(|x| !x.trim().is_empty()) {
                r.meta.push(repo.to_owned());
            }
            if let Some(t) = when(web, s(l, "at"), today) {
                r.meta.push(t);
            }
            if let Some(u) = link(s(l, "pr")) {
                if let Some(n) = pr_number(&u) {
                    r.meta.push(words::board_pr(n));
                }
                r.href = Some(u);
                r.away = true;
            }
            r
        })
        .collect();
    if rows.is_empty() {
        return None;
    }
    let total = match get(&v, "total") {
        Some(Value::Int(n)) => n.parse::<usize>().unwrap_or(0),
        _ => 0,
    };
    let more = total.max(rows.len()) - rows.len();
    Some(Block::Section(Section {
        role: role::SEC_TASKS_RONDO,
        title: words::SEC_TASKS_RONDO,
        note: None,
        style: Style::List,
        groups: vec![Group { label: None, rows }],
        empty: "",
        more,
        next: None,
        more_href: None,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pull_numbers() {
        assert_eq!(pr_number("https://github.com/example/garden/pull/32"), Some("32"));
        assert_eq!(pr_number("https://github.com/example/garden/pull/"), None);
        assert_eq!(pr_number("https://github.com/example/garden/pull/3x"), None);
        assert_eq!(pr_number("https://github.com/example/garden/issues/7"), None);
    }

    #[test]
    fn only_plain_https_links() {
        assert_eq!(link(Some("https://room.example:8611/#job-1")).as_deref(), Some("https://room.example:8611/#job-1"));
        assert_eq!(link(Some("http://room.example/#job-1")), None);
        assert_eq!(link(Some("javascript:alert(1)")), None);
        assert_eq!(link(Some("https://room.example/ x")), None);
        assert_eq!(link(None), None);
    }
}
