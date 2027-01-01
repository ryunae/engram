//! `BaseHTTPRequestHandler` 자리. 경로표 없이 처리기 하나로 받아 이 차례로 본다:
//! Host·Origin → 경로 → 본문 → NUL → (쓰기면) 정본 호스트·비밀값 → 처리 → 상태 코드.

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::time::Instant;

use axum::body::{Body, to_bytes};
use axum::extract::{Request, State};
use axum::http::header::{CONNECTION, CONTENT_LENGTH, CONTENT_TYPE, SERVER, X_CONTENT_TYPE_OPTIONS};
use axum::http::{HeaderMap, Uri};
use axum::response::Response;
use engram_core::json::{BodyError, Value, dumps, loads_body};
use engram_core::pg::{lit_opt, lit_str};
use engram_core::{local_stamp, local_zone, py};

use crate::App;
use crate::fail::{D, Fail, Q, R, bad, next_step, reject, status};
use crate::guard::{no_nul, no_nul_query, refuse, refuse_secret};
use crate::token::Bearer;

const BODY_TOP: u64 = 5_000_000;
/// `POST /file` 과 `POST /ledger/receipt` 만 더 받는다. 파일 바이트를 16진 글자로 받아 두 배이고, 나머지는 JSON 껍데기다.
const FILE_BODY_TOP: u64 = 2 * crate::writes::FILE_BYTES as u64 + 4096;

pub type Job<'a> = Pin<Box<dyn Future<Output = R> + Send + 'a>>;
pub type Write = for<'a> fn(&'a Arc<App>, D) -> Job<'a>;

/// 성공 코드. `made` 는 재전송이면 200, 처음이면 201 이다.
#[derive(Clone, Copy)]
pub enum Done {
    Code(u16),
    Made,
    Created,
}

impl Done {
    fn code(self, out: &Value) -> R<u16> {
        let (key, yes, no) = match self {
            Done::Code(n) => return Ok(n),
            Done::Made => ("replayed", 200, 201),
            Done::Created => ("created", 201, 200),
        };
        let Value::Dict(m) = out else { return Err(Fail::Crash("TypeError")) };
        Ok(if py::truthy(m.get(key).ok_or(Fail::Crash("KeyError"))?) { yes } else { no })
    }
}

/// 응답 한 줄 로그에 쓸 것. 경로만 적는다. 물음에는 값이 섞인다.
/// `ledger` 는 경로표에 있는 쓰기에만 있다: 앱과 설정에 있는 이름표.
struct Line {
    method: String,
    path: String,
    ledger: Option<(Arc<App>, Option<String>)>,
    /// 요청을 받은 때. 로그 줄에 걸린 밀리초를 적는다
    t0: Instant,
}

/// 거절 장부(마이그레이션 042)에 한 줄. 오류 코드와 비밀값 규칙 이름만 보내고 본문은 보내지 않는다.
/// 응답을 기다리게 하지 않고, 실패하면(정본 호스트가 아님, 읽기 전용, DB 꺼짐) 버린다.
fn note_rejection(app: &Arc<App>, actor: Option<&str>, method: &str, path: &str, code: u16, body: &Value) {
    let Value::Dict(m) = body else { return };
    let Some(Value::Str(reason)) = m.get("error") else { return };
    let rule = match m.get("rule") {
        Some(Value::Str(r)) => Some(r.as_str()),
        _ => None,
    };
    let sql = format!(
        "select ops.note_rejection({}, {}, {}, {}, {}, {code}, {}, {})",
        lit_str(&app.me),
        app.epoch,
        lit_opt(actor),
        lit_str(method),
        lit_str(path),
        lit_str(reason),
        lit_opt(rule)
    );
    let app = app.clone();
    tokio::spawn(async move {
        let _ = app.pg.scalar(&sql).await;
    });
}

