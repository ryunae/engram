//! 론도 작업실의 작업 목록 읽기(engram-link `board.read.v1`, 마이그레이션 124). 론도는 엔그램에 아무것도 보내지 않고, 론도 연결
//! 스위치가 켜졌을 때만 엔그램이 작업실의 `GET /api/board` 를 읽는다. 읽은 목록은 「론도」 칸에, 끝난 일은 「할 일」의 한 줄로 쓴다.
//!
//! - 언제: 스위치를 켤 때 바로([`NOW_GAP`]), 「론도」 칸과 「할 일」을 열 때(`?fresh=1`, [`FRESH_GAP`] 에 한 번까지), 뒤에서 도는
//!   고리가 [`EVERY`] 마다. 스위치가 닫혔거나, 읽을 주소가 없거나, 정본 기기가 아니면 한 번도 부르지 않는다.
//! - 묻기는 [`ask`] 한 곳: 토큰 없이 `GET`, [`TIMEOUT`] 에 끊고 [`BOARD_MAX`] 까지만 읽으며 프록시와 3xx 를 따르지 않는다.
//! - 적기(`core.board_read_done`)는 스위치가 그대로 켜져 있고 스위치의 at 이 묻기 전에 본 것과 같을 때만 한다. 그사이 껐거나 껐다
//!   켰으면 답을 버린다. 다 읽으면 목록을 바꾸고 같은 트랜잭션에서 끝난 일의 줄을 적는다. 못 읽으면(답 없음, 403, 503, 틀린 답)
//!   상태 코드와 실패만 적고 마지막 목록과 줄을 둔다.
//! - 설정 `[rondo]` 의 `board`(읽을 주소, 이 맥 안 http 또는 https)와 `room`(링크로 만들어도 되는 작업실의 https 주소, 경로 없이).
//!   목록 안의 작업실 주소는 `room` 안의 것만 남고, `room` 이 없으면 하나도 남지 않는다.
//! - 읽은 것과 줄은 연결의 표(core.link_reads, core.link_jobs)에만 있고 길은 모두 주인만이다(`/rondo/...`, 모듈 범위 owner).
//!   검색, 기억, 시작 안내, 봇이 읽는 길에는 나오지 않는다.

use std::io::Read;
use std::sync::Arc;
use std::time::Duration;

use engram_core::json::{self, Value};
use engram_core::pg::lit_str;
use engram_core::url::urlsplit;
use engram_link::{BOARD_MAX, BoardRead};

use crate::App;
use crate::args::first;
use crate::fail::{D, Fail, Q, R, bad};

pub const MODULE: &str = "rondo";
/// 저장하는 읽기 종류(`core.link_reads.kind`).
pub const KIND: &str = "board.read.v1";
/// 화면을 열 때 다시 묻는 간격(초). 그 안에 다시 열면 마지막 목록만 보인다.
const FRESH_GAP: i64 = 60;
/// 스위치를 켠 바로 뒤(초, SQL 이 받는 가장 짧은 값). 닫힌 동안은 묻지 않았으니 사실상 늘 묻는다.
const NOW_GAP: i64 = 1;
/// 뒤에서 도는 고리가 묻는 간격(초).
const EVERY: i64 = 3600;
/// 한 번 묻는 데 쓰는 시간. 넘으면 끊는다.
const TIMEOUT: Duration = Duration::from_secs(2);
/// 화면을 연 쪽이 새 목록을 기다리는 시간. 넘으면 마지막 목록으로 답하고 뒤에서 끝낸다.
const FRESH_WAIT: Duration = Duration::from_millis(2500);
/// 뒤에서 도는 고리가 깨는 간격. 시험에서만 `ENGRAM_LINK_EVERY`(초)로 줄인다.
const TICK: Duration = Duration::from_secs(15);
const FIRST: Duration = Duration::from_secs(20);
/// 「할 일」 줄을 보이는 날 수의 기본과 상한.
const DAYS: i64 = 7;
const DAYS_MOST: i64 = 60;

