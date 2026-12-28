//! 리베레토 연결(모듈 libretto, 마이그레이션 120). 엔그램이 바깥으로 보내는 첫 길이다.
//!
//! 주인이 노트 하나를 골라 「보낼 글 확인」을 보고 누를 때만 그 노트를 초안 한 편으로 보낸다(engram-link `draft.put.v1`).
//! 보낸 뒤에는 리베레토의 글이 원본이다. 저절로 나가는 글은 없다.
//! - 모든 길이 주인만이다(모듈의 범위가 owner, 쓰기는 주인 이름표 `App::owner`). 봇은 보내지도, 보낼 글을 보지도 못한다.
//! - 막는 것: 노트가 아님(원고 글 포함), 가릴 태그(민감)나 가린 영역, 비밀값으로 보이는 글, 빈 글, 너무 긴 글, 연결이 닫힘,
//!   받는 쪽 주소나 토큰이 없음, 끝나지 않은 보내기가 있음, 마지막으로 받은 글과 똑같음(already_sent).
//! - 고친 노트 다시 보내기(마이그레이션 123): 받은 노트를 고치면 같은 길로 다시 보낸다(같은 doc, 다음 rev, 새 id). 확인 화면에
//!   지난번에 보낸 글과 견준 「달라진 곳」(`diff`)이 있고, 「이번에는 안 보냄」(`POST /libretto/skip`)은 노트를 또 고칠 때까지 묻지
//!   않게 본 판만 적는다. 고친 노트 목록(`GET /libretto/resends`)은 판만 커진 노트(태그만 바꿈)를 거르려고 지금 나갈 글을 만들어
//!   지난번 글의 지문과 견준다(`changed`). 리베레토는 거기서 고친 글이 있으면 덮지 않고 곁에 둔다(답 held).
//! - 나갈 글은 `text::outgoing` 하나로 만든다. 확인 화면이 받은 지문(`print`)과 보낼 때 다시 만든 글의 지문이 다르면
//!   보내지 않는다(그 사이 노트가 바뀜, 409 send_changed).
//! - 잠시 끊기면(답 없음, 408·423·425·429·5xx) 연결이 켜진 동안만 `engram_link::WAITS` 차례로 다시 보낸다(열 번, 75시간 남짓).
//!   연결을 끄면 기다리던 것은 off 가 되고, 다시 켜도 저절로 나가지 않는다. 주인이 「보낼 글 확인」에서 다시 누르거나 취소한다.
//! - 받는 쪽 주소와 토큰 파일은 설정 `[libretto]` 의 `url`, `token_file` 이다. 토큰은 보낼 때마다 파일에서 읽고 답, 로그,
//!   DB 어디에도 남기지 않는다(상태에는 있는지만 `token: true`).
//! - 리베레토의 글 목록(상태, 읽음)은 같은 주소에서 읽어 온다(`posts`, 마이그레이션 121). 보내기와 같이 연결이 열렸을 때만 묻는다.

mod posts;
pub mod text;

use std::io::Read;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use engram_core::json::{self, Value};
use engram_core::module::REMOTE_HIDE;
use engram_core::pg::lit_str;
use engram_core::url::urlsplit;
use engram_link::{Answer, Body, DraftPut, Message, Next, WAITS, next};
use sha2::{Digest, Sha256};

use crate::App;
use crate::args::{first, need_id, need_int, need_str};
use crate::fail::{D, Fail, Q, R, reject};
use crate::value::{at, i128_of};

pub const MODULE: &str = "libretto";
/// 봉투의 `source`. 리베레토가 토큰과 함께 이 이름을 본다.
const SOURCE: &str = "/engram";
/// 보내기 한 번을 누른 쪽이 기다리는 시간. 넘으면 보내는 중으로 답하고 뒤에서 끝낸다(화면의 API 기다림은 10초).
const PRESS_WAIT: Duration = Duration::from_secs(6);
const CONNECT: Duration = Duration::from_secs(8);
const READ: Duration = Duration::from_secs(20);
/// 답은 64KB 까지만 읽는다.
const ANSWER_MAX: u64 = 64 * 1024;
const FIRST: Duration = Duration::from_secs(20);
const EVERY: Duration = Duration::from_secs(15);

