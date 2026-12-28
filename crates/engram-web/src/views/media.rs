//! 노트 본문이 가리키는 그림(`/img/번호`)과 붙인 파일(`/file/번호`). 옛 화면과 같은 규칙(`engram_base::media`)으로 낸다.
//!
//! - 누가 무엇을 받는지는 API 가 정한다. 이 화면은 화면 읽기와 같은 토큰으로 묻는다(`api::bearer`: 사람 기기와 이 맥 안 문은 주인 토큰,
//!   봇은 받은 토큰, 확인하지 못한 기기는 토큰 없이). 모듈이 꽂은 파일(장부 영수증)은 그 범위가 없으면 API 가 거절하고 여기서는 403 이다.
//! - 그림은 넷뿐이고(SVG 없음) 그 밖의 종류가 오면 내지 않는다. 파일은 늘 내려받기이고 sandbox CSP 를 건다.
//!   다른 사이트의 페이지가 끌어다 쓰지 못하게 하는 머리글(CORP same-origin)과 nosniff 는 문(`guard::secure_headers`)이 붙인다.
//! - 노트에 붙여 넣기와 올리기는 이 화면에 없다(옛 화면). 장부 영수증 올리기는 회계 거래 화면이 맡는다(`ledger_write`).

use std::sync::Arc;

use axum::Extension;
use axum::body::Body;
use axum::extract::{Path, Request, State};
use axum::http::header::{CACHE_CONTROL, CONTENT_DISPOSITION, CONTENT_SECURITY_POLICY, CONTENT_TYPE};
use axum::response::Response;
use engram_base::media;
use engram_core::json::Value;

use crate::Web;
use crate::api::{ApiFail, bearer};
use crate::guard::Caller;
use crate::views::refuse;

pub const IMG_PREFIX: &str = "/img/";
pub const FILE_PREFIX: &str = "/file/";

fn s<'a>(v: &'a Value, k: &str) -> Option<&'a str> {
    match v {
        Value::Dict(m) => match m.get(k) {
            Some(Value::Str(x)) => Some(x),
            _ => None,
        },
        _ => None,
    }
}

/// API 거절을 화면 답으로. 없는 번호는 404, 토큰·범위 거절은 403(꽂힌 파일), 그 밖은 API 실패 그대로다.
fn failed(web: &Web, req: &Request, e: &ApiFail) -> Response {
    let (code, why) = match e {
        ApiFail::Refused(404, _) => (404, "not_found"),
        ApiFail::Refused(401 | 403, _) => (403, "api_refused"),
        other => other.status(),
    };
    refuse(web, req.uri().path(), req.headers(), code, why)
}

/// API 가 준 바이트. 16진 글자가 깨졌으면 없다.
fn bytes_of(v: &Value) -> Option<Vec<u8>> {
    media::unhex(s(v, "hex")?)
}

/// 그림 하나(`GET /img/{번호}`). 바이트는 바뀌지 않아 이 기기에 오래 둔다.
pub async fn image(State(web): State<Arc<Web>>, Extension(who): Extension<Caller>, Path(id): Path<String>, req: Request) -> Response {
    if !media::id_ok(&id) {
        return refuse(&web, req.uri().path(), req.headers(), 404, "not_found");
    }
    let got = match web.api.get(bearer(&who, || web.cfg.owner_token()), format!("/image?id={id}")).await {
        Ok(v) => v,
        Err(e) => return failed(&web, &req, &e),
    };
    let mime = s(&got, "mime").filter(|m| media::IMAGE_MIMES.contains(m));
    let (Some(mime), Some(bytes)) = (mime, bytes_of(&got)) else {
        return refuse(&web, req.uri().path(), req.headers(), 502, "api_broken");
    };
    Response::builder()
        .header(CONTENT_TYPE, mime)
        .header(CONTENT_SECURITY_POLICY, media::IMAGE_CSP)
        .header(CACHE_CONTROL, media::IMMUTABLE)
        .body(Body::from(bytes))
        .unwrap()
}

/// 붙인 파일 하나(`GET /file/{번호}`). 늘 내려받기로 주고 페이지로 열리지 않게 한다.
pub async fn file(State(web): State<Arc<Web>>, Extension(who): Extension<Caller>, Path(id): Path<String>, req: Request) -> Response {
    if !media::id_ok(&id) {
        return refuse(&web, req.uri().path(), req.headers(), 404, "not_found");
    }
    let got = match web.api.get(bearer(&who, || web.cfg.owner_token()), format!("/file?id={id}")).await {
        Ok(v) => v,
        Err(e) => return failed(&web, &req, &e),
    };
    let (Some(name), Some(mime), Some(bytes)) = (s(&got, "name"), s(&got, "mime"), bytes_of(&got)) else {
        return refuse(&web, req.uri().path(), req.headers(), 502, "api_broken");
    };
    Response::builder()
        .header(CONTENT_TYPE, media::file_type(mime))
        .header(CONTENT_DISPOSITION, media::disposition(name))
        .header(CONTENT_SECURITY_POLICY, media::FILE_CSP)
        .header(CACHE_CONTROL, media::IMMUTABLE)
        .body(Body::from(bytes))
        .unwrap()
}
