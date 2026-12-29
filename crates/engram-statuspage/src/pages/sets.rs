//! 봇 묶음(마이그레이션 117, API `GET /sets`, `GET /set`, `POST /sets/revert`). 봇이 쓰면 트리거가 이름표마다 10분 간격으로 묶는다.
//!
//! - 봇이 한 일 화면(`/bots`, 묶음을 되돌릴 수 있는 7일 안의 날)의 봇마다 접은 「묶음 N」([`set_fold`]). 한 줄이 묶음 하나이고
//!   줄 전체가 묶음 화면으로 간다. 첫 화면에는 두지 않는다(묶음이 위에 쌓이면 일의 흐름이 안 보인다, 2026-12-29 사용자).
//! - 묶음 화면(`/sets/<번호>`, [`set_page`]): 누가, 언제, 왜, 어디서, 바뀐 항목(바꾼 칸, 새로 만듦)과 바뀐 연결, 「묶음 되돌리기」
//!   (두 번 눌러 되돌린다, 동작 `set_revert`). 되돌린 뒤 다른 쓰기가 같은 칸을 고쳐 두어 남긴 것은 지금 값과 묶음 앞 값을 나란히 보인다.
//! - 칩은 예외에만 단다(되돌림). 봇이 아직 쓰는 묶음, 7일이 지난 묶음은 상태 한 줄로 적는다.

use super::*;

/// 묶음은 마지막에 쓴 뒤 7일 안에만 되돌린다. 봇이 한 일 화면도 그만큼만 묶음을 붙인다.
pub const SET_DAYS: i64 = 7;
/// 봇 하나의 접기에 보이는 묶음 수. 나머지는 수만 적는다.
pub const SET_ROWS: usize = 20;
/// 묶음 줄 제목(앞 항목 제목들)의 끝.
const TITLE_MAX: usize = 60;
/// 남긴 칸 값 한 줄의 끝.
const VALUE_MAX: usize = 80;

fn clip(s: &str, most: usize) -> String {
    if s.chars().count() <= most { s.to_owned() } else { s.chars().take(most).collect::<String>() + "..." }
}

/// 비지 않은 글 칸.
fn text<'a>(v: &'a Value, k: &str) -> R<Option<&'a str>> {
    Ok(match get(v, k)? {
        Value::Str(s) if !s.trim().is_empty() => Some(s.trim()),
        _ => None,
    })
}

fn count(v: &Value, k: &str) -> R<i128> {
    int_get(v, k, 0)
}

/// 묶음 하나의 이름: 봇이 적은 왜, 없으면 앞의 항목 제목 셋(목록은 `titles`, 묶음 하나는 `items` 의 제목), 그것도 없으면 번호.
fn set_title(s: &Value) -> R<String> {
    if let Some(why) = text(s, "why")? {
        return Ok(clip(why, TITLE_MAX));
    }
    let mut titles = Vec::new();
    if let Ok(list) = items(get(s, "titles")?) {
        for t in list {
            if let Value::Str(t) = t {
                titles.push(t.as_str());
            }
        }
    } else if let Ok(list) = items(get(s, "items")?) {
        for x in list.iter().take(3) {
            titles.extend(text(x, "title")?);
        }
    }
    Ok(if titles.is_empty() { format!("묶음 {}", str_of(get(s, "id")?)) } else { clip(&titles.join(" | "), TITLE_MAX) })
}

/// 처음 쓴 때와 마지막 때. 같은 분이면 하나, 같은 날이면 끝은 시각만, 다른 날이면 둘 다 날짜를 붙인다.
fn span(s: &Value) -> R<String> {
    let at = |k: &str| -> R<Option<date::Wall>> { Ok(text(s, k)?.and_then(date::here_of)) };
    Ok(match (at("started_at")?, at("last_at")?) {
        (Some(a), Some(b)) if a.hm() == b.hm() && a.date == b.date => a.hm(),
        (Some(a), Some(b)) if a.date == b.date => format!("{} - {}", a.hm(), b.hm()),
        (Some(a), Some(b)) => format!("{} {} - {} {}", md_day(a.date), a.hm(), md_day(b.date), b.hm()),
        (Some(a), None) | (None, Some(a)) => a.hm(),
        (None, None) => String::new(),
    })
}