/// 읽을 곳(설정 `[rondo]`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Board {
    /// 읽는 주소(`http://127.0.0.1:8610/api/board`).
    pub url: String,
    /// 링크로 만들어도 되는 작업실 주소(`https://room.example:8611`). 없으면 빈 글자.
    pub room: String,
}

/// 주소 하나를 나눈다. 사용자 정보, 물음표, # 이 있거나 보이는 ASCII 가 아니면 None. (scheme, netloc, host, path)
fn split(url: &str) -> Option<(String, String, String, String)> {
    if url.is_empty() || url.len() > 500 || !url.bytes().all(|b| b.is_ascii_graphic()) {
        return None;
    }
    let s = urlsplit(url).ok()?;
    let netloc = s.netloc.clone()?;
    let host = s.hostname()?;
    if netloc.contains('@') || s.query.is_some() || s.fragment.is_some() || s.port().is_err() {
        return None;
    }
    Some((s.scheme.clone()?, netloc, host, s.path.clone()))
}

/// 설정을 읽는다. 읽을 주소가 없거나 틀리면 None(묻지 않는다). 읽을 주소는 https 이거나 이 맥 안(127.0.0.1, localhost)의 http 다.
/// 작업실 주소는 https 이고 경로가 없을 때만(끝의 `/` 하나는 뗀다) 쓰고, 틀리면 링크를 하나도 만들지 않는다.
pub fn board_of(raw: &toml::Table) -> Option<Board> {
    let t = raw.get(MODULE)?.as_table()?;
    let url = t.get("board")?.as_str()?.trim();
    let (scheme, _, host, _) = split(url)?;
    match scheme.as_str() {
        "https" => {}
        "http" if matches!(host.as_str(), "127.0.0.1" | "localhost") => {}
        _ => return None,
    }
    let room = t
        .get("room")
        .and_then(toml::Value::as_str)
        .map(str::trim)
        .and_then(|r| {
            let (scheme, netloc, _, path) = split(r)?;
            (scheme == "https" && (path.is_empty() || path == "/")).then(|| format!("https://{netloc}"))
        })
        .unwrap_or_default();
    Some(Board { url: url.to_owned(), room })
}

/// 묻는다. (상태, 답 글, 답이 없을 때의 까닭). 토큰과 몸이 없고, 다른 곳으로 옮기라는 답(3xx)과 프록시를 따르지 않는다.
/// 답은 [`BOARD_MAX`] 보다 한 바이트 더 읽어, 넘으면 engram-link 가 너무 크다고 거절한다.
fn ask(url: &str) -> (u16, Vec<u8>, &'static str) {
    let agent = ureq::AgentBuilder::new().timeout(TIMEOUT).redirects(0).try_proxy_from_env(false).build();
    let sent = agent.get(url).set("Accept", "application/json").set("User-Agent", "engram-link").call();
    let resp = match sent {
        Ok(r) | Err(ureq::Error::Status(_, r)) => r,
        Err(ureq::Error::Transport(t)) => {
            let why = match t.kind() {
                ureq::ErrorKind::Dns => "dns",
                ureq::ErrorKind::ConnectionFailed => "unreachable",
                ureq::ErrorKind::Io => "timeout",
                ureq::ErrorKind::TooManyRedirects => "redirect",
                _ => "transport",
            };
            return (0, Vec::new(), why);
        }
    };
    let status = resp.status();
    let mut body = Vec::new();
    let _ = resp.into_reader().take(BOARD_MAX as u64 + 1).read_to_end(&mut body);
    (status, body, "")
}

fn s_of<'a>(v: &'a Value, k: &str) -> &'a str {
    match v {
        Value::Dict(m) => match m.get(k) {
            Some(Value::Str(s)) => s,
            _ => "",
        },
        _ => "",
    }
}

