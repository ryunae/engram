//! 장애 띠(「시스템 확인 필요」). 옛 화면과 같은 크레이트(`engram-band`)로 같은 줄을 같은 차례로 만든다.
//! 두 화면을 나란히 두고 견줄 때 띠가 다르면 안 되기 때문이다(12/27).
//!
//! state 폴더 파일은 바로 읽고, DB 값(토큰 만료, 완전 삭제 스위치)은 API `GET /band`(주인만)로, 그 밖은 옛 화면처럼 API 답으로 읽는다.
//! 띠를 누르면 옛 화면의 시스템 화면(`/status`)으로 간다. 시스템 화면은 아직 새 화면에 없다.

use std::time::Duration;

use engram_band::Source;
use engram_core::json::Value;

use crate::Web;
use crate::guard::Caller;

/// 띠 재료를 주는 API 길(주인만).
pub const PATH: &str = "/band";
/// 띠가 API 를 기다리는 시간. 화면을 그리기 전에 묻으므로 화면 읽기(`api::TIMEOUT`)보다 짧다.
/// 묻는 값은 정한 시간 동안 기억하니(`engram-band`) 대부분의 화면은 묻지 않고 그린다.
const TIMEOUT: Duration = Duration::from_secs(3);

/// 새 화면이 띠에 주는 값. API 는 주인 토큰으로 부른다(옛 화면이 psql 로 읽던 값이 주인만 읽는 `/band` 에 있다).
struct WebSource {
    url: String,
    bearer: Option<String>,
}

impl WebSource {
    fn band_field(&self, key: &str) -> Option<Value> {
        match self.api(PATH)? {
            Value::Dict(mut m) => m.shift_remove(key),
            _ => None,
        }
    }
}

impl Source for WebSource {
    fn api(&self, path: &str) -> Option<Value> {
        engram_cli::http::call_with(&self.url, "GET", path, None, TIMEOUT, self.bearer.clone()).ok()
    }

    fn token_list(&self) -> Value {
        self.band_field("tokens").unwrap_or(Value::Null)
    }

    fn purge_open_secs(&self) -> Option<i64> {
        match self.band_field("purge_open_secs")? {
            Value::Int(n) => n.parse().ok(),
            _ => None,
        }
    }

    fn off(&self) -> Vec<&'static str> {
        engram_band::launchd::watched_off()
    }
}

/// 이 화면에 그릴 띠 줄(띠에 보일 차례). 봇에게는 그리지 않는다. state 폴더가 설정에 없으면 띠가 없다.
pub async fn lines(web: &Web, who: &Caller) -> Vec<String> {
    let Some(band) = web.band.clone() else { return Vec::new() };
    if who.is_bot() {
        return Vec::new();
    }
    let src = WebSource { url: web.cfg.api_url.clone(), bearer: web.cfg.owner_token() };
    let got = tokio::task::spawn_blocking(move || band.alarms(&src)).await.unwrap_or_default();
    engram_band::order(&got).into_iter().map(str::to_owned).collect()
}

/// 띠를 누르면 가는 곳: 옛 화면의 시스템 화면. 보이는 줄이 낡은 지식 노트면 그 목록이다. 옛 화면 주소가 없으면 None.
pub fn href(old_url: Option<&str>, first: &str) -> Option<String> {
    old_url.map(|o| format!("{}/status{}", o.trim_end_matches('/'), engram_band::anchor(first)))
}