/// 받는 쪽(설정 `[libretto]`).
pub struct Site {
    /// 받는 길, 끝 `/` 까지(`https://example.com/api/link/`).
    pub url: String,
    /// 답의 주소는 이 안의 것만 링크로 둔다(`https://example.com`).
    pub site: String,
    pub token_file: Option<PathBuf>,
}

/// 설정을 읽는다. 주소가 없거나 틀리면 None(보내지 않는다). https 만 받고, http 는 이 맥 안(127.0.0.1, localhost)일 때만
/// 받는다(시험). 사용자 정보, 물음표, # 이 있으면 받지 않는다.
pub fn site_of(raw: &toml::Table) -> Option<Site> {
    let t = raw.get(MODULE)?.as_table()?;
    let url = t.get("url")?.as_str()?.trim();
    if url.is_empty() || url.len() > 500 || !url.bytes().all(|b| b.is_ascii_graphic()) || !url.ends_with('/') {
        return None;
    }
    let s = urlsplit(url).ok()?;
    let netloc = s.netloc.as_deref()?;
    let host = s.hostname()?;
    if netloc.contains('@') || s.query.is_some() || s.fragment.is_some() || s.port().is_err() {
        return None;
    }
    match s.scheme.as_deref()? {
        "https" => {}
        "http" if matches!(host.as_str(), "127.0.0.1" | "localhost") => {}
        _ => return None,
    }
    let token_file = t.get("token_file").and_then(toml::Value::as_str).filter(|p| !p.trim().is_empty()).map(engram_core::expand);
    Some(Site { url: url.to_owned(), site: format!("{}://{netloc}", s.scheme.as_deref()?), token_file })
}

/// 토큰 파일의 첫 줄. 16~512자의 보이는 ASCII 가 아니면 없는 것으로 본다. 값은 이 함수 밖에서 보내기에만 쓴다.
fn token_of(site: &Site) -> Option<String> {
    let raw = std::fs::read_to_string(site.token_file.as_ref()?).ok()?;
    let t = raw.lines().next()?.trim();
    ((16..=512).contains(&t.len()) && t.bytes().all(|b| b.is_ascii_graphic())).then(|| t.to_owned())
}

