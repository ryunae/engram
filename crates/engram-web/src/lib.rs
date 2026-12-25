//! 엔그램 새 화면(재설계 5b 바탕). 옛 화면(engram-statuspage)과 따로 돌고 다른 주소(기본 127.0.0.1:8772)에 뜬다.
//! 서버가 HTML 을 그리고(axum + Maud), 화면 갱신은 htmx 로 한다. 빌드 도구와 JS 틀은 쓰지 않는다.
//!
//! 차례: `guard`(문 앞 검사) -> `views`(화면, 읽기) 또는 `actions`(동작 표, 쓰기) -> `doc`(내용) -> `parts`(HTML)·.md·.json.

pub mod actions;
pub mod api;
pub mod assets;
pub mod clock;
pub mod config;
pub mod doc;
pub mod format;
pub mod guard;
pub mod icons;
pub mod parts;
pub mod role;
pub mod views;
pub mod words;

use std::sync::Arc;

use axum::Router;
use axum::middleware::from_fn_with_state;

pub use clock::Clock;
pub use config::Config;
pub use guard::Door;

pub struct Web {
    pub cfg: Config,
    pub api: api::Api,
    pub clock: Clock,
}

impl Web {
    pub fn new(cfg: Config, clock: Clock) -> Arc<Web> {
        let api = api::Api { url: cfg.api_url.clone() };
        Arc::new(Web { cfg, api, clock })
    }
}

/// 문 하나의 앱. 같은 화면이 두 문에 걸리고 문마다 누가 오는지가 다르다.
pub fn app(web: Arc<Web>, door: Door) -> Router {
    let gate = guard::Gate { names: Arc::new(guard::names(&web, door)), web: web.clone(), door };
    views::routes().merge(actions::routes()).with_state(web).layer(from_fn_with_state(gate, guard::check))
}