/// 묶음이 바꾼 수: `항목 3개 | 새로 1개 | 연결 2개`.
fn counts(s: &Value) -> R<String> {
    let mut out = vec![format!("항목 {}개", count(s, "items")?)];
    let (made, links) = (count(s, "made")?, count(s, "links")?);
    if made > 0 {
        out.push(format!("새로 {made}개"));
    }
    if links > 0 {
        out.push(format!("연결 {links}개"));
    }
    Ok(out.join(" | "))
}

fn reverted(s: &Value) -> R<bool> {
    Ok(text(s, "reverted_at")?.is_some())
}

/// 묶음 줄 하나. 줄 전체가 묶음 화면으로 간다.
fn set_row(s: &Value) -> R<LRow> {
    let id = str_of(get(s, "id")?);
    let back = reverted(s)?;
    Ok(LRow {
        key: format!("set-{id}"),
        href: Some(format!("/sets/{id}")),
        title: set_title(s)?,
        chip: if back { state_chip("되돌림") } else { String::new() },
        meta: vec![span(s)?, counts(s)?].into_iter().filter(|m| !m.is_empty()).collect(),
        dim: back,
    })
}

/// 봇이 한 일 화면의 봇 하나 아래에 접어 두는 그날의 묶음. `sets` 는 `GET /sets?days=…` 의 답(못 읽었으면 null, 접기가 없다)이고
/// 그 가운데 이 봇이 그날 마지막으로 쓴 묶음만 새것부터 보인다.
pub fn set_fold(sets: &Value, actor: &Value, day: Date) -> R<String> {
    if !truthy(sets) {
        return Ok(String::new());
    }
    let mut mine = Vec::new();
    for s in items(get(sets, "rows")?)? {
        let on_day = text(s, "last_at")?.and_then(date::here_of).is_some_and(|w| w.date == day);
        if on_day && same(get(s, "actor")?, actor) {
            mine.push(s);
        }
    }
    if mine.is_empty() {
        return Ok(String::new());
    }
    let rows = mine.iter().take(SET_ROWS).map(|s| set_row(s)).collect::<R<Vec<_>>>()?;
    let more = mine.len() - rows.len();
    let tail = if more > 0 { format!(r#"<p class="m">그 밖 {more}개</p>"#) } else { String::new() };
    Ok(format!(r#"<details class="fold sets"><summary>묶음 {}</summary>{}{tail}</details>"#, mine.len(), lrows(&rows)))
}

/// 칸 이름을 사람 말로. 모르는 칸은 「칸」이다(내부 이름을 보이지 않는다).
fn field_word(f: &str) -> &'static str {
    match f {
        "title" => "제목",
        "body" => "본문",
        "day" => "날짜",
        "end_day" => "끝 날짜",
        "starts_at" => "시작 시각",
        "ends_at" => "끝 시각",
        "status" => "상태",
        "tags" => "태그",
        "project_id" => "프로젝트",
        "props" => "틀 칸",
        "assignee" => "맡은 이",
        "repeat" => "되풀이",
        "tz" => "시간대",
        "made" => "새로 만듦",
        _ => "칸",
    }
}

/// 남긴 칸의 값 한 줄. 글은 그대로, 목록은 세로줄로 잇고, 없으면 「없음」.
fn value_text(v: &Value) -> String {
    match v {
        Value::Null => "없음".to_owned(),
        Value::Str(s) if s.is_empty() => "없음".to_owned(),
        Value::Str(s) => s.clone(),
        Value::List(l) if l.is_empty() => "없음".to_owned(),
        Value::List(l) => l.iter().map(value_text).collect::<Vec<_>>().join(" | "),
        other => str_of(other),
    }
}

fn item_href(v: &Value) -> Option<String> {
    matches!(v, Value::Int(_)).then(|| format!("/item/{}", str_of(v)))
}

/// 바뀐 항목 한 줄: 제목, 새로 만듦과 바꾼 칸. 지금 끝났거나 그만둔 항목은 흐리게.
fn item_row(x: &Value) -> R<LRow> {
    let mut meta = Vec::new();
    if matches!(get(x, "made")?, Value::Bool(true)) {
        meta.push("새로 만듦".to_owned());
    }
    let mut words: Vec<&str> = Vec::new();
    if let Ok(fields) = items(get(x, "fields")?) {
        for f in fields {
            if let Value::Str(f) = f {
                let w = field_word(f);
                if !words.contains(&w) {
                    words.push(w);
                }
            }
        }
    }
    if !words.is_empty() {
        meta.push(words.join(", "));
    }
    let id = get(x, "item_id")?;
    Ok(LRow {
        key: format!("si-{}", str_of(id)),
        href: item_href(id),
        title: text(x, "title")?.unwrap_or("제목 없음").to_owned(),
        chip: String::new(),
        meta,
        dim: matches!(text(x, "status")?, Some("done" | "cancelled")),
    })
}

/// 바뀐 연결 한 줄: `앞 항목 | 뒤 항목`, 더함이나 뗌과 연결 이름. 앞 항목으로 간다.
fn link_row(x: &Value) -> R<LRow> {
    let (from, to) = (get(x, "from")?, get(x, "to")?);
    let name = |v: &Value| -> R<String> { Ok(text(v, "title")?.unwrap_or("제목 없음").to_owned()) };
    let mut meta = vec![if text(x, "op")? == Some("remove") { "연결 뗌" } else { "연결 더함" }.to_owned()];
    meta.extend(text(x, "label")?.map(str::to_owned));
    Ok(LRow {
        key: format!("sl-{}", str_of(get(x, "link_id")?)),
        href: item_href(get(from, "id")?),
        title: format!("{} | {}", name(from)?, name(to)?),
        chip: String::new(),
        meta,
        dim: false,
    })
}

/// 되돌리지 않고 둔 칸 한 줄: 칸 이름, 지금 값과 묶음 앞 값(본문과 새로 만든 항목은 값을 싣지 않는다).
fn kept_row(x: &Value, n: usize) -> R<LRow> {
    let field = text(x, "field")?.unwrap_or("");
    let mut meta = vec![field_word(field).to_owned()];
    if !matches!(field, "made" | "*" | "body") {
        meta.push(format!("지금: {}", clip(&value_text(get(x, "now")?), VALUE_MAX)));
        meta.push(format!("묶음 앞: {}", clip(&value_text(get(x, "before")?), VALUE_MAX)));
    }
    let id = get(x, "item_id")?;
    Ok(LRow {
        key: format!("sk-{n}"),
        href: item_href(id),
        title: text(x, "title")?.unwrap_or("제목 없음").to_owned(),
        chip: String::new(),
        meta,
        dim: false,
    })
}

/// 묶음 화면. `s` 는 `GET /set?id=` 의 답이다. 되돌릴 수 있으면 「묶음 되돌리기」(edit.js 의 setrv, 두 번 눌러 보낸다)를,
/// 아니면 까닭 한 줄을 둔다. 뒤로 가기는 그 묶음을 마지막으로 쓴 날의 봇이 한 일 화면이다.
pub fn set_page(s: &Value, today: Date) -> R<String> {
    let id = str_of(get(s, "id")?);
    let last = text(s, "last_at")?.and_then(date::here_of).map(|w| w.date);
    let back = match last {
        Some(d) if d != today => format!("/bots?day={}", d.iso()),
        _ => "/bots".to_owned(),
    };
    let head = format!(r#"<div class="head">{}<h1>{}</h1></div>"#, arrow_a(&back, "< 봇이 한 일"), e(&set_title(s)?));
    let mut who = vec![str_of(get(s, "actor")?)];
    who.extend(last.filter(|d| *d != today).map(md_day));
    who.push(span(s)?);
    who.extend(text(s, "source")?.map(str::to_owned));
    let mut lines = format!(r#"<p class="m">{}</p>"#, e(&who.into_iter().filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" | ")));
    if let Some(why) = text(s, "why")?.filter(|w| w.chars().count() > TITLE_MAX) {
        lines += &format!("<p>{}</p>", e(why));
    }
    let live = matches!(get(s, "live")?, Value::Bool(true));
    let can = matches!(get(s, "can_revert")?, Value::Bool(true));
    let act = if reverted(s)? {
        let at = text(s, "reverted_at")?
            .and_then(date::here_of)
            .map(|w| if w.date == today { w.hm() } else { format!("{} {}", md_day(w.date), w.hm()) });
        let mut bits = vec!["되돌림".to_owned()];
        bits.extend(at);
        bits.extend(text(s, "reverted_by")?.map(str::to_owned));
        format!(r#"<p class="m">{}</p>"#, e(&bits.join(" | ")))
    } else if !can {
        r#"<p class="m">7일이 지나 되돌릴 수 없어요</p>"#.to_owned()
    } else {
        let note = if live {
            r#"<p class="m">봇이 아직 쓰는 중이에요. 되돌린 뒤에 쓰는 것은 새 묶음이 돼요</p>"#
        } else {
            ""
        };
        format!(r#"{note}<div class="setrv"><button type="button" class="bad" data-set="{}">묶음 되돌리기</button></div>{SAID}"#, e(&id))
    };
    let mut cards = card_opt("set", "", "", &(lines + &act), Opt { bare: true, anchor: "set-head", ..Opt::default() });
    let list = |k: &str| -> R<&[Value]> { Ok(items(get(s, k)?).unwrap_or(&[])) };
    let kept = list("kept")?;
    if !kept.is_empty() {
        let rows = kept.iter().enumerate().map(|(n, x)| kept_row(x, n)).collect::<R<Vec<_>>>()?;
        cards += &card_opt("set", "되돌리지 않고 둔 것", rows.len(), &lrows(&rows), Opt::default());
    }
    let changed = list("items")?.iter().map(item_row).collect::<R<Vec<_>>>()?;
    if !changed.is_empty() {
        cards += &card_opt("set", "바뀐 항목", changed.len(), &lrows(&changed), Opt::default());
    }
    let links = list("links")?.iter().map(link_row).collect::<R<Vec<_>>>()?;
    if !links.is_empty() {
        cards += &card_opt("set", "바뀐 연결", links.len(), &lrows(&links), Opt::default());
    }
    Ok(head + &format!(r#"<div class="sheet">{cards}</div>"#))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(raw: &str) -> Value {
        json::loads(raw).unwrap()
    }

    fn day() -> Date {
        Date::of("2026-12-29").unwrap()
    }

    const SETS: &str = r#"{"total": 4, "rows": [
      {"id": 12, "actor": "mybot", "why": null, "source": null, "started_at": "2026-12-29T09:10:00+09:00", "last_at": "2026-12-29T09:14:00+09:00",
       "reverted_at": null, "reverted_by": null, "live": false, "can_revert": true, "items": 3, "made": 1, "links": 2, "titles": ["가 노트", "나 할 일", "다 일정"]},
      {"id": 11, "actor": "mybot", "why": "주간 정리", "source": "작업판 #12", "started_at": "2026-12-29T08:00:00+09:00", "last_at": "2026-12-29T08:00:00+09:00",
       "reverted_at": "2026-12-29T10:00:00+09:00", "reverted_by": "user", "live": false, "can_revert": false, "items": 1, "made": 0, "links": 0, "titles": ["라"]},
      {"id": 10, "actor": "other", "why": null, "started_at": "2026-12-29T07:00:00+09:00", "last_at": "2026-12-29T07:00:00+09:00",
       "reverted_at": null, "live": false, "can_revert": true, "items": 1, "made": 0, "links": 0, "titles": ["마"]},
      {"id": 9, "actor": "mybot", "why": null, "started_at": "2026-12-28T23:50:00+09:00", "last_at": "2026-12-28T23:55:00+09:00",
       "reverted_at": null, "live": false, "can_revert": true, "items": 1, "made": 0, "links": 0, "titles": ["바"]}]}"#;

    /// 그 봇이 그날 마지막으로 쓴 묶음만, 새것부터. 되돌린 묶음만 칩과 흐림. 못 읽었거나 없으면 접기가 없다.
    #[test]
    fn fold_keeps_that_bot_and_day() {
        let html = set_fold(&v(SETS), &Value::str("mybot"), day()).unwrap();
        assert!(html.starts_with(r#"<details class="fold sets"><summary>묶음 2</summary>"#), "{html}");
        assert!(html.contains(r#"href="/sets/12""#) && html.contains(r#"href="/sets/11""#), "{html}");
        assert!(!html.contains("/sets/10") && !html.contains("/sets/9"), "다른 봇과 다른 날은 뺀다 {html}");
        assert!(html.find("/sets/12").unwrap() < html.find("/sets/11").unwrap(), "새것부터 {html}");
        assert!(html.contains("가 노트 | 나 할 일 | 다 일정") && html.contains("09:10 - 09:14 | 항목 3개 | 새로 1개 | 연결 2개"), "{html}");
        assert!(html.contains("주간 정리") && html.contains(r#"<span class="state">되돌림</span>"#), "왜가 제목, 되돌림 칩 {html}");
        assert_eq!(html.matches("state").count(), 1, "칩은 되돌린 묶음에만 {html}");
        assert!(html.contains(r#"<li data-move="set-11" class="dim">"#), "{html}");
        assert_eq!(set_fold(&Value::Null, &Value::str("mybot"), day()).unwrap(), "");
        assert_eq!(set_fold(&v(SETS), &Value::str("nobody"), day()).unwrap(), "");
    }

    /// 스무 개까지 보이고 나머지는 수만.
    #[test]
    fn fold_cuts_long_days() {
        let rows: Vec<String> = (1..=23)
            .map(|n| {
                format!(r#"{{"id": {n}, "actor": "b", "last_at": "2026-12-29T09:{n:02}:00+09:00", "started_at": "2026-12-29T09:{n:02}:00+09:00", "items": 1, "made": 0, "links": 0, "titles": ["t{n}"]}}"#)
            })
            .collect();
        let html = set_fold(&v(&format!(r#"{{"total": 23, "rows": [{}]}}"#, rows.join(","))), &Value::str("b"), day()).unwrap();
        assert_eq!(html.matches("<li ").count(), SET_ROWS, "{html}");
        assert!(html.contains("<summary>묶음 23</summary>") && html.contains("그 밖 3개"), "{html}");
    }

    /// 되돌릴 수 있으면 단추, 되돌렸으면 누가 언제, 7일이 지났으면 그 까닭. 남긴 칸은 지금 값과 묶음 앞 값.
    #[test]
    fn page_states() {
        let one = r#"{"id": 12, "actor": "mybot", "why": null, "source": "작업판 #12", "started_at": "2026-12-29T09:10:00+09:00",
          "last_at": "2026-12-29T09:14:00+09:00", "reverted_at": null, "reverted_by": null, "live": true, "can_revert": true, "kept": [],
          "items": [{"item_id": 7, "title": "가 노트", "kind": "note", "status": "active", "made": true, "fields": []},
                    {"item_id": 8, "title": "나 할 일", "kind": "task", "status": "done", "made": false, "fields": ["status", "day", "x_inner"]}],
          "links": [{"link_id": 3, "op": "add", "kind": "area", "label": "영역", "from": {"id": 7, "title": "가 노트"}, "to": {"id": 2, "title": "별"}}]}"#;
        let html = set_page(&v(one), day()).unwrap();
        assert!(html.contains(r#"<h1>가 노트 | 나 할 일</h1>"#), "왜가 없으면 바뀐 항목 제목 {html}");
        assert!(html.contains("mybot | 09:10 - 09:14 | 작업판 #12"), "{html}");
        assert!(html.contains(r#"<button type="button" class="bad" data-set="12">묶음 되돌리기</button>"#), "{html}");
        assert!(html.contains("봇이 아직 쓰는 중이에요"), "{html}");
        assert!(html.contains("바뀐 항목 <span class=\"c\">2</span>") && html.contains("상태, 날짜, 칸"), "모르는 칸은 칸 {html}");
        assert!(html.contains(r#"<li data-move="si-8" class="dim">"#), "끝난 항목은 흐리게 {html}");
        assert!(html.contains("가 노트 | 별") && html.contains("연결 더함 | 영역"), "{html}");
        assert!(!html.contains("되돌리지 않고 둔 것"), "{html}");
        assert!(html.contains(r#"href="/bots""#), "오늘 묶음은 오늘 화면으로 {html}");
        let done = one
            .replace(r#""reverted_at": null, "reverted_by": null"#, r#""reverted_at": "2026-12-29T10:00:00+09:00", "reverted_by": "user""#)
            .replace(r#""live": true, "can_revert": true"#, r#""live": false, "can_revert": false"#)
            .replace(
                r#""kept": []"#,
                r#""kept": [{"item_id": 8, "title": "나 할 일", "kind": "task", "field": "day", "now": "2026-12-30", "before": null}]"#,
            );
        let html = set_page(&v(&done), day()).unwrap();
        assert!(html.contains("되돌림 | 10:00 | user") && !html.contains("data-set"), "{html}");
        assert!(html.contains("되돌리지 않고 둔 것") && html.contains("날짜 | 지금: 2026-12-30 | 묶음 앞: 없음"), "{html}");
        let old = one
            .replace(r#""live": true, "can_revert": true"#, r#""live": false, "can_revert": false"#)
            .replace("2026-12-29T09", "2026-12-20T09");
        let html = set_page(&v(&old), day()).unwrap();
        assert!(html.contains("7일이 지나 되돌릴 수 없어요") && !html.contains("data-set"), "{html}");
        assert!(html.contains(r#"href="/bots?day=2026-12-20""#) && html.contains("mybot | 12/20 | 09:10 - 09:14"), "{html}");
    }
}
