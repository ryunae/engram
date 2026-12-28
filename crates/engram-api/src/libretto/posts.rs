//! 리베레토의 글 목록 읽기(engram-link `posts.read.v1`, 마이그레이션 121 `core.link_reads`).
//!
//! - 묻는 곳은 보내기와 같은 주소(설정 `[libretto] url`)에 `GET` 하나다. 리베레토와 맞출 것(길, 머리, 답의 상한)은 [`ask`] 한 곳에 둔다.
//! - 언제: 리베레토 화면이나 보낸 노트를 열 때(`GET /libretto/posts?fresh=1`, [`FRESH_GAP`] 에 한 번까지), 누른 보내기를 받은 바로 뒤
//!   ([`AFTER_SEND_GAP`]), 뒤에서 도는 고리가 [`EVERY`] 마다.
//!   연결 스위치가 닫혔거나, 받는 쪽 주소나 토큰이 없거나, 정본 기기가 아니면 묻지 않는다(SQL `link_read_claim` 도 스위치를 본다).
//! - 다 읽으면 답을 검사한 모양(`PostsRead::data`)으로 바꾸고, 못 읽으면(답 없음, 거절, 틀린 답) 실패만 적고 앞의 목록을 둔다.
//!   목록 안의 주소는 등록한 https 사이트 안의 것만 남는다(받는 쪽이 이 맥 안이면, 곧 시험이면 주소를 하나도 두지 않는다).
//! - 토큰은 물을 때 파일에서 읽고 답, 로그, DB 어디에도 남기지 않는다.

use std::io::Read;
use std::sync::Arc;
use std::time::Duration;

use engram_core::json::{self, Value};
use engram_core::pg::lit_str;
use engram_link::{POSTS_MAX, PostsRead};

use super::{CONNECT, MODULE, READ, Site, answer_site, detail_of, s_of, site_of, token_of};
use crate::App;
use crate::args::first;
use crate::fail::{Fail, Q, R, bad};

/// 저장하는 읽기 종류(`core.link_reads.kind`).
pub const KIND: &str = "posts.read.v1";
/// 화면을 열 때 다시 묻는 간격(초). 그 안에 다시 열면 마지막 목록만 보인다.
const FRESH_GAP: i64 = 60;
/// 누른 보내기를 받은 바로 뒤에 묻는 간격(초, SQL 이 받는 가장 짧은 값). 방금 화면을 열며 읽은 목록은 보내기 전 것이라 다시 묻는다.
pub(super) const AFTER_SEND_GAP: i64 = 1;
/// 뒤에서 도는 고리가 묻는 간격(초).
const EVERY: i64 = 3600;
/// 화면을 연 쪽이 새 목록을 기다리는 시간. 넘으면 마지막 목록으로 답하고 뒤에서 끝낸다(화면은 묻는 동안 다시 읽는다).
const FRESH_WAIT: Duration = Duration::from_secs(2);

/// 묻는다. (상태, 답 글, 답이 없을 때의 까닭). 다른 곳으로 옮기라는 답(3xx)은 따라가지 않는다. 답은 [`POSTS_MAX`] 보다
/// 한 바이트 더 읽어, 넘으면 engram-link 가 너무 크다고 거절한다.
fn ask(url: &str, token: &str) -> (u16, Vec<u8>, &'static str) {
    let agent = ureq::AgentBuilder::new().timeout_connect(CONNECT).timeout_read(READ).redirects(0).build();
    let sent = agent
        .get(url)
        .set("Authorization", &format!("Bearer {token}"))
        .set("Accept", "application/json")
        .set("User-Agent", "engram-link")
        .call();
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
    let _ = resp.into_reader().take(POSTS_MAX as u64 + 1).read_to_end(&mut body);
    (status, body, "")
}

/// 답 하나를 (저장할 목록 JSON, 실패 코드, 실패 설명)으로. 목록이 있으면 실패는 비었다.
fn judge(status: u16, body: &[u8], transport: &str, site: &str) -> (Option<String>, String, String) {
    if status == 200 {
        return match PostsRead::read(body, site) {
            Ok(list) => (Some(list.data().to_string()), String::new(), String::new()),
            Err(r) => (None, r.code.name().to_owned(), format!("{} {}", r.field, r.detail).trim().to_owned()),
        };
    }
    if status == 0 {
        return (None, transport.to_owned(), String::new());
    }
    let parsed = json::loads(&String::from_utf8_lossy(body)).unwrap_or(Value::Null);
    let error = s_of(&parsed, "error");
    let error = if error.is_empty() || error.len() > 64 { format!("status_{status}") } else { error.to_owned() };
    (None, error, detail_of(&parsed))
}

impl App {
    /// 물을 수 있으면 받는 쪽과 토큰.
    fn posts_ready(&self) -> Option<(Site, String)> {
        let site = site_of(&self.raw)?;
        let token = token_of(&site)?;
        Some((site, token))
    }

