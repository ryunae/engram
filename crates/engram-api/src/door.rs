//! 연결 스위치(모듈의 `door`, 마이그레이션 118). 바깥 시스템이 엔그램 글을 가져가는 연결을 주인이 열고 닫는다.
//! 설정(`[modules] enabled`)에서 꺼진 연결은 경로가 없고(404 no_route), 켜진 연결은 처음엔 닫혀 있다.
//! 읽기(`GET /<연결>`)와 바꾸기(`POST /<연결>/switch`)는 모두 주인만이다(모듈의 범위가 owner).
//! 연결이 닫히면 그 연결의 토큰이 읽는 길은 404 connection_off 다(`http::serve`). 이미 가져간 글은 돌아오지 않는다.

use engram_core::json::Value;
use engram_core::pg::lit_str;

use crate::App;
use crate::fail::{D, R, bad};

impl App {
    /// 연결의 지금 상태(`core.module_switch`). 론도는 실을 기억 수(`marked`), 살아 있는 론도 토큰(`tokens`),
    /// 마지막으로 시작 안내를 받아 간 때(`last_read`)를 더한다(`core.rondo_state`). PM 은 볼 수 있는 프로젝트 수(`projects`)와
    /// 살아 있는 PM 토큰(`tokens`)을 더한다(`core.pm_state`).
    pub async fn door_state(&self, module: &'static str) -> R {
        let sql = match module {
            "rondo" => format!(
                "select core.rondo_state({}, array[{}]::text[])",
                lit_str(engram_core::module::RONDO_TAG),
                lit_str(engram_core::module::REMOTE_HIDE)
            ),
            "pm" => format!("select core.pm_state({})", crate::reads::hide_sql()),
            _ => format!("select core.module_switch({})", lit_str(module)),
        };
        let mut out = self.sj(&sql).await?;
        if let Value::Dict(d) = &mut out {
            d.insert("module".into(), Value::str(module));
        }
        Ok(out)
    }

    /// 연결을 열거나 닫는다. 본문 `on` 은 참·거짓. 주인 이름표만 된다(`App::owner`). 같은 상태로 바꾸면 changed=false.
    pub async fn door_switch(&self, module: &'static str, d: D) -> R {
        let w = self.owner(&d)?;
        let on = match d.get("on") {
            Some(Value::Bool(b)) => *b,
            _ => return Err(bad("on 은 true 나 false")),
        };
        let mut out = self.sj(&format!("select core.module_switch_set({w}, {}, {on})", lit_str(module))).await?;
        if let Value::Dict(d) = &mut out {
            d.insert("module".into(), Value::str(module));
        }
        Ok(out)
    }
}