/// 찾기 걸린 시간(ops.find_times) 한 줄. 질의 글은 보내지 않는다. 거절 장부처럼 기다리지 않고, 실패하면 버린다.
fn note_find_time(app: &Arc<App>, ms: u128, sql: u128, rank: u128) {
    let n = |x: u128| x.min(i32::MAX as u128);
    let sql = format!("select ops.note_find_time({}, {}, {}, {}, {})", lit_str(&app.me), app.epoch, n(ms), n(sql), n(rank));
    let app = app.clone();
    tokio::spawn(async move {
        let _ = app.pg.scalar(&sql).await;
    });
}

/// 토큰으로 부른 시작 안내 읽기를 이름표별 하루 한 줄에 센다(`ops.brief_reads`). 답을 늦추지 않게 뒤에서 남기고 실패는 버린다.
fn note_brief_read(app: &Arc<App>, actor: &str) {
    let sql = format!("select ops.note_brief_read({}, {}, {})", lit_str(&app.me), app.epoch, lit_str(actor));
    let app = app.clone();
    tokio::spawn(async move {
        let _ = app.pg.scalar(&sql).await;
    });
}

impl Line {
    fn send(&self, code: u16, body: &Value, reason: &str) -> Response {
        let raw = dumps(body, false, false);
        let ms = self.t0.elapsed().as_millis();
        say!("{}{} {} {} {code} {ms}ms {reason}", local_stamp(), local_zone(), self.method, self.path);
        if let Some((app, actor)) = &self.ledger
            && (400..500).contains(&code)
        {
            note_rejection(app, actor.as_deref(), &self.method, &self.path, code, body);
        }
        Response::builder()
            .status(code)
            .header(SERVER, "engram/0")
            .header(CONTENT_TYPE, "application/json; charset=utf-8")
            // 브라우저가 답을 다른 종류로 짐작해 읽지 않게 한다
            .header(X_CONTENT_TYPE_OPTIONS, "nosniff")
            .body(Body::from(raw))
            .expect("상태 코드와 머리글이 고정이다")
    }

    fn fail(&self, f: Fail) -> Response {
        match f {
            Fail::Reject(reason, extra) => {
                let mut body = D::new();
                body.insert("error".into(), Value::str(&reason));
                body.extend(extra);
                if let Some(next) = next_step(&reason) {
                    body.insert("next".into(), Value::str(next));
                }
                self.send(status(&reason), &Value::Dict(body), &reason)
            }
            Fail::Secret(rule) => {
                self.send(422, &Value::dict([("error", Value::str("secret")), ("rule", Value::str(rule))]), &format!("secret {rule}"))
            }
            Fail::Bad(detail) => {
                self.send(400, &Value::dict([("error", Value::str("bad_request")), ("detail", Value::str(detail))]), "bad_request")
            }
            Fail::Db => self.send(500, &Value::dict([("error", Value::str("db_error"))]), "db_error"),
            Fail::Crash(name) => self.send(500, &Value::dict([("error", Value::str("internal"))]), name),
        }
    }

    fn no_route(&self) -> Response {
        self.send(404, &Value::dict([("error", Value::str("no_route"))]), "")
    }

    async fn call(&self, job: Job<'_>, done: Done) -> Response {
        match job.await.and_then(|out| Ok((done.code(&out)?, out))) {
            Ok((code, out)) => self.send(code, &out, ""),
            Err(f) => self.fail(f),
        }
    }
}

/// `urlparse(self.path)` 의 경로와 물음. `//` 로 시작하면 `/` 하나로 줄이고 마지막 조각의 `;` 뒤를 버린다.
fn target(uri: &Uri) -> (String, String) {
    let raw = uri.path();
    let mut path =
        if uri.scheme().is_none() && raw.starts_with("//") { format!("/{}", raw.trim_start_matches('/')) } else { raw.to_owned() };
    let last = path.rfind('/').unwrap_or(0);
    if let Some(i) = path[last..].find(';') {
        path.truncate(last + i);
    }
    (path, uri.query().unwrap_or("").to_owned())
}