    /// 물어도 되는가(스위치가 열렸고 마지막으로 묻기 시작한 지 `gap` 초가 지남). 되면 묻기 시작한 때가 적힌다.
    async fn posts_claim(&self, gap: i64) -> Result<bool, Fail> {
        let v = self
            .sj(&format!("select to_jsonb(core.link_read_claim({}, {}, {}, {gap}))", self.host_epoch(), lit_str(MODULE), lit_str(KIND)))
            .await?;
        Ok(matches!(v, Value::Bool(true)))
    }

    /// 묻고 결과를 적는다. 돌려주는 것은 저장한 머리(목록 없이).
    async fn posts_read(&self, site: Site, token: String) -> R {
        let url = site.url.clone();
        let got = tokio::task::spawn_blocking(move || ask(&url, &token)).await;
        let (status, body, transport) = got.unwrap_or((0, Vec::new(), "crash"));
        let (list, error, detail) = judge(status, &body, transport, &answer_site(&site));
        if list.is_none() {
            say!("리베레토 글 목록 못 읽음 {status} {error}");
        }
        self.sj(&format!(
            "select core.link_read_done({}, {}, {}, {}, {status}, {}, {})",
            self.host_epoch(),
            lit_str(MODULE),
            lit_str(KIND),
            list.as_deref().map_or_else(|| "null".to_owned(), |j| format!("{}::jsonb", lit_str(j))),
            if error.is_empty() { "null".to_owned() } else { lit_str(&error) },
            if detail.is_empty() { "null".to_owned() } else { lit_str(&detail) }
        ))
        .await
    }

    /// 화면을 열 때와 보낸 바로 뒤: 물어도 되면(`gap` 초) 뒤에서 묻고 [`FRESH_WAIT`] 까지 기다린다. 못 물으면 아무것도 하지 않는다.
    pub(super) async fn posts_fresh(self: &Arc<Self>, gap: i64) -> Result<(), Fail> {
        if self.gate().is_err() || !self.modules.is_on(MODULE) {
            return Ok(());
        }
        let Some((site, token)) = self.posts_ready() else { return Ok(()) };
        if !self.posts_claim(gap).await? {
            return Ok(());
        }
        let app = self.clone();
        let job = tokio::spawn(async move { app.posts_read(site, token).await });
        let _ = tokio::time::timeout(FRESH_WAIT, job).await;
        Ok(())
    }

    /// `GET /libretto/posts?fresh=1&item=N`: 마지막으로 읽은 글 목록과 머리(읽은 때, 묻는 중, 마지막 실패).
    /// `item` 이 있으면 그 노트에서 보낸 글만. `fresh=1` 이면 먼저 물어 본다(화면을 열 때).
    pub async fn libretto_posts(self: &Arc<Self>, q: &Q) -> R {
        let item = match first(q, "item") {
            Some(s) if !s.is_empty() => s.parse::<i64>().ok().filter(|n| *n > 0).ok_or_else(|| bad("item 은 숫자"))?.to_string(),
            _ => "null".to_owned(),
        };
        if first(q, "fresh") == Some("1") {
            self.posts_fresh(FRESH_GAP).await?;
        }
        self.sj(&format!("select core.link_read_get({}, {}, {item})", lit_str(MODULE), lit_str(KIND))).await
    }

    /// 뒤에서 도는 고리: 때가 되었으면 묻는다.
    pub(super) async fn posts_due(&self) -> Result<(), Fail> {
        let Some((site, token)) = self.posts_ready() else { return Ok(()) };
        if self.posts_claim(EVERY).await? {
            self.posts_read(site, token).await?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers_are_judged_whole() {
        let ok = br#"{"from":"2026-12-26","to":"2026-12-27","posts":[]}"#;
        let (list, error, _) = judge(200, ok, "", "https://example.com");
        assert!(list.is_some_and(|j| j.contains("\"posts\":[]")) && error.is_empty());
        // 200 이라도 틀린 답은 받지 않는다(앞의 목록을 둔다)
        let (list, error, detail) = judge(200, br#"{"from":"2026-12-26","to":"2026-12-27","posts":[{"state":"gone"}]}"#, "", "");
        assert_eq!((list, error.as_str(), detail.starts_with("posts.0.state")), (None, "bad_data", true), "{detail}");
        let (list, error, _) = judge(200, b"<html>503</html>", "", "");
        assert_eq!((list, error.as_str()), (None, "bad_json"));
        // 실패는 받는 쪽의 코드, 없으면 상태
        let (_, error, detail) = judge(404, br#"{"error":"connection_off","field":"","detail":"no token"}"#, "", "");
        assert_eq!((error.as_str(), detail.as_str()), ("connection_off", "no token"));
        assert_eq!(judge(503, b"<html>soon</html>", "", "").1, "status_503");
        assert_eq!(judge(0, b"", "timeout", "").1, "timeout");
    }
}