/// 답 하나를 (저장할 목록 JSON, 실패 코드, 실패 설명)으로. 목록이 있으면 실패는 비었다. 상태 코드는 따로 적는다
/// (503 은 맥이 작업실의 폴더 읽기를 막은 것, 403 은 작업실이 받는 이름이 다른 것).
fn judge(status: u16, body: &[u8], transport: &str, room: &str) -> (Option<String>, String, String) {
    if status == 200 {
        return match BoardRead::read(body, room) {
            Ok(list) => (Some(list.data().to_string()), String::new(), String::new()),
            Err(r) => (None, r.code.name().to_owned(), format!("{} {}", r.field, r.detail).trim().to_owned()),
        };
    }
    if status == 0 {
        return (None, transport.to_owned(), String::new());
    }
    let parsed = json::loads(&String::from_utf8_lossy(body)).unwrap_or(Value::Null);
    let error = s_of(&parsed, "error");
    let ok = !error.is_empty() && error.len() <= 64 && error.bytes().all(|b| b.is_ascii_lowercase() || b == b'_');
    (None, if ok { error.to_owned() } else { format!("status_{status}") }, String::new())
}

fn opt(v: &str) -> String {
    if v.is_empty() { "null".to_owned() } else { lit_str(v) }
}

impl App {
    fn board_ready(&self) -> Option<Board> {
        board_of(&self.raw)
    }

    fn board_host(&self) -> String {
        format!("{}, {}", lit_str(&self.me), self.epoch)
    }

    /// 물어도 되면(스위치가 열렸고 마지막으로 묻기 시작한 지 `gap` 초가 지남) 묻기 시작한 때를 적고 스위치의 at 을 돌려준다.
    /// 적을 때 이 at 과 같은지 본다.
    async fn board_claim(&self, gap: i64) -> Result<Option<String>, Fail> {
        let sw = self.sj(&format!("select core.module_switch({})", lit_str(MODULE))).await?;
        let at = match &sw {
            Value::Dict(m) if matches!(m.get("on"), Some(Value::Bool(true))) => s_of(&sw, "at").to_owned(),
            _ => return Ok(None),
        };
        if at.is_empty() {
            return Ok(None);
        }
        let v = self
            .sj(&format!("select to_jsonb(core.link_read_claim({}, {}, {}, {gap}))", self.board_host(), lit_str(MODULE), lit_str(KIND)))
            .await?;
        Ok(matches!(v, Value::Bool(true)).then_some(at))
    }

    /// 묻고 결과를 적는다. 돌려주는 것은 저장한 머리(목록 없이)와 버렸는지(dropped).
    async fn board_read(&self, board: Board, at: String) -> R {
        let url = board.url.clone();
        let got = tokio::task::spawn_blocking(move || ask(&url)).await;
        let (status, body, transport) = got.unwrap_or((0, Vec::new(), "crash"));
        let (list, error, detail) = judge(status, &body, transport, &board.room);
        if list.is_none() {
            say!("론도 작업 목록 못 읽음 {status} {error}");
        }
        self.sj(&format!(
            "select core.board_read_done({}, {}, {}, {}, {status}, {}, {}, {}::timestamptz)",
            self.board_host(),
            lit_str(MODULE),
            lit_str(KIND),
            list.as_deref().map_or_else(|| "null".to_owned(), |j| format!("{}::jsonb", lit_str(j))),
            opt(&error),
            opt(&detail),
            lit_str(&at)
        ))
        .await
    }

    /// 물어도 되면(`gap` 초) 뒤에서 묻고 [`FRESH_WAIT`] 까지 기다린다. 못 물으면 아무것도 하지 않는다.
    async fn board_fresh(self: &Arc<Self>, gap: i64) -> Result<(), Fail> {
        if self.gate().is_err() || !self.modules.is_on(MODULE) {
            return Ok(());
        }
        let Some(board) = self.board_ready() else { return Ok(()) };
        let Some(at) = self.board_claim(gap).await? else { return Ok(()) };
        let app = self.clone();
        let job = tokio::spawn(async move { app.board_read(board, at).await });
        let _ = tokio::time::timeout(FRESH_WAIT, job).await;
        Ok(())
    }

