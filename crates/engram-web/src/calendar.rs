//! 일정 구독(`/calendar.ics`). 폰 캘린더가 읽어 가는 글은 `engram-ics` 가 만들고, 새 화면은 옛 화면과 같은 길에 단다.
//! 기본 주소(443)를 새 화면으로 돌려도 폰 캘린더에 넣어 둔 구독 주소가 그대로 열린다.
//! 문 앞 검사(Host·Origin, serve 문은 tailnet 기기)를 지난 뒤에만 온다. 읽기는 다른 화면처럼 부르는 쪽의 토큰으로 한다
//! (사람 기기는 주인 토큰, 확인하지 못한 기기는 토큰 없이). API 를 못 읽으면 502 다. 저장하지 않게 한다.

use std::sync::Arc;

use axum::Extension;
use axum::body::Body;
use axum::extract::State;
use axum::http::StatusCode;
use axum::http::header::{CACHE_CONTROL, CONTENT_DISPOSITION, CONTENT_TYPE};
use axum::response::Response;
use engram_base::date::{Date, Stamp};
use engram_cli::Stop;

use crate::Web;
use crate::guard::Caller;

pub const PATH: &str = "/calendar.ics";

fn plain(code: StatusCode, text: &'static str) -> Response {
    Response::builder()
        .status(code)
        .header(CONTENT_TYPE, "text/plain; charset=utf-8")
        .header(CACHE_CONTROL, "no-store")
        .body(Body::from(text))
        .unwrap()
}

pub async fn feed(State(web): State<Arc<Web>>, Extension(who): Extension<Caller>) -> Response {
    let bearer = crate::api::bearer(&who, || web.cfg.owner_token());
    let url = web.api.url.clone();
    let now = web.clock.now();
    let Ok(today) = Date::of(&now.to_zoned_datetime(web.cfg.tz.clone()).date().to_string()) else {
        return plain(StatusCode::INTERNAL_SERVER_ERROR, "date");
    };
    let stamp = Stamp { micros: now.as_microsecond() };
    let got = tokio::task::spawn_blocking(move || {
        let get = |p: &str| engram_cli::http::call_with(&url, "GET", p, None, crate::api::TIMEOUT, bearer.clone());
        engram_ics::calendar(&get, today, stamp)
    })
    .await;
    match got {
        Ok(Ok(text)) => Response::builder()
            .header(CONTENT_TYPE, engram_ics::CONTENT_TYPE)
            .header(CONTENT_DISPOSITION, engram_ics::DISPOSITION)
            .header(CACHE_CONTROL, "no-store")
            .body(Body::from(text))
            .unwrap(),
        Ok(Err(Stop::Api(..))) => plain(StatusCode::BAD_GATEWAY, "api"),
        Ok(Err(e)) => {
            eprintln!("engram-web: 일정 구독 글 못 만듦 {e:?}");
            plain(StatusCode::INTERNAL_SERVER_ERROR, "calendar")
        }
        Err(_) => plain(StatusCode::INTERNAL_SERVER_ERROR, "calendar"),
    }
}
