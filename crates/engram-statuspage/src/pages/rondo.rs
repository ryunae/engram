//! 대시보드(오늘)의 「AI 작업」 카드. API `GET /rondo/board?fresh=1` 이 론도 작업실에서 읽어 둔 작업 목록(board.read.v1)을
//! 한 일에 한 줄씩 그린다. 차례는 나를 기다림, 하는 중, 끝남(최근 [`DONE_MOST`]개는 접어 둔다)이고 묶음 안은 바뀐 때가 새것부터다.
//! 줄 전체가 작업실의 그 일(끝난 일은 PR)로 가는 링크다. 승인은 작업실에서만 하고 여기에는 단추가 없다.
//! 칩은 예외에만 단다(나를 기다림). 받은 글자(제목, 상태, 저장소)는 글자로만 그린다.

use super::*;

/// 「끝남」 접기에 보이는 줄 수(최근 것부터). 나머지는 수만 적는다.
pub const DONE_MOST: usize = 5;
/// 다른 묶음 하나에 보이는 줄 수.
const LIST: usize = 30;
/// 론도 일의 단계 수(board.read.v1 의 step 1~7).
const STEPS: i64 = 7;

/// 받은 주소를 링크로 쓸 수 있는가. API 가 작업실 주소 안의 것만, PR 은 GitHub 모양만 남기지만 여기서도 https 만 쓴다.
fn link(v: &Value) -> Option<String> {
    let Value::Str(u) = v else { return None };
    (u.starts_with("https://") && u.len() <= 300 && !u.chars().any(|c| c.is_whitespace() || c.is_control())).then(|| u.clone())
}

/// PR 주소 끝의 번호(`…/pull/32` 의 `32`).
fn pr_number(url: &str) -> Option<&str> {
    let n = url.rsplit_once("/pull/")?.1;
    (!n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())).then_some(n)
}

/// 비지 않은 글 칸.
fn text<'a>(v: &'a Value, k: &str) -> R<Option<&'a str>> {
    Ok(match get(v, k)? {
        Value::Str(s) if !s.trim().is_empty() => Some(s.trim()),
        _ => None,
    })
}

fn title_of(j: &Value) -> R<String> {
    Ok(text(j, "title")?.unwrap_or("제목 없음").to_owned())
}

/// 바뀐 때. 오늘이면 시각, 아니면 월/일.
fn when(v: &Value, today: Date) -> Option<String> {
    let Value::Str(s) = v else { return None };
    let t = date::here_of(s)?;
    Some(if t.date == today { t.hm() } else { md_day(t.date) })
}

/// 묶음 하나: 바뀐 때가 새것부터, 같으면 제목 차례.
fn group<'a>(jobs: &'a [Value], name: &str) -> R<Vec<&'a Value>> {
    let mut g = Vec::new();
    for j in jobs {
        if is(get(j, "group")?, name) {
            let at = match get(j, "at")? {
                Value::Str(s) => date::parse_stamp(s).map(|t| t.0),
                _ => None,
            };
            g.push((Reverse(at), title_of(j)?, j));
        }
    }
    g.sort_by(|a, b| (&a.0, &a.1).cmp(&(&b.0, &b.1)));
    Ok(g.into_iter().map(|x| x.2).collect())
}

/// 일 한 줄. 하는 일은 저장소, 단계, 상태 글. 끝난 일은 저장소, 끝난 때, PR 번호이고 PR 이 있으면 PR 로 간다.
fn job_row(j: &Value, done: bool, today: Date) -> R<LRow> {
    let mut meta = Vec::new();
    if let Some(repo) = text(j, "repo")? {
        meta.push(repo.to_owned());
    }
    let pr = link(get(j, "pr")?);
    if done {
        meta.extend(when(get(j, "at")?, today));
        if let Some(n) = pr.as_deref().and_then(pr_number) {
            meta.push(format!("PR {n}"));
        }
    } else {
        if let Value::Int(n) = get(j, "step")?
            && let Ok(n) = n.parse::<i64>()
        {
            meta.push(format!("{n}/{STEPS}단계"));
        }
        if let Some(st) = text(j, "state")? {
            meta.push(st.to_owned());
        }
    }
    let url = link(get(j, "url")?);
    let key = match text(j, "job")? {
        Some(job) => format!("rondo:{job}"),
        None => format!("rondo:{}", title_of(j)?),
    };
    Ok(LRow {
        key,
        href: if done { pr.or(url) } else { url },
        title: title_of(j)?,
        chip: if is(get(j, "group")?, "me") { state_chip("나를 기다림") } else { String::new() },
        meta,
        dim: done,
    })
}