    /// `GET /rondo/board?fresh=1`: 마지막으로 읽은 작업 목록(answer)과 머리. `ready` 는 읽을 주소가 있는지, `room` 은 링크로 만드는
    /// 작업실 주소(없으면 null), `on` 은 론도 연결 스위치가 켜졌는지(옛 화면 첫 화면의 「AI 작업」 칸이 꺼짐을 따로 말한다).
    /// `fresh=1` 이면 먼저 물어 본다(「론도」 칸과 첫 화면을 열 때).
    pub async fn rondo_board(self: &Arc<Self>, q: &Q) -> R {
        if first(q, "fresh") == Some("1") {
            self.board_fresh(FRESH_GAP).await?;
        }
        let mut out = self.sj(&format!("select core.board_read_get({}, {}, true)", lit_str(MODULE), lit_str(KIND))).await?;
        let sw = self.sj(&format!("select core.module_switch({})", lit_str(MODULE))).await?;
        let on = matches!(&sw, Value::Dict(m) if matches!(m.get("on"), Some(Value::Bool(true))));
        let board = self.board_ready();
        if let Value::Dict(d) = &mut out {
            d.insert("on".into(), Value::Bool(on));
            d.insert("ready".into(), Value::Bool(board.is_some()));
            d.insert("room".into(), board.filter(|b| !b.room.is_empty()).map_or(Value::Null, |b| Value::str(&b.room)));
        }
        Ok(out)
    }

    /// `GET /rondo/lines?fresh=1&days=7&limit=20`: 「할 일」에 붙는 론도의 끝난 일(최근 `days` 날, 새것부터). 스위치가 닫혀 있으면
    /// 줄을 내지 않는다(`on` 거짓, 빈 목록). `fresh=1` 이면 먼저 물어 본다(「할 일」을 열 때).
    pub async fn rondo_lines(self: &Arc<Self>, q: &Q) -> R {
        let num = |k: &str, dflt: i64, most: i64| -> Result<i64, Fail> {
            match first(q, k) {
                Some(s) if !s.is_empty() => {
                    s.parse::<i64>().ok().filter(|n| (1..=most).contains(n)).ok_or_else(|| bad(format!("{k} 는 1~{most}")))
                }
                _ => Ok(dflt),
            }
        };
        let (days, limit) = (num("days", DAYS, DAYS_MOST)?, num("limit", 20, 200)?);
        let sw = self.sj(&format!("select core.module_switch({})", lit_str(MODULE))).await?;
        let on = matches!(&sw, Value::Dict(m) if matches!(m.get("on"), Some(Value::Bool(true))));
        if !on {
            return Ok(Value::Dict(
                [
                    ("on".to_owned(), Value::Bool(false)),
                    ("total".to_owned(), Value::Int("0".into())),
                    ("lines".to_owned(), Value::List(Vec::new())),
                ]
                .into_iter()
                .collect(),
            ));
        }
        if first(q, "fresh") == Some("1") {
            self.board_fresh(FRESH_GAP).await?;
        }
        let mut out =
            self.sj(&format!("select core.board_lines({}, now() - make_interval(days => {days}), {limit})", lit_str(MODULE))).await?;
        if let Value::Dict(d) = &mut out {
            d.insert("on".into(), Value::Bool(true));
        }
        Ok(out)
    }

    /// `POST /rondo/switch {on}`. 켜면 바로 작업실을 읽는다(답에 기다리지 않고 [`FRESH_WAIT`] 까지만 기다린다).
    pub async fn rondo_switch(self: &Arc<Self>, d: D) -> R {
        let out = self.door_switch(MODULE, d).await?;
        let opened = matches!(&out, Value::Dict(m) if matches!(m.get("on"), Some(Value::Bool(true))) && matches!(m.get("changed"), Some(Value::Bool(true))));
        if opened {
            self.board_fresh(NOW_GAP).await?;
        }
        Ok(out)
    }