/// 바깥 https 주소면 그 site(`https://host`). 받는 쪽이 이 맥 안이면(시험) 답의 주소를 링크로 두지 않는다.
fn answer_site(site: &Site) -> String {
    if site.site.starts_with("https://") { site.site.clone() } else { String::new() }
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// 확인 화면과 보내기가 견주는 나갈 글의 지문.
fn print_of(title: &str, body: &str) -> String {
    hex(&Sha256::digest(format!("{title}\n{body}").as_bytes()))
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

fn int_of(v: &Value, k: &str) -> i64 {
    at(v, k).and_then(i128_of).map_or(0, |n| n as i64)
}

fn strs(items: &[String]) -> Value {
    Value::List(items.iter().map(Value::str).collect())
}

/// 노트 하나를 나갈 글로 만든 것과 막는 까닭.
struct Built {
    item: Value,
    version: i64,
    out: text::Out,
    print: String,
    /// 글이 막는 까닭(노트가 아님, 민감, 비밀값, 빈 글, 너무 긺). 연결 상태 까닭은 따로 본다.
    blocks: Vec<&'static str>,
    secret: Option<&'static str>,
}

enum Outcome {
    Retry(u64),
    Stopped,
}

impl App {
    /// 설정에 적은 이 맥의 이름들(엔그램과 화면 주소, 받는 Host). 본문의 이 이름 주소는 안쪽 주소로 본다.
    fn inner_hosts(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        let mut push = |h: Option<String>| {
            if let Some(h) = h.map(|h| h.to_lowercase()).filter(|h| !h.is_empty())
                && !out.contains(&h)
            {
                out.push(h);
            }
        };
        if let Some(list) = self.raw.get("engram_allowed_hosts").and_then(toml::Value::as_array) {
            for h in list {
                push(h.as_str().map(str::to_owned));
            }
        }
        let url_host = |u: Option<&str>| u.and_then(|u| urlsplit(u).ok()).and_then(|s| s.hostname());
        for k in ["engram_url", "status_url", "share_url", "share_public_url", "models_url"] {
            push(url_host(self.raw.get(k).and_then(toml::Value::as_str)));
        }
        if let Some(web) = self.raw.get("web").and_then(toml::Value::as_table) {
            for k in ["url", "old_url"] {
                push(url_host(web.get(k).and_then(toml::Value::as_str)));
            }
        }
        out
    }

    /// 쓰기 SQL 의 앞 두 인자(내 호스트, epoch). 뒤에서 도는 고리는 이름표가 없다.
    fn host_epoch(&self) -> String {
        format!("{}, {}", lit_str(&self.me), self.epoch)
    }

    fn hide(&self) -> String {
        format!("array[{}]::text[]", lit_str(REMOTE_HIDE))
    }

    /// `GET /libretto`: 스위치, 보낸 줄 수, 마지막 실패, 읽어 온 글 목록의 머리(reads), 받는 쪽(site)과 토큰이 있는지(ready).
    pub async fn libretto_state(&self) -> R {
        let mut out = self.sj(&format!("select core.link_state({})", lit_str(MODULE))).await?;
        let site = site_of(&self.raw);
        let token = site.as_ref().and_then(token_of).is_some();
        if let Value::Dict(d) = &mut out {
            d.insert("module".into(), Value::str(MODULE));
            d.insert("site".into(), site.as_ref().map_or(Value::Null, |s| Value::str(&s.site)));
            d.insert("token".into(), Value::Bool(token));
            d.insert("ready".into(), Value::Bool(site.is_some() && token));
        }
        Ok(out)
    }

    /// `POST /libretto/switch {on}`. 끄면(또는 다시 켜면) 기다리던 보내기를 바로 off 로 돌린다.
    pub async fn libretto_switch(&self, d: D) -> R {
        let out = self.door_switch(MODULE, d).await?;
        self.sj(&format!("select to_jsonb(core.link_send_pause({}, {}))", self.host_epoch(), lit_str(MODULE))).await?;
        Ok(out)
    }

    async fn build(&self, id: i64) -> R<Built> {
        let v = self
            .sj(&format!(
                "select coalesce((select jsonb_build_object('id', i.id, 'version', i.version, 'kind', i.kind, 'type', i.type, \
                 'title', i.title, 'body', coalesce(i.body, ''), \
                 'hidden', i.tags && {hide} or core.area_hidden(i.id, {hide})) from core.items i where i.id = {id}), 'null'::jsonb)",
                hide = self.hide()
            ))
            .await?;
        if matches!(v, Value::Null) {
            return Err(reject("not_found"));
        }
        let (title, body) = (s_of(&v, "title"), s_of(&v, "body"));
        let mut ids = text::ref_ids(body);
        ids.extend(text::ref_ids(title));
        let refs = if ids.is_empty() {
            Vec::new()
        } else {
            let list = ids.iter().map(i64::to_string).collect::<Vec<_>>().join(",");
            let rows = self.sj(&format!("select core.link_refs(array[{list}]::bigint[], {})", self.hide())).await?;
            match rows {
                Value::List(rows) => rows
                    .iter()
                    .map(|r| text::Ref {
                        id: int_of(r, "id"),
                        title: s_of(r, "title").to_owned(),
                        who: matches!(at(r, "who"), Ok(Value::Bool(true))),
                        hidden: !matches!(at(r, "hidden"), Ok(Value::Bool(false))),
                    })
                    .collect(),
                _ => Vec::new(),
            }
        };
        let out = text::outgoing(title, body, &refs, &self.inner_hosts());
        let mut blocks = Vec::new();
        if s_of(&v, "kind") != "note" || s_of(&v, "type") == "원고 글" {
            blocks.push("link_not_note");
        }
        if !matches!(at(&v, "hidden"), Ok(Value::Bool(false))) {
            blocks.push("link_sensitive");
        }
        let secret = crate::guard::secret_rule(&out.title).or_else(|| crate::guard::secret_rule(&out.body));
        if secret.is_some() {
            blocks.push("link_secret");
        }
        if out.title.is_empty() {
            blocks.push("link_no_title");
        }
        if out.body.trim().is_empty() {
            blocks.push("link_empty");
        }
        if out.title.chars().count() > 200 || out.body.chars().count() > 40_000 {
            blocks.push("link_too_long");
        }
        let print = print_of(&out.title, &out.body);
        let version = int_of(&v, "version");
        let item = Value::dict([
            ("id", Value::int(i128::from(id))),
            ("version", Value::int(i128::from(version))),
            ("title", Value::str(title)),
            ("kind", Value::str(s_of(&v, "kind"))),
        ]);
        Ok(Built { item, version, out, print, blocks, secret })
    }

    /// 그 노트의 끝나지 않은 줄과 마지막으로 받은 줄(본문 없이).
    async fn rows_of(&self, id: i64) -> R<(Value, Value)> {
        let rows = self.sj(&format!("select core.link_sends({}, {id}, false, 50)", lit_str(MODULE))).await?;
        let rows = match rows {
            Value::List(r) => r,
            _ => Vec::new(),
        };
        let open = rows.iter().find(|r| matches!(s_of(r, "state"), "sending" | "retry" | "off" | "stopped")).cloned();
        let done = rows.iter().find(|r| s_of(r, "state") == "done").cloned();
        Ok((open.unwrap_or(Value::Null), done.unwrap_or(Value::Null)))
    }

    /// 그 노트의 나갈 글이 마지막으로 받은 글과 똑같은가(리베레토에서 버린 글이면 아니다, `core.link_send_same`).
    async fn same_as_last(&self, id: i64, out: &text::Out) -> R<bool> {
        let v = self
            .sj(&format!(
                "select to_jsonb(core.link_send_same({}, {id}, {}, {}))",
                lit_str(MODULE),
                lit_str(&out.title),
                lit_str(&out.body)
            ))
            .await?;
        Ok(matches!(v, Value::Bool(true)))
    }

    /// `GET /libretto/preview?id=N`: 나갈 글 그대로, 바꾼 것(그림, 푼 링크, 사람, 안쪽 주소), 막는 까닭, 그 노트의 보낸 줄.
    /// 받은 적이 있으면(`last`) 지난번에 보낸 글과 견준 달라진 곳(`diff`: 제목 `title`, 본문 조각 `pieces`), 똑같은가(`same`),
    /// 「이번에는 안 보냄」으로 지금 판을 넘겼는가(`skipped`)도 싣는다.
    pub async fn libretto_preview(&self, q: &Q) -> R {
        let id = need_id(q)?;
        let b = self.build(id).await?;
        let state = self.libretto_state().await?;
        let (open, last) = self.rows_of(id).await?;
        let sent = match &last {
            Value::Null => Value::Null,
            l => self.sj(&format!("select coalesce(core.link_send_get({}, {}), 'null'::jsonb)", lit_str(MODULE), int_of(l, "id"))).await?,
        };
        let same = !matches!(sent, Value::Null) && self.same_as_last(id, &b.out).await?;
        let diff = match &sent {
            Value::Null => Value::Null,
            v => {
                let (t0, b0) = (s_of(v, "title"), s_of(v, "body"));
                let title = if t0 == b.out.title {
                    Value::Null
                } else {
                    Value::dict([("before", Value::str(t0)), ("after", Value::str(&b.out.title))])
                };
                let mut d = crate::diff::weave_json(b0, &b.out.body);
                if let Value::Dict(m) = &mut d {
                    m.insert("title".into(), title);
                }
                d
            }
        };
        let skipped = !matches!(last, Value::Null) && int_of(&last, "skip_version") >= b.version;
        let mut blocks: Vec<&str> = b.blocks.clone();
        if !matches!(at(&state, "on"), Ok(Value::Bool(true))) {
            blocks.push("link_off");
        }
        if !matches!(at(&state, "ready"), Ok(Value::Bool(true))) {
            blocks.push("link_not_ready");
        }
        if !matches!(open, Value::Null) {
            blocks.push("send_open");
        }
        if same {
            blocks.push("already_sent");
        }
        Ok(Value::dict([
            ("module", Value::str(MODULE)),
            ("item", b.item),
            ("title", Value::str(&b.out.title)),
            ("body", Value::str(&b.out.body)),
            ("chars", Value::int(b.out.body.chars().count() as i128)),
            ("print", Value::str(&b.print)),
            ("images", strs(&b.out.images)),
            ("links", strs(&b.out.links)),
            ("people", strs(&b.out.people)),
            ("hidden", Value::int(b.out.hidden as i128)),
            ("inner", Value::int(b.out.inner as i128)),
            ("lowered", Value::int(b.out.lowered as i128)),
            ("marks", Value::int(b.out.body.matches(text::MARK).count() as i128)),
            ("secret", b.secret.map_or(Value::Null, Value::str)),
            ("blocks", Value::List(blocks.into_iter().map(Value::str).collect())),
            ("on", at(&state, "on").cloned().unwrap_or(Value::Bool(false))),
            ("ready", at(&state, "ready").cloned().unwrap_or(Value::Bool(false))),
            ("site", at(&state, "site").cloned().unwrap_or(Value::Null)),
            ("open", open),
            ("last", last),
            ("same", Value::Bool(same)),
            ("skipped", Value::Bool(skipped)),
            ("diff", diff),
        ]))
    }

    /// `POST /libretto/skip {item, version}`: 고친 노트를 이번에는 보내지 않는다(주인만). 본 판(`version`)을 마지막으로 받은 줄에
    /// 적어 두고, 노트를 또 고칠 때까지 고친 노트 목록(`GET /libretto/resends`)에 내지 않는다. 아무것도 나가지 않는다.
    pub async fn libretto_skip(&self, d: D) -> R {
        let w = self.owner(&d)?;
        let id = need_int(&d, "item")?;
        let version = need_int(&d, "version")?;
        self.sj(&format!("select core.link_send_skip({w}, {}, {id}, {version})", lit_str(MODULE))).await
    }

    /// `GET /libretto/resends?item=N&limit=50`: 받은 뒤에 고친 노트(`core.link_resends`). 줄마다 지금 노트로 나갈 글을 만들어
    /// 지난번 글과 다른가(`changed`)를 단다. 판만 커지고 나갈 글이 같으면(태그만 바꿈) `changed` 가 false 다. 지문은 싣지 않는다.
    /// `item` 이 없으면 「이번에는 안 보냄」으로 넘긴 노트는 빠진다.
    pub async fn libretto_resends(&self, q: &Q) -> R {
        let item = match first(q, "item") {
            Some(s) if !s.is_empty() => {
                s.parse::<i64>().ok().filter(|n| *n > 0).ok_or_else(|| crate::fail::bad("item 은 숫자"))?.to_string()
            }
            _ => "null".to_owned(),
        };
        let limit = crate::args::need_limit(q, 50, 200, "limit")?;
        let rows = self.sj(&format!("select core.link_resends({}, {item}, {limit})", lit_str(MODULE))).await?;
        let Value::List(rows) = rows else { return Ok(Value::List(Vec::new())) };
        let mut out = Vec::with_capacity(rows.len());
        for mut r in rows {
            // 그 사이 지워졌거나 노트가 아니게 된 것은 빠진다
            let Ok(b) = self.build(int_of(&r, "item_id")).await else { continue };
            let changed = b.print != s_of(&r, "print");
            if let Value::Dict(m) = &mut r {
                m.shift_remove("print");
                m.insert("changed".into(), Value::Bool(changed));
                m.insert("blocks".into(), Value::List(b.blocks.iter().map(|c| Value::str(*c)).collect()));
            }
            out.push(r);
        }
        Ok(Value::List(out))
    }

    /// `POST /libretto/send {item, version, print}`: 주인만. 확인 화면에서 본 글(지문)과 같을 때만 보낸다.
    /// 답은 그 줄이다. 받는 쪽이 6초 안에 답하지 않으면 보내는 중(sending)으로 답하고 뒤에서 끝낸다.
    pub async fn libretto_send(self: &Arc<Self>, d: D) -> R {
        let w = self.owner(&d)?;
        let id = need_int(&d, "item")?;
        let version = need_int(&d, "version")?;
        let print = need_str(&d, "print")?;
        let site = site_of(&self.raw).ok_or_else(|| reject("link_not_ready"))?;
        if token_of(&site).is_none() {
            return Err(reject("link_not_ready"));
        }
        let b = self.build(id).await?;
        if b.version != version {
            return Err(reject("version_conflict"));
        }
        if b.print != print {
            return Err(reject("send_changed"));
        }
        if let Some(code) = b.blocks.first() {
            return Err(reject(code));
        }
        let row = self
            .sj(&format!(
                "select core.link_send_new({w}, {}, {id}, {version}, {}, {}, {})",
                lit_str(MODULE),
                lit_str(&b.out.title),
                lit_str(&b.out.body),
                self.hide()
            ))
            .await?;
        self.press(row).await
    }

    /// 누른 줄을 보낸다. [`PRESS_WAIT`] 안에 끝나면 끝난 줄, 아니면 보내는 중인 줄을 돌려준다. 받았으면 글 목록도 새로 읽는다:
    /// 앞서 읽은 목록은 보내기 전 것이라, 그대로 두면 노트 화면이 옛 상태를 보인다. 못 읽어도 보내기의 답은 바뀌지 않는다.
    async fn press(self: &Arc<Self>, row: Value) -> R {
        let app = self.clone();
        let sent = row.clone();
        let job = tokio::spawn(async move { app.deliver(sent).await });
        match tokio::time::timeout(PRESS_WAIT, job).await {
            Ok(Ok(Ok(done))) => {
                if s_of(&done, "state") == "done" {
                    let _ = self.posts_fresh(posts::AFTER_SEND_GAP).await;
                }
                Ok(done)
            }
            Ok(Ok(Err(f))) => Err(f),
            _ => Ok(row),
        }
    }

    /// 줄 하나(sending)를 보내고 답을 적는다. 토큰은 여기서만 읽는다.
    async fn deliver(&self, row: Value) -> R {
        let id = int_of(&row, "id");
        let tries = int_of(&row, "tries").max(1) as usize;
        let Some(site) = site_of(&self.raw) else { return self.finish(id, Outcome::Retry(wait(tries)), 0, "link_not_ready", "").await };
        let Some(token) = token_of(&site) else { return self.finish(id, Outcome::Retry(wait(tries)), 0, "link_not_ready", "").await };
        let message = Message {
            source: SOURCE.to_owned(),
            id: s_of(&row, "msg_id").to_owned(),
            time: s_of(&row, "sent_time").to_owned(),
            body: Body::DraftPut(DraftPut {
                doc: s_of(&row, "doc").to_owned(),
                rev: int_of(&row, "rev").max(0) as u64,
                title: s_of(&row, "title").to_owned(),
                body: s_of(&row, "body").to_owned(),
            }),
        };
        let raw = match message.write() {
            Ok(raw) => raw,
            Err(refusal) => {
                let detail = format!("{} {}", refusal.field, refusal.detail);
                return self.finish(id, Outcome::Stopped, 0, refusal.code.name(), detail.trim()).await;
            }
        };
        let url = site.url.clone();
        let sent = tokio::task::spawn_blocking(move || post(&url, &token, &raw)).await;
        let (status, answer, transport) = sent.unwrap_or((0, Vec::new(), "crash"));
        let parsed = json::loads(&String::from_utf8_lossy(&answer)).unwrap_or(Value::Null);
        let error = if status == 0 { transport.to_owned() } else { s_of(&parsed, "error").to_owned() };
        match next(status, &error) {
            Next::Done => {
                let a = Answer::read(&answer, &answer_site(&site));
                let state = a.state.map(|s| s.name()).unwrap_or("");
                self.finish_done(id, status, state, a.url.as_deref()).await
            }
            Next::Retry if tries > WAITS.len() => {
                let error = if error.is_empty() { format!("status_{status}") } else { error };
                self.finish(id, Outcome::Stopped, status, "gave_up", &format!("{error} {tries}")).await
            }
            Next::Retry => {
                let error = if error.is_empty() { format!("status_{status}") } else { error };
                self.finish(id, Outcome::Retry(wait(tries)), status, &error, &detail_of(&parsed)).await
            }
            Next::Off => self.finish(id, Outcome::Stopped, status, "connection_off", &detail_of(&parsed)).await,
            Next::Stop => {
                let error = if error.is_empty() { format!("status_{status}") } else { error };
                self.finish(id, Outcome::Stopped, status, &error, &detail_of(&parsed)).await
            }
        }
    }

    async fn finish(&self, id: i64, how: Outcome, status: u16, error: &str, detail: &str) -> R {
        let (outcome, wait_s) = match how {
            Outcome::Retry(s) => ("retry", s),
            Outcome::Stopped => ("stopped", 0),
        };
        say!("리베레토 보내기 {id} {outcome} {status} {error}");
        self.sj(&format!(
            "select core.link_send_done({}, {id}, {}, {status}, {}, {}, null, null, {wait_s})",
            self.host_epoch(),
            lit_str(outcome),
            lit_str(error),
            lit_str(detail)
        ))
        .await
    }

    async fn finish_done(&self, id: i64, status: u16, state: &str, url: Option<&str>) -> R {
        self.sj(&format!(
            "select core.link_send_done({}, {id}, 'done', {status}, null, null, {}, {}, 0)",
            self.host_epoch(),
            lit_str(state),
            url.map_or_else(|| "null".to_owned(), lit_str)
        ))
        .await
    }

    /// `GET /libretto/sends?item=N&open=1&limit=50`: 보낸 줄 목록(본문 없이), 새것부터.
    pub async fn libretto_sends(&self, q: &Q) -> R {
        let item = match first(q, "item") {
            Some(s) if !s.is_empty() => {
                s.parse::<i64>().ok().filter(|n| *n > 0).ok_or_else(|| crate::fail::bad("item 은 숫자"))?.to_string()
            }
            _ => "null".to_owned(),
        };
        let open = first(q, "open") == Some("1");
        let limit = crate::args::need_limit(q, 50, 200, "limit")?;
        self.sj(&format!("select core.link_sends({}, {item}, {open}, {limit})", lit_str(MODULE))).await
    }

    /// `GET /libretto/send?id=N`: 보낸 줄 하나(나간 글까지).
    pub async fn libretto_send_one(&self, q: &Q) -> R {
        let id = need_id(q)?;
        let v = self.sj(&format!("select coalesce(core.link_send_get({}, {id}), 'null'::jsonb)", lit_str(MODULE))).await?;
        if matches!(v, Value::Null) { Err(reject("not_found")) } else { Ok(v) }
    }

    /// `POST /libretto/again {id}`: 멈춘 보내기를 같은 글로 다시 보낸다(주인만).
    pub async fn libretto_again(self: &Arc<Self>, d: D) -> R {
        let w = self.owner(&d)?;
        let id = need_int(&d, "id")?;
        let site = site_of(&self.raw).ok_or_else(|| reject("link_not_ready"))?;
        if token_of(&site).is_none() {
            return Err(reject("link_not_ready"));
        }
        let row = self.sj(&format!("select core.link_send_again({w}, {}, {id}, {})", lit_str(MODULE), self.hide())).await?;
        self.press(row).await
    }

    /// `POST /libretto/cancel {id}`: 멈춘 보내기를 취소한다(주인만). 이미 도착했을 수 있다.
    pub async fn libretto_cancel(&self, d: D) -> R {
        let w = self.owner(&d)?;
        let id = need_int(&d, "id")?;
        self.sj(&format!("select core.link_send_cancel({w}, {}, {id})", lit_str(MODULE))).await
    }

    /// 때가 된 보내기를 보낸다(정본 기기에서만, 연결이 열려 있을 때만 SQL 이 내준다).
    async fn send_due(&self) -> Result<usize, Fail> {
        let rows = self.sj(&format!("select core.link_send_take({}, {}, 10)", self.host_epoch(), lit_str(MODULE))).await?;
        let Value::List(rows) = rows else { return Ok(0) };
        for row in &rows {
            self.deliver(row.clone()).await?;
        }
        Ok(rows.len())
    }
}

/// 실패한 줄의 `field`, `detail` 을 한 줄로(500자까지는 DB 가 자른다).
fn detail_of(v: &Value) -> String {
    let field = s_of(v, "field");
    let detail = s_of(v, "detail");
    let line = format!("{field} {detail}");
    line.chars().filter(|c| !c.is_control()).collect::<String>().trim().to_owned()
}

/// `tries` 번째 실패 뒤 기다릴 초.
fn wait(tries: usize) -> u64 {
    WAITS[tries.clamp(1, WAITS.len()) - 1].as_secs()
}

/// 보낸다. (상태, 답 글, 답이 없을 때의 까닭). 다른 곳으로 옮기라는 답(3xx)은 따라가지 않는다.
fn post(url: &str, token: &str, raw: &str) -> (u16, Vec<u8>, &'static str) {
    let agent = ureq::AgentBuilder::new().timeout_connect(CONNECT).timeout_read(READ).timeout_write(READ).redirects(0).build();
    let sent = agent
        .post(url)
        .set("Authorization", &format!("Bearer {token}"))
        .set("Content-Type", "application/cloudevents+json; charset=utf-8")
        .set("User-Agent", "engram-link")
        .send_string(raw);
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
    let _ = resp.into_reader().take(ANSWER_MAX).read_to_end(&mut body);
    (status, body, "")
}

fn code_of(f: &Fail) -> &str {
    match f {
        Fail::Reject(code, _) => code.as_str(),
        Fail::Db => "db_error",
        _ => "error",
    }
}

/// 뒤에서 도는 고리(보내기와 글 목록 읽기). 정본 기기가 아니면 쉰다. 시험에서만 `ENGRAM_LINK_EVERY`(초)로 줄인다.
pub async fn send_later(app: Arc<App>) {
    let every = std::env::var("ENGRAM_LINK_EVERY").ok().and_then(|s| s.parse().ok()).map_or(EVERY, Duration::from_secs);
    tokio::time::sleep(FIRST.min(every)).await;
    loop {
        if app.gate().is_ok() && app.modules.is_on(MODULE) {
            if let Err(f) = app.send_due().await {
                say!("리베레토 보내기 고리 실패 {}", code_of(&f));
            }
            if let Err(f) = app.posts_due().await {
                say!("리베레토 글 목록 고리 실패 {}", code_of(&f));
            }
        }
        tokio::time::sleep(every).await;
    }
}