/// 못 읽음, 아직 못 읽음, 설정에 주소 없음 한 줄. 마지막으로 읽은 목록이 있으면 그 때를 붙인다.
fn board_note(b: &Value, today: Date) -> R<Option<String>> {
    let read_at = when(get(b, "read_at")?, today);
    let reading = matches!(get(b, "reading")?, Value::Bool(true));
    if let Some(err) = text(b, "error")?
        && !reading
    {
        let status = match get(b, "status")? {
            Value::Int(n) => n.parse::<i64>().unwrap_or(0),
            _ => 0,
        };
        let why = match (status, err) {
            (503, _) => "맥이 폴더를 막아 작업실이 읽지 못해요".to_owned(),
            (_, "bad_data" | "bad_json" | "too_large") => "작업실 답이 약속과 달라 받지 않았어요".to_owned(),
            (n, _) if n > 0 => format!("작업실에 닿지 않아요(상태 {n})"),
            _ => "작업실에 닿지 않아요".to_owned(),
        };
        return Ok(Some(match read_at {
            Some(at) => format!("{why}. 아래는 {at}에 읽은 목록이에요"),
            None => why,
        }));
    }
    if !matches!(get(b, "ready")?, Value::Bool(true)) {
        return Ok(Some("설정 파일에 작업실 주소([rondo] board)가 없어 작업 목록을 읽지 않아요".to_owned()));
    }
    Ok(match (read_at, reading) {
        (Some(_), _) => None,
        (None, true) => Some("작업 목록을 읽는 중이에요".to_owned()),
        (None, false) => Some("아직 작업 목록을 읽지 못했어요".to_owned()),
    })
}