/// `parse_qs`. 요청 줄은 latin-1 로 읽어, 인코딩하지 않은 글자는 바이트마다 한 글자가 된다.
pub fn parse_qs(qs: &str) -> Q {
    engram_core::url::parse_qs(&qs.bytes().map(char::from).collect::<String>())
}

/// `read_json`. 없는 본문은 `{}` 다.
async fn read_json(headers: &HeaderMap, body: Body, top: u64) -> R<D> {
    let n = headers.get(CONTENT_LENGTH).map_or(Some(0), |v| v.to_str().ok()?.parse::<u64>().ok());
    let n = n.ok_or_else(|| bad("Content-Length 가 맞지 않음"))?;
    if n > top {
        return Err(bad("너무 큼"));
    }
    let raw = if n == 0 { Default::default() } else { to_bytes(body, n as usize).await.map_err(|_| bad("JSON 이 아님"))? };
    let parsed = loads_body(if raw.is_empty() { b"{}" } else { &raw });
    match parsed {
        Ok((Value::Dict(d), false)) => Ok(d),
        // ponytail: 짝 없는 서로게이트는 Rust 글자에 담을 수 없다. SQL 로 넘길 수 없는 값이라 검사 앞에서 500 으로 끝낸다. 쓰인 적이 없는 값이다
        Ok((Value::Dict(_), true)) => Err(Fail::Crash("UnicodeEncodeError")),
        Ok(_) => Err(bad("JSON 객체가 아님")),
        Err(BodyError::NotFinite) => Err(bad("NaN, Infinity 는 받지 않음")),
        Err(BodyError::TooDeep) => Err(Fail::Crash("RecursionError")),
        Err(BodyError::Invalid) => Err(bad("JSON 이 아님")),
    }
}

/// `send_error(501)`. 이 답만 HTML 이다.
fn unsupported(method: &str) -> Response {
    let message = format!("Unsupported method ({})", py::repr(&Value::str(method)));
    let message = message.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    let page = format!(
        "<!DOCTYPE HTML>\n<html lang=\"en\">\n    <head>\n        <meta charset=\"utf-8\">\n        <style type=\"text/css\">\n            :root {{\n                color-scheme: light dark;\n            }}\n        </style>\n        <title>Error response</title>\n    </head>\n    <body>\n        <h1>Error response</h1>\n        <p>Error code: 501</p>\n        <p>Message: {message}.</p>\n        <p>Error code explanation: 501 - Server does not support this operation.</p>\n    </body>\n</html>\n"
    );
    Response::builder()
        .status(501)
        .header(SERVER, "engram/0")
        .header(CONNECTION, "close")
        .header(CONTENT_TYPE, "text/html;charset=utf-8")
        .body(Body::from(page))
        .expect("상태 코드와 머리글이 고정이다")
}

