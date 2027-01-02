//! 대시보드(오늘)의 「AI 작업」 카드. API `GET /rondo/board?fresh=1` 이 론도 작업실에서 읽어 둔 작업 목록(board.read.v1)을
//! 한 일에 한 줄씩 그린다. 차례는 나를 기다림, 하는 중, 끝남(최근 [`DONE_MOST`]개는 접어 둔다)이고 묶음 안은 바뀐 때가 새것부터다.
//! 줄 전체가 작업실의 그 일(끝난 일은 PR)로 가는 링크다. 승인은 작업실에서만 하고 여기에는 단추가 없다.
//! 칩은 예외에만 단다(나를 기다림). 받은 글자(제목, 상태, 저장소)는 글자로만 그린다.
//!
//! 같은 줄 모양으로 할 일 화면에 「AI가 끝낸 일」([`rondo_lines_card`], `GET /rondo/lines`, 최근 7일)을 붙이고, 봇이 한 일 화면에
//! 「오케스트레이터 연결」 켜고 끄기([`rondo_door`], `GET /rondo`, 동작 door)와 그 아래 접은 「오케스트레이터가 읽는 기억」(`GET /rondo/memories`)을 둔다.
//! 같은 모양의 「PM 연결」([`pm_door`], `GET /pm`, 동작 pm_door)과 대시보드의 「확정할 점검」 칩([`pm_chip`], `GET /pm/waiting`)도 여기서 그린다.

use super::*;

