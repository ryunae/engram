//! 모듈 AI 담당(`agent`)의 화면: `/ai`. 켜졌는지는 `screen` 이 모듈 목록으로 본다.

use super::*;

pub(super) fn route(c: &Ctx<'_>, path: &str) -> Option<R<Out>> {
    if path != "/ai" {
        return None;
    }
    Some(ai(c))
}

/// 자리마다 맡을 AI 와 모델, 최근 실행.
fn ai(c: &Ctx<'_>) -> R<Out> {
    let get = c.get;
    // 못 읽은 것은 빈 칸으로 그린다(옛 API, 러너가 아직 모델 목록을 안 채움)
    let runs = format!("/agent/runs?limit={}", pages::AI_RUNS);
    let got = fetch_concurrently(jobs![
        "assign" => move || or_on_api(get("/agent/assign"), Value::Null),
        "models" => || or_on_api(get("/agent/models"), Value::Null),
        "runs" => || or_on_api(get(&runs), Value::Null),
        "spend" => || or_on_api(get("/agent/spend"), Value::Null),
    ])?;
    let body = pages::ai_page(at(&got, "assign")?, at(&got, "models")?, at(&got, "runs")?, at(&got, "spend")?)?;
    Ok(Out::Page(Drawn { code: 200, title: "AI 담당".to_owned(), body, refresh: false, edit: true, here: None, write: false }))
}