async fn serve(app: Arc<App>, req: Request) -> Response {
    let (parts, body) = req.into_parts();
    let (path, query) = target(&parts.uri);
    let line = Line { method: parts.method.as_str().to_owned(), path, ledger: None, t0: Instant::now() };
    if let Some(why) = refuse(&parts.headers, &app.allowed) {
        return line.send(403, &Value::dict([("error", Value::str(why))]), why);
    }
    // 토큰은 경로보다 먼저 본다. 틀린 토큰은 어느 경로든 401 이다. /health 는 토큰 없이도 된다
    let who = match crate::token::bearer(&parts.headers) {
        Bearer::None => None,
        Bearer::Bad => return line.fail(reject("bad_token")),
        Bearer::Sha(sha) => match app.token(&sha).await {
            Ok(Some(who)) => Some(who),
            Ok(None) => return line.fail(reject("bad_token")),
            Err(f) => return line.fail(f),
        },
    };
    // 바깥 읽기 문의 토큰(remote)은 일곱 GET 경로만 지나가고, 그 일곱은 아래에서 걸러진 길로만 간다
    let remote = who.as_ref().is_some_and(crate::token::Who::remote);
    // 론도 토큰(rondo)은 두 GET 경로만 지나가고, 연결 스위치가 열려 있을 때만 아래에서 걸러진 길로 간다
    let rondo = who.as_ref().is_some_and(crate::token::Who::rondo);
    // PM 토큰(pm)은 두 GET 과 POST 하나만 지나가고, 연결 스위치가 열려 있을 때만 답한다
    let pm = who.as_ref().is_some_and(crate::token::Who::pm);
    if remote {
        if !crate::token::remote_route(&line.method, &line.path) {
            return line.fail(reject("token_scope"));
        }
    } else if rondo {
        if !crate::token::rondo_route(&line.method, &line.path) {
            return line.fail(reject("token_scope"));
        }
    } else if pm {
        if !crate::token::pm_route(&line.method, &line.path) {
            return line.fail(reject("token_scope"));
        }
    } else if line.path != "/health"
        && let Err(f) = crate::token::check(who.as_ref(), crate::token::need(&line.method, &line.path))
    {
        return line.fail(f);
    }
    // 꺼진 모듈(`[modules] enabled` 에 없는 것)의 경로는 없는 경로와 같다
    if app.modules.api_off(&line.path) {
        return line.no_route();
    }
    // 본문을 읽기 전에 본다. 스위치는 부를 때마다 DB 에서 읽는다(닫은 바로 다음 부름부터 막힌다)
    if crate::token::pm_needs_door(pm, &line.path) {
        match app.door_open("pm").await {
            Ok(true) => {}
            Ok(false) => return line.fail(reject("connection_off")),
            Err(f) => return line.fail(f),
        }
    }
    // 모듈이 꽂은 파일(장부 영수증 등)은 그 모듈의 읽기 범위도 있어야 내려받는다. 번호가 틀리면 처리기가 거절한다
    if line.method == "GET" && line.path == "/file" {
        let check = match crate::args::need_id(&parse_qs(&query)) {
            Ok(id) => app.pinned_scopes(id).await.and_then(|need| need.into_iter().try_for_each(|s| crate::token::check(who.as_ref(), s))),
            Err(_) => Ok(()),
        };
        if let Err(f) = check {
            return line.fail(f);
        }
    }
    // 회계를 registro 로 옮겼으면 장부 길은 받은 내역 넣기만 열려 있다
    #[cfg(feature = "ledger")]
    if crate::registro::closed(&app.raw, &line.method, &line.path) {
        return line.fail(reject("ledger_moved"));
    }
    let route = match parts.method.as_str() {
        "GET" => {
            let q = parse_qs(&query);
            if let Some(w) = who.as_ref().filter(|_| rondo) {
                // 닫힌 연결은 404 connection_off 다. 론도는 401·403 이면 일을 멈추고 묻고, 그 밖이면 기억 없이 그대로 돈다.
                // 스위치는 부를 때마다 DB 에서 읽는다(닫은 바로 다음 부름부터 막힌다)
                return match (app.door_open("rondo").await, no_nul_query(&q)) {
                    (Err(f), _) | (_, Err(f)) => line.fail(f),
                    (Ok(false), _) => line.fail(reject("connection_off")),
                    (Ok(true), Ok(())) if line.path == "/memories" => line.call(Box::pin(app.memories_marked()), Done::Code(200)).await,
                    (Ok(true), Ok(())) => {
                        note_brief_read(&app, &w.actor);
                        line.call(Box::pin(app.brief(&q, Some(w), crate::reads::BriefFor::Rondo)), Done::Code(200)).await
                    }
                };
            }
            if line.path == "/health" {
                // strict=1 은 쓰기까지 돼야 200 이다. 읽기 전용 정비와 정본이 아닌 호스트는 정상 상태라 기본은 200 이다
                let strict = crate::args::first(&q, "strict") == Some("1");
                return match app.health().await {
                    Ok(out) => {
                        let out = if remote { crate::reads::health_remote(out) } else { out };
                        let good = py::truthy(&out["ok"]) && (!strict || py::truthy(&out["writable"]));
                        line.send(if good { 200 } else { 503 }, &Value::Dict(out), "")
                    }
                    Err(f) => line.fail(f),
                };
            }
            if line.path == "/find" {
                // 찾기만 성공한 줄 끝에 어디서 걸렸는지 적는다(sql=…ms rank=…ms). 느린 쪽이 SQL 인지 모델인지 로그로 가른다
                return match no_nul_query(&q) {
                    Ok(()) => match app.find_items(&q, remote).await {
                        Ok((out, took, (sql, rank))) => {
                            // 찾기 품질 재기(`find-eval`, eval=1)는 찾기 느림 띠에 섞지 않는다
                            if crate::args::first(&q, "eval") != Some("1") {
                                note_find_time(&app, line.t0.elapsed().as_millis(), sql, rank);
                            }
                            line.send(200, &out, &took)
                        }
                        Err(f) => line.fail(f),
                    },
                    Err(f) => line.fail(f),
                };
            }
            if line.path == "/brief" {
                // 부른 토큰에 따라 답이 다르다(이름표·범위 칸, remote 거르기). 경로표는 토큰을 모르니 여기서 부른다.
                // outside=1 은 토큰과 상관없이 바깥 문과 같이 거른다(화면의 「봇에게 줄 글 복사」). 거르기를 더하기만 한다
                let outside = remote || crate::args::first(&q, "outside") == Some("1");
                // 봇이 읽은 것만 센다: 토큰 없는 부름은 이름표를 모르고, 바깥 문 아닌 outside=1 은 기억 화면의 복사 글이다
                if let Some(w) = &who
                    && (remote || !outside)
                {
                    note_brief_read(&app, &w.actor);
                }
                let to = if outside { crate::reads::BriefFor::Outside } else { crate::reads::BriefFor::Inside };
                return match no_nul_query(&q) {
                    Ok(()) => line.call(Box::pin(app.brief(&q, who.as_ref(), to)), Done::Code(200)).await,
                    Err(f) => line.fail(f),
                };
            }
            if remote {
                // remote 에 열린 경로는 여기까지 모두 걸러진 길로 답했어야 한다. 경로 목록만 늘고 거르기가 없으면 열지 않는다
                return match (line.path.as_str(), no_nul_query(&q)) {
                    ("/item", Ok(())) => line.call(Box::pin(app.item_remote(&q)), Done::Code(200)).await,
                    ("/agenda", Ok(())) => line.call(Box::pin(app.agenda(&q, true)), Done::Code(200)).await,
                    ("/todos", Ok(())) => line.call(Box::pin(app.todos(&q, true)), Done::Code(200)).await,
                    // 작업판 모듈이 꺼졌거나 빌드에 없으면 위(`api_off`)에서 이미 404 다
                    #[cfg(feature = "work")]
                    ("/work", Ok(())) => line.call(Box::pin(app.work_remote(&q)), Done::Code(200)).await,
                    (_, Err(f)) => line.fail(f),
                    _ => line.fail(reject("token_scope")),
                };
            }
            let Some(job) = crate::routes::reads(&app, &line.path, &q) else { return line.no_route() };
            return match no_nul_query(&q) {
                Ok(()) => line.call(job, Done::Code(200)).await,
                Err(f) => line.fail(f),
            };
        }
        "POST" => crate::routes::posts(&line.path),
        "PUT" => crate::routes::puts(&line.path),
        other => return unsupported(other),
    };
    let Some((write, done)) = route else { return line.no_route() };
    // 경로표에 있는 쓰기만 거절 장부에 남긴다. 그래서 경로는 늘 표의 고정 글이다
    let mut line = Line { ledger: Some((app.clone(), None)), ..line };
    let top = if matches!(line.path.as_str(), "/file" | "/ledger/receipt") { FILE_BODY_TOP } else { BODY_TOP };
    let mut d = match read_json(&parts.headers, body, top).await.and_then(|d| no_nul(&d).map(|()| d)) {
        Ok(d) => d,
        Err(f) => return line.fail(f),
    };
    match &who {
        Some(w) => {
            if let Err(f) = crate::token::stamp(w, &mut d) {
                return line.fail(f);
            }
        }
        None if crate::token::required(&app.raw) => return line.fail(reject("token_required")),
        None => crate::token::note_missing(&line.path, &d),
    }
    // 기억(틀 「기억」)의 확인 여부는 본문이 아니라 토큰이 정한다. 손님이 같은 칸을 보내도 덮는다.
    // 쓰기 전체를 이 값 안에서 돌려 DB 가 같은 값을 본다(`engram_core::pg::OWNER_WRITE`, `core.memory_confirm`)
    let owner = who.as_ref().is_some_and(|w| w.scopes.iter().any(|s| s == "owner"));
    if matches!(line.path.as_str(), "/capture" | "/remember") {
        d.insert(crate::writes::OWNER_TOKEN.to_owned(), Value::Bool(owner));
    }
    // 이름표는 설정에 있는 것만 남긴다. 모르는 이름표는 손님이 보낸 값이라 남기지 않는다
    if let Some(ledger) = &mut line.ledger {
        ledger.1 = app.actor(&d).ok().map(str::to_owned);
    }
    // 쓰기는 모두 여기서 정본 호스트와 비밀값을 본다. 처리기는 다시 보지 않으므로 새 경로도 빠지지 않는다
    match app.gate().and_then(|()| refuse_secret(&d)) {
        Ok(()) => {
            let sent = engram_core::pg::OWNER_WRITE.scope(owner, line.call(write(&app, d), done)).await;
            app.notes_later();
            app.ocr_later();
            sent
        }
        Err(f) => line.fail(f),
    }
}