/// `b` 는 `/rondo/board?fresh=1`(못 읽었으면 null, 카드가 없다). 스위치가 꺼졌으면 한 줄만 있다.
pub fn rondo_card(b: &Value, today: Date) -> R<String> {
    if !truthy(b) {
        return Ok(String::new());
    }
    let room = link(get(b, "room")?);
    let o = Opt { href: room.as_deref(), link: Some("작업실 >"), ..Opt::default() };
    if !matches!(get(b, "on")?, Value::Bool(true)) {
        return Ok(card_opt("rondo", "AI 작업", "", r#"<p class="m">론도 연결이 꺼져 있어요</p>"#, Opt::default()));
    }
    let note = board_note(b, today)?.map_or(String::new(), |n| format!(r#"<p class="m" role="status">{}</p>"#, e(&n)));
    let jobs = match get(b, "answer")? {
        Value::Null => &[][..],
        a => items(get(a, "jobs")?).unwrap_or(&[]),
    };
    let mut live = Vec::new();
    for j in group(jobs, "me")?.into_iter().chain(group(jobs, "on")?).take(LIST) {
        live.push(job_row(j, false, today)?);
    }
    let done = group(jobs, "done")?;
    let mut ended = Vec::new();
    for j in done.iter().take(DONE_MOST) {
        ended.push(job_row(j, true, today)?);
    }
    let mut body = note;
    if live.is_empty() && ended.is_empty() {
        if get(b, "answer")? != &Value::Null {
            body += r#"<p class="m">AI가 하는 일이 없어요</p>"#;
        }
    } else if live.is_empty() {
        body += r#"<p class="m">하는 일이 없어요</p>"#;
    } else {
        body += &lrows(&live);
    }
    if !ended.is_empty() {
        let more = done.len().saturating_sub(ended.len());
        let tail = if more > 0 { format!(r#"<p class="m">그 밖 {more}개는 작업실에 있어요</p>"#) } else { String::new() };
        body += &format!(r#"<details id="rondo-done"><summary>끝남 {}</summary>{}{tail}</details>"#, done.len(), lrows(&ended));
    }
    Ok(card_opt("rondo", "AI 작업", live.len(), &body, o))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn board(raw: &str) -> Value {
        json::loads(raw).unwrap()
    }

    fn day() -> Date {
        Date::of("2026-12-29").unwrap()
    }

    #[test]
    fn pull_numbers_and_links() {
        assert_eq!(pr_number("https://github.com/example/garden/pull/32"), Some("32"));
        assert_eq!(pr_number("https://github.com/example/garden/pull/3x"), None);
        assert_eq!(link(&Value::str("https://room.example:8611/#job-1")).as_deref(), Some("https://room.example:8611/#job-1"));
        assert_eq!(link(&Value::str("http://room.example/#job-1")), None);
        assert_eq!(link(&Value::str("javascript:alert(1)")), None);
        assert_eq!(link(&Value::str("https://room.example/ x")), None);
    }

    /// 못 읽었으면(옛 API, 모듈 꺼짐) 카드가 없다. 스위치가 꺼졌으면 한 줄만.
    #[test]
    fn missing_or_off() {
        assert_eq!(rondo_card(&Value::Null, day()).unwrap(), "");
        let off = rondo_card(&board(r#"{"on": false, "ready": true, "answer": null}"#), day()).unwrap();
        assert!(off.contains("론도 연결이 꺼져 있어요") && !off.contains("lrows"), "{off}");
    }

    /// 나를 기다림이 먼저, 그다음 하는 중(묶음 안은 새것부터), 끝남은 접기 안에 최근 다섯. 칩은 나를 기다림에만.
    #[test]
    fn order_and_chips() {
        let raw = r#"{"on": true, "ready": true, "room": "https://room.example", "read_at": "2026-12-29T09:00:00Z", "reading": false,
          "answer": {"jobs": [
            {"group": "on", "title": "옛 일", "repo": "garden/a", "at": "2026-12-29T01:00:00Z", "step": 3, "state": "시험 중", "url": "https://room.example/#a", "job": "a"},
            {"group": "me", "title": "고를 일", "repo": "garden/b", "at": "2026-12-28T01:00:00Z", "url": "https://room.example/#b", "job": "b"},
            {"group": "on", "title": "새 일", "at": "2026-12-29T02:00:00Z", "job": "c"},
            {"group": "done", "title": "끝낸 일", "repo": "garden/d", "at": "2026-12-29T03:00:00Z", "pr": "https://github.com/example/garden/pull/7", "url": "https://room.example/#d", "job": "d"},
            {"group": "done", "title": "", "at": "2026-12-27T03:00:00Z"}
          ]}}"#;
        let html = rondo_card(&board(raw), day()).unwrap();
        let at = |s: &str| html.find(s).unwrap_or_else(|| panic!("{s} 없음: {html}"));
        assert!(at("고를 일") < at("새 일") && at("새 일") < at("옛 일") && at("옛 일") < at("끝남 2"), "{html}");
        assert_eq!(html.matches("나를 기다림").count(), 1, "칩은 나를 기다림 줄에만 {html}");
        assert!(html.contains(r#"<span class="c">3</span>"#), "하는 일 수 {html}");
        assert!(html.contains("garden/a | 3/7단계 | 시험 중"), "{html}");
        assert!(html.contains(r#"href="https://github.com/example/garden/pull/7""#), "끝난 일은 PR 로 {html}");
        assert!(html.contains("garden/d | 12:00 | PR 7"), "끝난 때는 보는 기기 시각 {html}");
        assert!(html.contains("제목 없음"), "{html}");
        assert!(html.contains(r#"data-move="rondo:a""#) && html.contains(r#"class="more" href="https://room.example""#), "{html}");
        assert!(!html.contains(r#"role="status""#), "읽었으면 알림 줄이 없다 {html}");
    }

    /// 못 읽으면 까닭과 마지막으로 읽은 때. 받은 글자는 글자로만.
    #[test]
    fn failed_read_keeps_last_list() {
        let raw = r#"{"on": true, "ready": true, "read_at": "2026-12-29T00:30:00Z", "reading": false, "error": "unreachable", "status": 503,
          "answer": {"jobs": [{"group": "on", "title": "<b>굵게</b>", "at": "2026-12-29T00:00:00Z"}]}}"#;
        let html = rondo_card(&board(raw), day()).unwrap();
        assert!(html.contains("맥이 폴더를 막아 작업실이 읽지 못해요. 아래는 09:30에 읽은 목록이에요"), "{html}");
        assert!(html.contains("&lt;b&gt;굵게&lt;/b&gt;") && !html.contains("<b>굵게"), "{html}");
        assert!(!html.contains(r#"class="more""#), "작업실 주소가 없으면 더보기가 없다 {html}");
        let none = rondo_card(&board(r#"{"on": true, "ready": true, "read_at": null, "reading": false, "answer": null}"#), day()).unwrap();
        assert!(none.contains("아직 작업 목록을 읽지 못했어요") && !none.contains("AI가 하는 일이 없어요"), "{none}");
        let empty =
            rondo_card(&board(r#"{"on": true, "ready": true, "read_at": "2026-12-29T00:30:00Z", "answer": {"jobs": []}}"#), day()).unwrap();
        assert!(empty.contains("AI가 하는 일이 없어요"), "{empty}");
    }
}
