//! 대시보드의 「AI 리포트」 카드(자리 report, 마이그레이션 079). 가장 새 하루 리포트 하나를 접어 보이고, 「읽음」으로 닫는다.
//! 안 읽은 리포트가 쌓이면 실행기(engram-agent)가 새로 만들지 않으니 그때는 그 말을 함께 적는다.
//! 대시보드는 남이 볼 수도 있어 본문은 눌러야 펼쳐진다(회고 카드와 같다).

use super::*;

/// 실행기가 멈추는 안 읽은 수. engram-agent 의 `report::UNREAD_STOP` 과 같다.
pub const REPORT_STOP: i64 = 3;

/// `rep` 은 `/agent/reports?limit=1`(못 읽었으면 null). 오늘 것이 아니고 안 읽은 것도 없으면 그리지 않는다.
pub fn report_card(rep: &Value, today: Date) -> R<String> {
    if !truthy(rep) {
        return Ok(String::new());
    }
    let unread = match get(rep, "unread")? {
        Value::Int(n) => n.parse::<i64>().unwrap_or(0),
        _ => 0,
    };
    let list = items(at(rep, "items")?)?;
    let Some(r) = list.first() else { return Ok(String::new()) };
    let day = s_of(at(r, "day")?)?;
    let read = truthy(get(r, "read_at")?);
    if read && day != today.iso() {
        return Ok(String::new());
    }
    let id = int_of(at(r, "id")?)?;
    let wiki = IndexMap::new();
    let body = mdhtml::render(s_of(at(r, "body")?)?, Some(&wiki), false, false, "");
    let when = if day == today.iso() { "오늘".to_owned() } else { day.to_owned() };
    let action = if read {
        r#"<span class="dim">읽음</span>"#.to_owned()
    } else {
        format!(r#"<button type="button" class="rread" data-id="{id}">읽음</button>"#)
    };
    let stop = if unread >= REPORT_STOP {
        format!(r#"<p class="dim">안 읽은 리포트가 {unread}개라 새로 만들지 않아요. 읽음을 누르면 다시 만들어요.</p>"#)
    } else {
        String::new()
    };
    let inner = format!(
        r#"<details id="report-{id}"><summary>{} 리포트</summary><div class="md">{body}</div></details><p class="said" role="status"></p>{stop}{action}"#,
        e(&when)
    );
    let count = if unread > 0 { format!("안 읽음 {unread}") } else { e(&when) };
    Ok(card_opt("report", "AI 리포트", count, &inner, Opt::default()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rep(raw: &str) -> Value {
        json::loads(raw).unwrap()
    }

    #[test]
    fn card_shows_newest_and_stop_note() {
        let today = Date::parse("2026-11-28").unwrap();
        assert_eq!(report_card(&Value::Null, today).unwrap(), "", "못 읽었으면 없다");
        assert_eq!(report_card(&rep(r#"{"unread": 0, "items": []}"#), today).unwrap(), "");
        let old_read = r#"{"unread": 0, "items": [{"id": 3, "day": "2026-11-27", "body": "x", "read_at": "2026-11-27T08:00:00+09:00"}]}"#;
        assert_eq!(report_card(&rep(old_read), today).unwrap(), "", "읽은 지난 리포트는 접는다");
        let html = report_card(
            &rep(r#"{"unread": 3, "items": [{"id": 5, "day": "2026-11-28", "body": "**오늘 할 것**\n1. [[#12|미팅]] | 자료", "read_at": null}]}"#),
            today,
        )
        .unwrap();
        assert!(html.contains(r#"<button type="button" class="rread" data-id="5">읽음</button>"#), "{html}");
        assert!(html.contains(r#"<a href="/item/12">미팅</a>"#), "{html}");
        assert!(html.contains("새로 만들지 않아요") && html.contains("안 읽음 3"), "{html}");
        let html = report_card(
            &rep(r#"{"unread": 0, "items": [{"id": 5, "day": "2026-11-28", "body": "x", "read_at": "2026-11-28T08:00:00+09:00"}]}"#),
            today,
        )
        .unwrap();
        assert!(!html.contains("button") && html.contains(r#"<span class="dim">읽음</span>"#), "{html}");
    }
}