/// 손님이 끊겨도 끝까지 돈다. `axum` 은 끊기면 처리기를 취소해 쓰기가 반쯤 멈출 수 있다.
pub async fn entry(State(app): State<Arc<App>>, req: Request) -> Response {
    let t0 = Instant::now();
    let served = tokio::spawn(serve(app, req)).await;
    served.unwrap_or_else(|_| Line { method: String::new(), path: String::new(), ledger: None, t0 }.fail(Fail::Crash("Panic")))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(s: &str) -> (String, String) {
        target(&s.parse().unwrap())
    }

    #[test]
    fn paths_like_urlparse() {
        assert_eq!(at("/health"), ("/health".into(), "".into()));
        assert_eq!(at("/item?id=1"), ("/item".into(), "id=1".into()));
        assert_eq!(at("/item;a=b?id=1"), ("/item".into(), "id=1".into()));
        assert_eq!(at("/a;b/item"), ("/a;b/item".into(), "".into()));
        assert_eq!(at("/a/item;x;y"), ("/a/item".into(), "".into()));
        assert_eq!(at("//health"), ("/health".into(), "".into()));
        assert_eq!(at("///x//y"), ("/x//y".into(), "".into()));
        assert_eq!(at("http://evil//health?a=1"), ("//health".into(), "a=1".into()));
        assert_eq!(at("http://evil/health"), ("/health".into(), "".into()));
        assert_eq!(at("/he%61lth"), ("/he%61lth".into(), "".into()));
        assert_eq!(at("/item?id=1;x=2#z"), ("/item".into(), "id=1;x=2".into()));
    }

    #[test]
    fn queries_like_parse_qs() {
        let q = parse_qs("a=1&a=2&b=&c&=d&e=%ea%b0%80+x&f=%zz%2&g=%ff&&h=a=b");
        let rows: Vec<_> = q.iter().map(|(k, v)| (k.as_str(), v.iter().map(String::as_str).collect::<Vec<_>>())).collect();
        assert_eq!(
            rows,
            vec![
                ("a", vec!["1", "2"]),
                ("", vec!["d"]),
                ("e", vec!["가 x"]),
                ("f", vec!["%zz%2"]),
                ("g", vec!["\u{fffd}"]),
                ("h", vec!["a=b"])
            ]
        );
        assert_eq!(parse_qs("%00=1")["\0"], ["1"]);
        assert_eq!(parse_qs("q=가")["q"], ["\u{ea}\u{b0}\u{80}"]);
    }
}
