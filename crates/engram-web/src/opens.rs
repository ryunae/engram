//! 새 화면을 연 기록. 옛 화면(`opens.tsv`)과 같은 방식, 같은 칸으로 따로 적어 두 화면을 실제로 얼마나 여는지 견준다.
//! 화면의 스크립트(`web.js`)가 쪽을 열 때(`load`)와 탭으로 돌아올 때(`back`) `GET /seen?p=<주소>` 를 `X-Engram-Seen` 머리와 함께
//! 보낸다. 봇은 스크립트를 돌리지 않으니 사람만 세인다(토큰을 붙인 부름은 적지 않는다). 다시 읽기(폴링)는 열기가 아니라 세지 않는다.
//!
//! 한 줄: `시각 \t 문(local, tailnet) \t 기기 주소 \t load|back \t 주소`. 시각은 화면 시간대의 RFC 3339 다.
//! 파일은 `[paths] state_dir` 의 [`FILE`] 이고, 옛 화면 파일과 칸이 같아 같은 명령으로 센다.

use std::io::Write;
use std::path::Path;
use std::sync::{Arc, Mutex};

use axum::Extension;
use axum::body::Body;
use axum::extract::{Request, State};
use axum::http::StatusCode;
use axum::http::header::CACHE_CONTROL;
use axum::response::Response;

use crate::Web;
use crate::guard::{Caller, Door, served_peer};

pub const FILE: &str = "web-opens.tsv";
pub const PATH: &str = "/seen";
pub const HEADER: &str = "X-Engram-Seen";
const HOW: [&str; 2] = ["load", "back"];
/// 주소 글자 수 끝(옛 화면과 같다).
const PAGE_MAX: usize = 200;

static LOCK: Mutex<()> = Mutex::new(());

/// 적을 주소. `/` 로 시작하고 200자 안, 제어 문자 없이. 물음 칸은 뗀다.
pub fn page(p: &str) -> Option<&str> {
    let p = p.split('?').next().unwrap_or("");
    (p.starts_with('/') && p.chars().count() < PAGE_MAX && !p.chars().any(|c| c.is_control())).then_some(p)
}

/// 연 주소가 항목 하나(`/items/7`)면 그 번호.
pub fn opened_item(page: &str) -> Option<&str> {
    page.strip_prefix(crate::views::item::PREFIX).filter(|id| id.len() <= 18 && crate::views::item::digits(id))
}

/// 한 줄을 붙인다. 못 적어도 답은 그대로 나간다(까닭은 표준 오류에).
pub fn record(file: &Path, stamp: &str, place: &str, client: &str, how: &str, page: &str) {
    let _held = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let wrote = std::fs::OpenOptions::new()
        .append(true)
        .create(true)
        .open(file)
        .and_then(|mut f| f.write_all(format!("{stamp}\t{place}\t{client}\t{how}\t{page}\n").as_bytes()));
    if let Err(e) = wrote {
        eprintln!("{stamp} engram-web: 연 기록 못 남김 {} {e}", file.display());
    }
}

/// `GET /seen`. 늘 204 다(기록 여부를 바깥에 알리지 않는다).
pub async fn seen(
    State(web): State<Arc<Web>>,
    Extension(who): Extension<Caller>,
    Extension(door): Extension<Door>,
    req: Request,
) -> Response {
    let how = req.headers().get(HEADER).and_then(|v| v.to_str().ok()).filter(|v| HOW.contains(v));
    let query = engram_core::url::parse_qs(req.uri().query().unwrap_or(""));
    let asked = query.get("p").and_then(|v| v.first()).map_or("", String::as_str);
    if let (Some(how), Some(page), Some(dir), false) = (how, page(asked), web.cfg.state_dir.as_ref(), who.is_bot()) {
        let (place, client) = match door {
            Door::Local => ("local", "127.0.0.1".to_owned()),
            Door::Served => ("tailnet", served_peer(req.headers()).unwrap_or_default()),
        };
        let stamp = web.clock.now().to_zoned_datetime(web.cfg.tz.clone()).strftime("%Y-%m-%dT%H:%M:%S%:z").to_string();
        record(&dir.join(FILE), &stamp, place, &client, how, page);
    }
    // 고칠 수 있는 사람 기기에서 연 항목은 최근 연 항목에 올린다(옛 화면과 같은 `POST /recent`, 주인 토큰). 노트 목록의 최근 연 노트와
    // 옛 화면의 빠른 열기가 이것을 읽어 어느 기기, 어느 화면에서 열었든 같은 줄을 본다. 못 올려도 답은 그대로다
    if let (Some(_), Some(id), Caller::Human { .. }, Some(owner)) = (how, page(asked).and_then(opened_item), &who, web.cfg.owner.clone()) {
        let (api, token) = (web.api.clone(), web.cfg.owner_token());
        let body = engram_core::json::Value::dict([
            ("actor", engram_core::json::Value::Str(owner)),
            ("id", engram_core::json::Value::Int(id.to_owned())),
        ]);
        tokio::spawn(async move {
            let _ = api.send(token, "POST", "/recent", &body).await;
        });
    }
    Response::builder().status(StatusCode::NO_CONTENT).header(CACHE_CONTROL, "no-store").body(Body::empty()).unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_shape() {
        assert_eq!(page("/now"), Some("/now"));
        assert_eq!(page("/items/7?edit=1"), Some("/items/7"));
        assert_eq!(page(""), None);
        assert_eq!(page("now"), None);
        assert_eq!(page("/a\nb"), None);
        assert_eq!(page(&format!("/{}", "a".repeat(199))), None);
        assert_eq!(opened_item("/items/7"), Some("7"));
        assert_eq!(opened_item("/items/7/versions"), None);
        assert_eq!(opened_item("/items/"), None);
        assert_eq!(opened_item("/now"), None);
    }

    #[test]
    fn record_appends_one_line_per_open() {
        let dir = std::env::temp_dir().join(format!("engram-web-opens-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join(FILE);
        let _ = std::fs::remove_file(&f);
        record(&f, "2026-12-28T13:20:00+09:00", "tailnet", "phone", "load", "/now");
        record(&f, "2026-12-28T13:25:00+09:00", "tailnet", "phone", "back", "/now");
        let text = std::fs::read_to_string(&f).unwrap();
        assert_eq!(text, "2026-12-28T13:20:00+09:00\ttailnet\tphone\tload\t/now\n2026-12-28T13:25:00+09:00\ttailnet\tphone\tback\t/now\n");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