/// 「끝남」 접기에 보이는 줄 수(최근 것부터). 나머지는 수만 적는다.
pub const DONE_MOST: usize = 5;
/// 다른 묶음 하나에 보이는 줄 수.
const LIST: usize = 30;
/// 론도 일의 단계 수(board.read.v1 의 step 1~7).
const STEPS: i64 = 7;
/// 「오케스트레이터가 읽는 기억」 접기에 보이는 줄 수(새것부터). 나머지는 수만 적는다.
const MEMS: usize = 50;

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
            (503, _) => "맥이 폴더 접근을 막아 작업실이 읽지 못해요".to_owned(),
            (_, "bad_data" | "bad_json" | "too_large") => "작업실이 보낸 값의 형식이 달라 불러오지 못했어요".to_owned(),
            (n, _) if n > 0 => format!("작업실에 연결할 수 없어요(상태 {n})"),
            _ => "작업실에 연결할 수 없어요".to_owned(),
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
        let o = Opt { href: Some(DOOR_HREF), link: Some("켜기 >"), ..Opt::default() };
        return Ok(card_opt("rondo", "AI 작업", "", r#"<p class="m">오케스트레이터 연결이 꺼져 있어요</p>"#, o));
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
        let tail = if more > 0 { format!(r#"<p class="m">나머지 {more}개는 작업실에 있어요</p>"#) } else { String::new() };
        body += &format!(r#"<details id="rondo-done"><summary>완료 {}</summary>{}{tail}</details>"#, done.len(), lrows(&ended));
    }
    Ok(card_opt("rondo", "AI 작업", live.len(), &body, o))
}

/// 봇이 한 일 화면의 「오케스트레이터 연결」 카드 자리.
pub const DOOR_HREF: &str = "/bots#rondo-door";

/// 할 일 화면의 「AI가 끝낸 일」. `v` 는 `/rondo/lines?limit=20&fresh=1` 이다. 못 읽었거나(null) 연결이 꺼졌거나 줄이 없으면
/// 카드가 없다. 줄은 대시보드의 끝난 일과 같다(저장소, 끝난 때, PR 번호, PR 로 가는 링크). 다 끝난 일이라 흐리게 두지 않는다.
pub fn rondo_lines_card(v: &Value, today: Date) -> R<String> {
    if !truthy(v) || !matches!(get(v, "on")?, Value::Bool(true)) {
        return Ok(String::new());
    }
    let mut rows = Vec::new();
    for l in items(get(v, "lines")?).unwrap_or(&[]) {
        rows.push(LRow { dim: false, ..job_row(l, true, today)? });
    }
    if rows.is_empty() {
        return Ok(String::new());
    }
    let total = usize::try_from(int_get(v, "total", 0)?).unwrap_or(0).max(rows.len());
    let more = total - rows.len();
    let tail = if more > 0 { format!(r#"<p class="m">외 {more}개</p>"#) } else { String::new() };
    Ok(card_opt("rondo", "AI가 끝낸 일", total, &(lrows(&rows) + &tail), Opt { anchor: "rondo-lines", ..Opt::default() }))
}

/// 봇이 한 일 화면의 「오케스트레이터 연결」. `st` 는 `GET /rondo`(못 읽었으면 null, 카드가 없다). 줄 하나에 지금 상태, 마지막으로 읽은 때,
/// 오른쪽 끝 켜고 끄기 단추(공용 부품 `button.sw`)가 있다. 론도 토큰이 없으면 켜도 읽지 못하니 칩을 단다.
/// `mems` 는 `GET /rondo/memories`(론도 토큰의 `/memories` 와 같은 목록, 꺼져 있어도 무엇이 갈지 보인다)이고 기억이 있으면
/// 줄 아래 접기([`rondo_mems`])에 수와 목록을 둔다. 못 읽었거나 없으면 접기 없이 줄에 수만 적는다.
pub fn rondo_door(st: &Value, mems: &Value, today: Date) -> R<String> {
    if !truthy(st) {
        return Ok(String::new());
    }
    let fold = rondo_mems(mems)?;
    let mut meta = Vec::new();
    if fold.is_empty() {
        meta.push(format!("오케스트레이터가 읽는 기억 {}개", int_get(st, "marked", 0)?));
    }
    meta.extend(when(get(st, "last_read")?, today).map(|t| format!("마지막으로 읽음 {t}")));
    door_card(st, "rondo", "오케스트레이터 연결", &meta, &fold)
}

/// 대시보드 맨 위 줄의 「확정할 점검 N」. `v` 는 `GET /pm/waiting`. 누르면 PM 의 점검 목록으로 간다(PM 화면 주소가 설정에 없으면 글자만).
/// 없거나 못 읽었으면 칩이 없다. 못 읽은 것은 봇이 한 일의 「PM 연결」([`pm_door`])에 적힌다.
pub fn pm_chip(v: &Value) -> R<String> {
    if !truthy(v) || !truthy(get(v, "count")?) {
        return Ok(String::new());
    }
    let text = format!("확정할 점검 {}", str_of(get(v, "count")?));
    Ok(match link(get(v, "room")?) {
        Some(room) => format!(r#"<a class="pill warn" href="{}/check" rel="noreferrer">{text}</a>"#, e(&room)),
        None => format!(r#"<span class="pill warn">{text}</span>"#),
    })
}

/// 프로젝트 화면의 「PM에서 열기」. `v` 는 `GET /pm/waiting`. PM 에 연결했는지는 PM 만 알아서 누구에게나 같은 글이고, 연결하는 단추는
/// PM 의 그 프로젝트 화면에 있다. 연결이 꺼졌거나 PM 화면 주소가 설정에 없으면 없다.
pub(super) fn pm_open(v: &Value, id: &str) -> R<String> {
    if !truthy(v) || !truthy(get(v, "on")?) {
        return Ok(String::new());
    }
    Ok(link(get(v, "room")?).map_or_else(String::new, |room| {
        format!(r#"<a class="go" href="{}/project/{}" rel="noreferrer">{}</a>"#, e(&room), e(id), go_label("PM에서 열기 >"))
    }))
}

/// 봇이 한 일 화면의 「PM 연결」. `st` 는 `GET /pm`(못 읽었으면 null, 카드가 없다). 모양은 [`rondo_door`] 와 같고 PM 에 연결할 수 있는
/// 프로젝트 수와 PM 토큰을 마지막으로 쓴 때를 적는다.
/// `waiting` 은 `GET /pm/waiting`. 켜졌는데 점검 수를 못 읽었으면 그렇게 적는다.
pub fn pm_door(st: &Value, waiting: &Value, today: Date) -> R<String> {
    if !truthy(st) {
        return Ok(String::new());
    }
    let mut meta = vec![format!("연결할 수 있는 프로젝트 {}개", int_get(st, "projects", 0)?)];
    let used = items(get(st, "tokens")?)?.iter().filter_map(|t| match get(t, "last_used_at") {
        Ok(Value::Str(s)) => date::here_of(s).map(|at| (at, s)),
        _ => None,
    });
    let last = used.max_by_key(|(at, _)| (at.date, at.hm())).map(|(_, s)| Value::str(s));
    meta.extend(last.and_then(|s| when(&s, today)).map(|t| format!("마지막으로 읽음 {t}")));
    if truthy(waiting) && truthy(get(waiting, "error")?) {
        meta.push("PM에서 점검 수를 읽지 못했어요".to_owned());
    }
    door_card(st, "pm", "PM 연결", &meta, "")
}

/// 바깥 연결 카드 하나. 줄에 지금 상태, `meta`, 켜고 끄기 단추가 있고 그 아래 `fold` 를 붙인다.
fn door_card(st: &Value, name: &str, title: &str, meta: &[String], fold: &str) -> R<String> {
    let on = matches!(get(st, "on")?, Value::Bool(true));
    let no_token = items(get(st, "tokens")?).is_ok_and(<[Value]>::is_empty);
    let chip = if no_token { state_chip("토큰 없음") } else { String::new() };
    // 아래 줄은 비어도 둔다. 켜고 끄기가 실패하면 edit.js 가 그 자리에 적는다
    let body = format!(
        r#"<ul class="lrows"><li><div class="lr"><span class="lt">{}{}</span><small>{}</small>{}</div></li></ul>{fold}"#,
        if on { "켜짐" } else { "꺼짐" },
        if chip.is_empty() { chip } else { format!(" {chip}") },
        e(&meta.join(" | ")),
        switch(name, title, on)
    );
    Ok(card_opt(name, title, "", &body, Opt { anchor: &format!("{name}-door"), ..Opt::default() }))
}

/// 「오케스트레이터가 읽는 기억」 접기. `m` 은 `GET /rondo/memories`(`{total, items: [{id, title, tags}]}`, 새것부터)이다.
/// 줄은 그 기억으로 가는 링크이고 아래 줄에 태그(늘 붙는 론도, 지식은 빼고 셋까지)가 있다. 못 읽었거나(null) 기억이 없으면 빈 글이다.
fn rondo_mems(m: &Value) -> R<String> {
    if !truthy(m) {
        return Ok(String::new());
    }
    let all = items(get(m, "items")?).unwrap_or(&[]);
    let mut rows = Vec::new();
    for x in all.iter().take(MEMS) {
        let id = match get(x, "id")? {
            Value::Int(n) => n.clone(),
            _ => continue,
        };
        let tags: Vec<&str> = items(get(x, "tags")?)
            .unwrap_or(&[])
            .iter()
            .filter_map(|t| match t {
                Value::Str(t) if t != "론도" && t != "지식" && !t.trim().is_empty() => Some(t.as_str()),
                _ => None,
            })
            .take(3)
            .collect();
        rows.push(LRow {
            key: format!("mem:{id}"),
            href: Some(format!("/item/{id}")),
            title: text(x, "title")?.unwrap_or("제목 없음").to_owned(),
            chip: String::new(),
            meta: if tags.is_empty() { Vec::new() } else { vec![tags.join(", ")] },
            dim: false,
        });
    }
    if rows.is_empty() {
        return Ok(String::new());
    }
    let total = usize::try_from(int_get(m, "total", 0)?).unwrap_or(0).max(all.len()).max(rows.len());
    let more = total - rows.len();
    let tail = if more > 0 { format!(r#"<p class="m">외 {more}개</p>"#) } else { String::new() };
    Ok(format!(r#"<details id="rondo-mems"><summary>오케스트레이터가 읽는 기억 {total}</summary>{}{tail}</details>"#, lrows(&rows)))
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
        assert!(off.contains("오케스트레이터 연결이 꺼져 있어요") && !off.contains("lrows"), "{off}");
        assert!(off.contains(r#"href="/bots#rondo-door""#) && off.contains("켜기"), "꺼졌으면 켜는 자리로 간다 {off}");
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
        assert!(at("고를 일") < at("새 일") && at("새 일") < at("옛 일") && at("옛 일") < at("완료 2"), "{html}");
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
        assert!(html.contains("맥이 폴더 접근을 막아 작업실이 읽지 못해요. 아래는 09:30에 읽은 목록이에요"), "{html}");
        assert!(html.contains("&lt;b&gt;굵게&lt;/b&gt;") && !html.contains("<b>굵게"), "{html}");
        assert!(!html.contains(r#"class="more""#), "작업실 주소가 없으면 더보기가 없다 {html}");
        let none = rondo_card(&board(r#"{"on": true, "ready": true, "read_at": null, "reading": false, "answer": null}"#), day()).unwrap();
        assert!(none.contains("아직 작업 목록을 읽지 못했어요") && !none.contains("AI가 하는 일이 없어요"), "{none}");
        let empty =
            rondo_card(&board(r#"{"on": true, "ready": true, "read_at": "2026-12-29T00:30:00Z", "answer": {"jobs": []}}"#), day()).unwrap();
        assert!(empty.contains("AI가 하는 일이 없어요"), "{empty}");
    }

    /// 할 일 화면의 끝난 일: 연결이 꺼졌거나 줄이 없으면 카드가 없다. 줄은 PR 로 가고, 흐리지 않고, 수는 자르기 전 수다.
    #[test]
    fn lines_card() {
        assert_eq!(rondo_lines_card(&Value::Null, day()).unwrap(), "");
        assert_eq!(rondo_lines_card(&board(r#"{"on": false, "total": 0, "lines": []}"#), day()).unwrap(), "");
        assert_eq!(rondo_lines_card(&board(r#"{"on": true, "total": 0, "lines": []}"#), day()).unwrap(), "");
        let got = rondo_lines_card(
            &board(
                r#"{"on": true, "total": 23, "lines": [
                {"job": "j9", "title": "노트 목록 최근 수정순", "repo": "engram", "pr": "https://github.com/example/garden/pull/41", "url": "https://room.example/#j9", "at": "2026-12-29T00:10:00Z"},
                {"job": "j8", "title": "<b>봇</b> 묶음", "repo": "engram", "pr": null, "url": "https://room.example/#j8", "at": "2026-12-27T01:00:00Z"}]}"#,
            ),
            day(),
        )
        .unwrap();
        assert!(got.contains("AI가 끝낸 일") && got.contains(r#"<span class="c">23</span>"#), "{got}");
        assert!(got.contains(r#"href="https://github.com/example/garden/pull/41""#) && got.contains("engram | 09:10 | PR 41"), "{got}");
        assert!(got.contains(r#"href="https://room.example/#j8""#) && got.contains("engram | 12/27"), "PR 없으면 작업실로 {got}");
        assert!(got.contains("&lt;b&gt;봇&lt;/b&gt;") && !got.contains("<b>봇"), "받은 글자는 글자로 {got}");
        assert!(!got.contains("class=\"dim\"") && got.contains("외 21개"), "{got}");
    }

    /// PM 연결 카드: 못 읽었으면 없다. 연결할 수 있는 프로젝트 수와 토큰 가운데 마지막으로 쓴 때를 적고, 토큰이 없으면 칩을 단다.
    #[test]
    fn pm_door_card() {
        assert_eq!(pm_door(&Value::Null, &Value::Null, day()).unwrap(), "");
        let on = pm_door(
            &board(
                r#"{"on": true, "projects": 9, "tokens": [{"id": 3, "last_used_at": "2026-12-29T01:05:00Z"}, {"id": 4, "last_used_at": null}]}"#,
            ),
            &board(r#"{"on": true, "ready": true, "count": 2, "error": null, "room": null}"#),
            day(),
        )
        .unwrap();
        assert!(!on.contains("읽지 못했어요"), "{on}");
        assert!(on.contains(r#"id="pm-door""#) && on.contains(r#"aria-checked="true" aria-label="PM 연결" data-door="pm""#), "{on}");
        assert!(on.contains("연결할 수 있는 프로젝트 9개 | 마지막으로 읽음 10:05") && !on.contains("토큰 없음"), "{on}");
        let off = pm_door(&board(r#"{"on": false, "projects": 0, "tokens": []}"#), &Value::Null, day()).unwrap();
        assert!(off.contains(">꺼짐") && off.contains("토큰 없음") && !off.contains("마지막으로"), "{off}");
        let st = board(r#"{"on": true, "projects": 9, "tokens": [{"id": 3, "last_used_at": null}]}"#);
        let lost = pm_door(&st, &board(r#"{"on": true, "ready": true, "count": null, "error": "connect", "room": null}"#), day()).unwrap();
        assert!(lost.contains("연결할 수 있는 프로젝트 9개 | PM에서 점검 수를 읽지 못했어요"), "{lost}");
    }

    /// 확정할 점검 칩: 0이거나 못 읽었으면 없다. 주소가 https 일 때만 링크다.
    #[test]
    fn pm_chip_counts_waiting_checks() {
        let chip = |count: &str, room: &str| {
            pm_chip(&board(&format!(r#"{{"on": true, "ready": true, "count": {count}, "error": null, "room": {room}}}"#))).unwrap()
        };
        assert_eq!(pm_chip(&Value::Null).unwrap(), "");
        assert_eq!((chip("0", "null"), chip("null", "null")), (String::new(), String::new()));
        assert_eq!(
            chip("3", r#""https://room.example:8620""#),
            r#"<a class="pill warn" href="https://room.example:8620/check" rel="noreferrer">확정할 점검 3</a>"#
        );
        assert_eq!(chip("3", "null"), r#"<span class="pill warn">확정할 점검 3</span>"#);
        assert!(!chip("3", r#""javascript:alert(1)//""#).contains("href"));
    }

    /// 「PM에서 열기」: 연결이 켜졌고 주소가 https 일 때만 있다. 기다리는 점검이 없거나 수를 못 읽었어도 있다.
    #[test]
    fn pm_open_needs_the_door_and_a_room() {
        let open = |on: bool, count: &str, room: &str| {
            pm_open(&board(&format!(r#"{{"on": {on}, "ready": true, "count": {count}, "error": null, "room": {room}}}"#)), "12").unwrap()
        };
        let want = r#"<a class="go" href="https://room.example:8620/project/12" rel="noreferrer">PM에서 열기"#;
        for count in ["0", "3", "null"] {
            assert!(open(true, count, r#""https://room.example:8620""#).starts_with(want), "{count}");
        }
        assert_eq!(pm_open(&Value::Null, "12").unwrap(), "");
        assert_eq!(open(false, "null", r#""https://room.example:8620""#), "");
        assert_eq!(open(true, "0", "null"), "");
        assert_eq!(open(true, "0", r#""javascript:alert(1)//""#), "");
    }

    /// 론도 연결 카드: 못 읽었으면 없다. 켜짐과 꺼짐은 단추의 aria-checked 이고, 토큰이 없으면 칩, 기억 수와 마지막으로 읽은 때를 한 줄로.
    /// 기억 목록을 못 읽었으면(null) 접기 없이 줄에 수만 있다.
    #[test]
    fn door_card() {
        assert_eq!(rondo_door(&Value::Null, &Value::Null, day()).unwrap(), "");
        let on = rondo_door(
            &board(r#"{"on": true, "marked": 12, "tokens": [{"id": 3, "actor": "rondo"}], "last_read": "2026-12-29T01:05:00Z"}"#),
            &Value::Null,
            day(),
        )
        .unwrap();
        assert!(on.contains(r#"id="rondo-door""#) && on.contains(">켜짐<") && on.contains(r#"role="switch" aria-checked="true""#), "{on}");
        assert!(on.contains("오케스트레이터가 읽는 기억 12개 | 마지막으로 읽음 10:05") && !on.contains("토큰 없음"), "{on}");
        assert!(!on.contains("rondo-mems"), "{on}");
        let off = rondo_door(&board(r#"{"on": false, "marked": 0, "tokens": [], "last_read": null}"#), &Value::Null, day()).unwrap();
        assert!(off.contains(">꺼짐") && off.contains(r#"aria-checked="false""#) && off.contains("토큰 없음"), "{off}");
        assert!(off.contains(r#"data-door="rondo""#) && !off.contains("마지막으로 읽음"), "{off}");
        let none = rondo_door(
            &board(r#"{"on": false, "marked": 0, "tokens": [], "last_read": null}"#),
            &board(r#"{"total": 0, "items": []}"#),
            day(),
        )
        .unwrap();
        assert!(none.contains("오케스트레이터가 읽는 기억 0개") && !none.contains("<details"), "기억이 없으면 접기 없이 수만 {none}");
    }

    /// 론도가 읽는 기억: 줄 아래 접기에 수와 목록. 줄은 그 기억으로 가고, 태그는 론도·지식을 빼고 셋까지, 받은 글자는 글자로만.
    /// 꺼져 있어도 무엇이 갈지 보인다. 접기가 있으면 줄에 수를 다시 적지 않는다. 줄이 넘으면 나머지는 수만.
    #[test]
    fn door_memories() {
        let st = board(r#"{"on": false, "marked": 3, "tokens": [{"id": 3, "actor": "rondo"}], "last_read": null}"#);
        let mems = board(
            r#"{"total": 3, "items": [
              {"id": 41, "title": "<b>배포</b>는 맥에서만", "tags": ["지식", "론도", "운영", "맥", "배포", "다섯째"]},
              {"id": 40, "title": "", "tags": ["론도", "지식"]},
              {"id": 7, "title": "커밋은 noreply 로", "tags": ["론도", "지식", "깃"]}]}"#,
        );
        let html = rondo_door(&st, &mems, day()).unwrap();
        assert!(html.contains(r#"<details id="rondo-mems"><summary>오케스트레이터가 읽는 기억 3</summary>"#), "{html}");
        assert!(!html.contains("오케스트레이터가 읽는 기억 3개"), "접기가 있으면 줄에 수를 다시 적지 않는다 {html}");
        assert!(html.contains(">꺼짐<") && html.contains("<small></small>"), "아래 줄 자리는 남긴다(실패 글 자리) {html}");
        let at = |s: &str| html.find(s).unwrap_or_else(|| panic!("{s} 없음: {html}"));
        assert!(at("rondo-door") < at("rondo-mems") && at("/item/41") < at("/item/40") && at("/item/40") < at("/item/7"), "{html}");
        assert!(html.contains(r#"data-move="mem:41""#) && html.contains(r#"<a class="lr" href="/item/41""#), "{html}");
        assert!(html.contains("&lt;b&gt;배포&lt;/b&gt;는 맥에서만") && !html.contains("<b>배포"), "{html}");
        assert!(html.contains("<small>운영, 맥, 배포</small>") && !html.contains("다섯째"), "{html}");
        assert!(html.contains("제목 없음") && html.contains("<small>깃</small>"), "{html}");
        assert!(!html.contains("나머지"), "{html}");

        let many: Vec<String> =
            (1..=55).rev().map(|n| format!(r#"{{"id": {n}, "title": "기억 {n}", "tags": ["론도", "지식"]}}"#)).collect();
        let many = board(&format!(r#"{{"total": 55, "items": [{}]}}"#, many.join(",")));
        let html = rondo_door(&st, &many, day()).unwrap();
        assert_eq!(html.matches(r#"data-move="mem:"#).count(), MEMS, "{html}");
        assert!(
            html.contains("오케스트레이터가 읽는 기억 55</summary>") && html.contains("외 5개") && !html.contains("/item/5\""),
            "{html}"
        );
    }
}