    /// 뒤에서 도는 고리: 때가 되었으면 묻는다.
    async fn board_due(&self) -> Result<(), Fail> {
        let Some(board) = self.board_ready() else { return Ok(()) };
        if let Some(at) = self.board_claim(EVERY).await? {
            self.board_read(board, at).await?;
        }
        Ok(())
    }
}

fn code_of(f: &Fail) -> &str {
    match f {
        Fail::Reject(code, _) => code.as_str(),
        Fail::Db => "db_error",
        _ => "error",
    }
}

/// 뒤에서 도는 고리(한 시간마다 작업실 읽기). 정본 기기가 아니거나 론도 모듈이 꺼졌으면 쉰다.
pub async fn read_later(app: Arc<App>) {
    let tick = std::env::var("ENGRAM_LINK_EVERY").ok().and_then(|s| s.parse().ok()).map_or(TICK, Duration::from_secs);
    tokio::time::sleep(FIRST.min(tick)).await;
    loop {
        if app.gate().is_ok()
            && app.modules.is_on(MODULE)
            && let Err(f) = app.board_due().await
        {
            say!("론도 작업 목록 고리 실패 {}", code_of(&f));
        }
        tokio::time::sleep(tick).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn conf(text: &str) -> toml::Table {
        toml::from_str(text).unwrap()
    }

    #[test]
    fn settings() {
        let b = board_of(&conf("[rondo]\nboard = \"http://127.0.0.1:8610/api/board\"\nroom = \"https://room.example:8611/\"\n")).unwrap();
        assert_eq!(b, Board { url: "http://127.0.0.1:8610/api/board".into(), room: "https://room.example:8611".into() });
        // 작업실 주소가 틀리면 링크만 안 만든다(읽기는 한다)
        for room in ["http://room.example", "https://room.example/rondo/", "https://room.example/?a=1", "", "javascript:x"] {
            let t = format!("[rondo]\nboard = \"http://localhost:8610/api/board\"\nroom = \"{room}\"\n");
            assert_eq!(board_of(&conf(&t)).map(|b| b.room), Some(String::new()), "{room}");
        }
        // 읽을 주소: 바깥 http, 사용자 정보, 물음표, 없음은 안 읽는다
        for url in ["http://example.com/api/board", "ftp://127.0.0.1/x", "http://127.0.0.1:8610/api/board?x=1", "", "not a url"] {
            let t = format!("[rondo]\nboard = \"{url}\"\n");
            assert!(board_of(&conf(&t)).is_none(), "{url}");
        }
        let named = ["http://me", "127.0.0.1:8610/api/board"].join("@");
        assert!(board_of(&conf(&format!("[rondo]\nboard = \"{named}\"\n"))).is_none());
        assert!(board_of(&conf("[rondo]\n")).is_none());
        assert!(board_of(&conf("")).is_none());
        assert!(board_of(&conf("[rondo]\nboard = \"https://room.example/api/board\"\n")).is_some());
    }

    #[test]
    fn answers_are_judged_whole() {
        let ok = br#"{"type":"board.read.v1","at":"2026-12-28T17:30:09+09:00","jobs":[]}"#;
        let (list, error, _) = judge(200, ok, "", "");
        assert!(list.is_some_and(|j| j.contains("\"jobs\":[]")) && error.is_empty());
        let wrong = br#"{"type":"board.read.v1","at":"2026-12-28T17:30:09+09:00","jobs":[{"group":"later"}]}"#;
        let (list, error, detail) = judge(200, wrong, "", "");
        assert_eq!((list, error.as_str(), detail.starts_with("jobs.0.group")), (None, "bad_data", true), "{detail}");
        assert_eq!(judge(503, b"<html>blocked</html>", "", "").1, "status_503");
        assert_eq!(judge(403, br#"{"error":"bad_host"}"#, "", "").1, "bad_host");
        assert_eq!(judge(403, br#"{"error":"<script>"}"#, "", "").1, "status_403");
        assert_eq!(judge(0, b"", "unreachable", "").1, "unreachable");
    }
}
