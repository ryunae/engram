//! 엔그램 새 화면(재설계 5b 바탕). 옛 화면(engram-statuspage)과 따로 돌고 다른 주소(기본 127.0.0.1:8772)에 뜬다.
//! 서버가 HTML 을 그리고(axum + Maud), 화면 갱신은 htmx 로 한다. 빌드 도구와 JS 틀은 쓰지 않는다.
//!
//! 차례: `guard`(문 앞 검사, `device` 로 사람 기기 확인) -> `views`(화면, 읽기) 또는 `actions`(동작 표) -> `write`(쓰기 처리기)
//! -> `doc`(내용) -> `parts`(HTML)·.md·.json. 입력 칸의 한 줄 풀이는 `capture`.

pub mod actions;
pub mod api;
pub mod app;
pub mod assets;
pub mod band;
pub mod calendar;
pub mod capture;
pub mod clock;
pub mod config;
pub mod device;
pub mod doc;
pub mod events;
pub mod format;
pub mod guard;
pub mod icons;
pub mod ledger;
pub mod ledger_accounts;
pub mod ledger_write;
pub mod meals;
pub mod memory;
pub mod memory_write;
pub mod ms;
pub mod ms_file;
pub mod ms_lib;
pub mod ms_read;
pub mod ms_snap;
pub mod ms_write;
pub mod note_import;
pub mod note_list;
pub mod note_types;
pub mod notes;
pub mod notes_write;
pub mod once;
pub mod opens;
pub mod outer;
pub mod parts;
pub mod people_write;
pub mod project_write;
pub mod role;
pub mod routines;
pub mod seat;
pub mod upload;
pub mod views;
pub mod words;
pub mod write;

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
    pub devices: device::Devices,
    pub seats: seat::Seats,
    /// 같은 양식을 두 번 보내도 한 번만(API 에 열쇠가 없는 회계 쓰기).
    pub once: once::Once,
    /// 장애 띠(옛 화면과 같은 줄). `[paths] state_dir` 가 없으면 None 이고 띠가 없다.
    pub band: Option<Arc<engram_band::Band>>,
}

impl Web {
    pub fn new(cfg: Config, clock: Clock) -> Arc<Web> {
        let api = api::Api { url: cfg.api_url.clone() };
        let devices = device::Devices::new(cfg.human_devices.clone(), cfg.tailscale_bin.clone());
        let seats = seat::Seats::new(cfg.seat_key.clone());
        let band = cfg.state_dir.as_deref().map(|sd| Arc::new(engram_band::Band::new(sd, cfg.db_name.as_deref().unwrap_or(""))));
        Arc::new(Web { cfg, api, clock, devices, seats, once: once::Once::default(), band })
    }
}

/// 문 하나의 앱. 같은 화면이 두 문에 걸리고 문마다 누가 오는지가 다르다.
pub fn app(web: Arc<Web>, door: Door) -> Router {
    let gate = guard::Gate { names: Arc::new(guard::names(&web, door)), web: web.clone(), door };
    views::routes().merge(actions::routes()).merge(seat::routes()).with_state(web).layer(from_fn_with_state(gate, guard::check))
}
