//! 시스템 화면과 지워진 항목.

use super::*;

pub fn restore_text(s: &Value) -> R<String> {
    let rc = at(s, "restore_check")?;
    if truthy(at(s, "restore_running")?) {
        return Ok("실행 중...(1분쯤 걸려요, 새로고침)".to_owned());
    }
    if !truthy(rc) {
        return Ok("아직 안 함".to_owned());
    }
    let when = short_time(get(rc, "finished_at_kst")?)?;
    if truthy(get(rc, "ok")?) {
        return Ok(format!("{when} 통과"));
    }
    let step = get(rc, "failed_step")?;
    Ok(format!("{when} 실패({})", if truthy(step) { str_of(step) } else { "비교 불일치".to_owned() }))
}

/// 지난 7일 화면별 연 횟수 위 10개. 기록이 없으면 그리지 않는다.
fn pages_section(t: &Value) -> R<String> {
    let rows = items_or_empty(get(t, "pages")?)?;
    let Some(most) = rows.first().map(|r| int_get(r, "opens", 0)).transpose()? else { return Ok(String::new()) };
    let mut body = String::new();
    for r in rows {
        let n = int_get(r, "opens", 0)?;
        body += &format!(r#"<tr><td>{}</td><td>{n}</td><td class="g">{}</td></tr>"#, e(&str_of(at(r, "page")?)), bar(n, most));
    }
    Ok(format!(
        r#"<h2>지난 7일 많이 연 화면</h2><div class="scroll"><table><tr><th>화면</th><th>여는 횟수</th><th class="g"></th></tr>{body}</table></div>"#
    ))
}

fn opens_section(t: &Value) -> R<String> {
    let pages = pages_section(t)?;
    let days = at(t, "days")?;
    if !truthy(days) {
        return Ok(format!(r#"{pages}<h2>접속한 날</h2><p class="m">아직 집계된 기록이 없어요</p>"#));
    }
    let days = items(days)?;
    let since = at(t, "since")?;
    let first = days.first().ok_or_else(|| crash("IndexError: days"))?;
    let span = day_at(first, "day")?.since(Date::of(s_of(since)?)?) + 1;
    let mut rows = String::new();
    let most = days.iter().map(|d| int_get(d, "all", 0)).collect::<R<Vec<_>>>()?.into_iter().max().unwrap_or(0);
    for d in days {
        let day = at(d, "day")?;
        rows += &format!(
            r#"<tr><td>{} ({})</td><td>{}</td><td class="g">{}</td><td>{}</td><td>{}</td><td>{}</td></tr>"#,
            cli::md(day)?,
            weekday(s_of(day)?)?,
            str_of(at(d, "all")?),
            bar(int_get(d, "all", 0)?, most),
            str_of(at(d, "local")?),
            str_of(at(d, "tailnet")?),
            e(&joined(at(d, "marks")?, " | ")?)
        );
    }
    Ok(format!(
        r#"{pages}<h2>접속한 날</h2><p>{}부터 {span}일 중 접속한 날 {}일 | 접속 횟수 {}번</p><div class="scroll"><table><tr><th>날짜</th><th>접속 횟수</th><th class="g"></th><th>이 맥</th><th>다른 기기</th><th>표시</th></tr>{rows}</table></div>"#,
        cli::md(since)?,
        str_of(at(t, "opened_days")?),
        str_of(at(t, "visits")?)
    ))
}

/// 감시·백업·내보내기 스크립트가 남긴 장애 기록. Postgres 가 죽어도 남는 파일을 읽는다.
fn incidents_section(list: &Value) -> R<String> {
    let rows = items_or_empty(list)?;
    if rows.is_empty() {
        return Ok(r#"<section class="card"><h2>장애 기록</h2><p class="m">기록이 없어요</p></section>"#.to_owned());
    }
    let mut body = String::new();
    for x in rows {
        let fail = is(at(x, "kind")?, "fail");
        body += &format!(
            r#"<tr><td>{}</td><td>{}</td><td><span class="{}">{}</span></td><td>{}</td></tr>"#,
            e(&short_time(at(x, "at")?)?),
            e(crate::incidents::label(&str_of(at(x, "source")?))),
            if fail { "stop" } else { "ok" },
            if fail { "장애" } else { "회복" },
            e(&str_of(at(x, "text")?))
        );
    }
    Ok(format!(
        r#"<section class="card"><h2>장애 기록</h2><p class="m">화면을 열어야 보여요. 최근 {}건(KST)</p><div class="scroll"><table><tr><th>시각</th><th>출처</th><th>상태</th><th>내용</th></tr>{body}</table></div></section>"#,
        rows.len()
    ))
}

/// 출처마다 최근 30일 띠. 띠를 누르면 그 출처의 기록이 아래로 펼쳐진다. 값이 없으면(옛 상태) 칸을 그리지 않는다.
fn strips_section(list: &Value) -> R<String> {
    let strips = items_or_empty(list)?;
    if strips.is_empty() {
        return Ok(String::new());
    }
    let mut out = String::new();
    for x in strips {
        let from = Date::of(s_of(at(x, "from")?)?)?;
        let days: Vec<(&str, String)> = items(at(x, "days")?)?
            .iter()
            .enumerate()
            .map(|(k, d)| {
                let day = from.plus(k as i64);
                let bad = is(d, "stop");
                (if bad { "stop" } else { "ok" }, format!("{}/{} {}", day.m, day.d, if bad { "장애" } else { "장애 없음" }))
            })
            .collect();
        let n = days.iter().filter(|d| d.0 == "stop").count();
        let open = truthy(at(x, "open")?);
        let lines = items_or_empty(at(x, "lines")?)?;
        let body = if lines.is_empty() {
            r#"<p class="m">이 기간 기록이 없어요</p>"#.to_owned()
        } else {
            let li: String = lines
                .iter()
                .map(|l| {
                    let fail = is(at(l, "kind")?, "fail");
                    Ok(format!(
                        r#"<li><span class="{}">{}</span> {} | {}</li>"#,
                        if fail { "stop" } else { "ok" },
                        if fail { "장애" } else { "회복" },
                        e(&short_time(at(l, "at")?)?),
                        e(&str_of(at(l, "text")?))
                    ))
                })
                .collect::<R<_>>()?;
            format!(r#"<ul class="log">{li}</ul>"#)
        };
        let first = format!("{}/{}", from.m, from.d);
        out += &ustrip(
            crate::incidents::label(&str_of(at(x, "source")?)),
            if open { ("stop", "장애") } else { ("ok", "정상") },
            &days,
            (&first, "오늘"),
            &format!("{}일 중 장애 {n}일", days.len()),
            &body,
        );
    }
    Ok(format!(
        r#"<section class="card strips"><h2>최근 30일</h2><p class="m">띠를 누르면 그 기록이 아래로 펼쳐져요(KST)</p>{out}</section>"#
    ))
}

/// 목록이 없거나(옛 상태) 비었으면 빈 조각.
fn items_or_empty(v: &Value) -> R<&[Value]> {
    if truthy(v) { items(v) } else { Ok(&[]) }
}

/// 점검 항목 한 줄의 상태. `Note` 는 기준이 없어 판정하지 않는 값이다.
#[derive(Clone, Copy, PartialEq)]
enum Lv {
    Ok,
    Warn,
    Stop,
    Note,
}

impl Lv {
    /// (class, 낱말, 그린 아이콘).
    fn look(self) -> (&'static str, &'static str, String) {
        match self {
            Lv::Ok => ("ok", "정상", icon("check")),
            Lv::Warn => ("warn", "주의", icon("triangle-alert")),
            Lv::Stop => ("stop", "멈춤", icon("x")),
            Lv::Note => ("m", "참고", icon("minus")),
        }
    }
}

/// 점검 항목 한 줄: 상태 | 이름 | 값 | 기준. `value` 와 `rule` 은 날 글자다.
struct Check {
    lv: Lv,
    name: String,
    value: String,
    rule: String,
}

/// 점검 목록을 공용 아이콘 줄로. 주의와 멈춤은 이름 옆에 딱지가 붙고, 값과 기준은 회색 한 줄이다.
fn check_rows(rows: &[Check]) -> String {
    let rows: Vec<IRow<'_>> = rows
        .iter()
        .map(|c| {
            let (lv, word, icon) = c.lv.look();
            let meta = [c.value.as_str(), c.rule.as_str()].iter().filter(|x| !x.is_empty()).map(|x| e(x)).collect::<Vec<_>>().join(" | ");
            IRow { lv, icon, word, tag: matches!(c.lv, Lv::Warn | Lv::Stop), name: &c.name, meta }
        })
        .collect();
    irows(&rows)
}

/// 시스템 점검 항목. 전체 상태(`overall`)를 정하는 조건을 한 줄씩 적는다(`Ops::status` 와 같은 조건).
fn checks(s: &Value) -> R<Vec<Check>> {
    let mut rows = Vec::new();
    let mut add = |lv: Lv, name: &str, value: &str, rule: &str| {
        rows.push(Check { lv, name: name.to_owned(), value: value.to_owned(), rule: rule.to_owned() })
    };
    let flag = |bad: bool, lv: Lv| if bad { lv } else { Lv::Ok };
    let pg = truthy(at(s, "postgres")?);
    add(flag(!pg, Lv::Stop), "Postgres", if pg { "응답 있음" } else { "postgres 응답 없음" }, "");
    let engram = at(s, "engram")?;
    let api = if is(engram, "up") {
        "응답 있음".to_owned()
    } else if is(engram, "functions_down") {
        "DB 함수 실패(engram functions_down)".to_owned()
    } else {
        format!("engram {}", str_of(engram))
    };
    add(flag(!is(engram, "up"), Lv::Warn), "Engram API", &api, "");
    let (halt, notice) = (truthy(at(s, "halted")?) || truthy(at(s, "alert")?), truthy(at(s, "notice")?));
    let watch: Vec<&str> = [(halt, "감시 ALERT 있음"), (notice, "감시 NOTICE 있음")].iter().filter(|x| x.0).map(|x| x.1).collect();
    let lv = if halt {
        Lv::Stop
    } else if notice {
        Lv::Warn
    } else {
        Lv::Ok
    };
    add(lv, "감시 알림", &if watch.is_empty() { "없음".to_owned() } else { watch.join(", ") }, "");
    let stale = truthy(at(s, "backup_stale")?);
    let backup = format!("{}{}", short_time(at(s, "backup_at")?)?, if stale { " | 백업이 90분 넘게 없음" } else { "" });
    add(flag(stale, Lv::Warn), "백업", &backup, "KST | 기준 90분 안");
    if let Value::Str(p) = get(s, "prune_alarm")? {
        add(Lv::Warn, "백업 정리", p, "");
    }
    add(Lv::Note, "Drive 사본", &short_time(at(s, "drive_at")?)?, "KST");
    let rc = at(s, "restore_check")?;
    let rc_lv = if !truthy(rc) {
        Lv::Note
    } else if truthy(get(rc, "ok")?) {
        Lv::Ok
    } else {
        Lv::Warn
    };
    add(rc_lv, "복원 점검", &restore_text(s)?, "기준 마지막 점검 통과");
    let drill_at = get(s, "drill_at")?;
    let drill = if truthy(drill_at) { format!("마지막 통과 {}", short_time(drill_at)?) } else { "기록 없음".to_owned() };
    add(
        flag(truthy(get(s, "drill_stale")?), Lv::Warn),
        "복원 연습",
        &drill,
        &format!("기준 {}일 안 | 월 1회, 개인키로 맥에서 bin/engram-restore-drill", crate::drill::STALE_DAYS),
    );
    let missing = get(s, "embed_missing")?;
    let vectors = if truthy(missing) { format!("벡터 없는 원문 {}개", str_of(missing)) } else { "없음".to_owned() };
    add(Lv::Note, "벡터", &vectors, "");
    // 그림은 DB 에 들어가 백업에 함께 실린다. API 가 답하지 않으면 줄을 내지 않는다
    if let Ok(Value::Dict(img)) = get(s, "images") {
        let of = |k: &str| img.get(k).and_then(|v| str_of(v).parse::<u64>().ok()).unwrap_or(0);
        add(
            Lv::Note,
            "그림",
            &format!("{}장, {:.1} MB", of("n"), of("bytes") as f64 / 1_048_576.0),
            "한 장 2MB까지 | DB와 백업에 함께 실림",
        );
    }
    let tokens = crate::tokens::line(&crate::tokens::of_values(get(s, "tokens_soon")?));
    add(
        flag(tokens.is_some(), Lv::Warn),
        "토큰",
        tokens.as_deref().unwrap_or("곧 끝나는 토큰 없음"),
        &format!("기준 만료까지 {}일 넘게 남음", crate::tokens::WARN_DAYS),
    );
    let open = items_or_empty(get(s, "incidents_open")?)?;
    if open.is_empty() {
        add(Lv::Ok, "열린 장애", "없음", "");
    }
    for x in open {
        add(Lv::Warn, "열린 장애", &format!("{} 장애: {}", crate::incidents::label(&str_of(at(x, "source")?)), str_of(at(x, "text")?)), "");
    }
    Ok(rows)
}

/// 띠의 「30일 넘게 안 고친 지식 노트 N개」 줄이 가리키는 목록(D-7960). `/drift` 답의 old_notes 를 줄마다 「아직 맞음」 단추와 함께.
/// 단추는 바뀌는 칸 없이 「아직 맞음」 한 줄만 남겨(op fresh) 마지막 기록 시각을 새로 한다. 목록이 없으면 그리지 않는다.
pub fn stale_card(d: &Value) -> R<String> {
    let rows = match get(d, "old_notes") {
        Ok(v) if truthy(v) => items(v)?,
        _ => return Ok(String::new()),
    };
    let total = match get(d, "old_knowledge") {
        Ok(n @ Value::Int(_)) => str_of(n),
        _ => rows.len().to_string(),
    };
    let mut li = Vec::new();
    for r in rows {
        li.push(format!(
            r#"<li data-pid="{}"><span></span><span>{}</span>{}<span class="rv"><button type="button" data-rv="fresh">아직 맞음</button></span></li>"#,
            id_of(r, "id")?,
            item_a(r)?,
            mark(&format!("마지막 기록 {}", cli::md(at(r, "last")?)?))
        ));
    }
    let more =
        if total != rows.len().to_string() { format!(" 오래된 것부터 {}개만 보여요.", rows.len()) } else { String::new() };
    let hint = format!(
        r#"<p class="m">30일 넘게 고치지 않은 지식 노트예요. 읽어 보고 아직 맞으면 '아직 맞음'을 눌러요. 노트는 그대로 두고 확인한 기록만 남겨 여기와 띠에서 빠져요. 틀렸으면 노트를 열어 고쳐요.{more}</p>"#
    );
    Ok(card_opt("stale", "낡은 지식 노트", total, &format!("{}{hint}{SAID}", log(&li, "")), Opt { anchor: "stale", ..Opt::default() }))
}

/// 시스템 화면. `drift` 는 `/drift` 답이다(낡은 지식 노트 목록, 못 읽었으면 Null).
pub fn status_body(s: &Value, msg: &str, local: bool, opened: &Value, drift: &Value) -> R<String> {
    let rows = checks(s)?;
    let bad = rows.iter().filter(|r| matches!(r.lv, Lv::Warn | Lv::Stop)).count();
    let summary = if bad == 0 { "확인할 항목 없음".to_owned() } else { format!("확인할 항목 {bad}개") };
    let list = check_rows(&rows);
    let restore = if local {
        format!(
            r#"<form method="post" action="/restore-check"><button {}>복원 점검</button></form>"#,
            if truthy(at(s, "restore_running")?) { "disabled" } else { "" }
        )
    } else {
        r#"<p class="m">복원 점검 버튼은 이 기기 안(127.0.0.1)에서만</p>"#.to_owned()
    };
    let state = format!(
        r#"<p class="m">{summary}</p>{list}{restore}<p><a href="/schedule">예약 작업</a> <span class="m">이 맥의 launchd 작업</span></p><p class="m">{}</p>"#,
        e(msg)
    );
    Ok(format!(
        r#"{}<div class="sheet">{}{}{}{}<section class="card">{}</section></div><p class="f">복호화 복원은 개인키가 있는 다른 기기에서만 가능</p>"#,
        page_head_with("시스템", &pill(overall(s)?, &str_of(at(s, "overall")?))),
        card("status", "상태", "", &state),
        stale_card(drift)?,
        strips_section(get(s, "incidents_days")?)?,
        incidents_section(get(s, "incidents")?)?,
        opens_section(opened)?
    ))
}

pub fn purged_page(p: &Value, owner: &Value) -> R<String> {
    let when = at(p, "purged_at")?;
    let line =
        format!("{} {} | {} | 이유 {}", md10(when)?, cli::hm(when)?, str_of(&who(at(p, "actor")?, None, owner)), str_of(at(p, "reason")?));
    Ok(format!(r#"<h1>이 항목은 지워졌어요</h1><p class="m">{}</p>"#, e(&line)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stale_card_lists_notes_with_a_still_ok_button() {
        let d = |total: i64| {
            json::loads(&format!(
                r#"{{"old_knowledge": {total}, "old_notes": [{{"id": 7, "title": "<옛> 지식", "version": 3, "last": "2026-01-10"}}]}}"#
            ))
            .unwrap()
        };
        let one = stale_card(&d(1)).unwrap();
        assert!(one.contains(r#"<li data-pid="7"><span></span><span><a href="/item/7">&lt;옛&gt; 지식</a></span>"#), "{one}");
        assert!(one.contains(r#"<button type="button" data-rv="fresh">아직 맞음</button>"#));
        assert!(one.contains(r#"id="stale""#) && !one.contains("만 보여요"));
        assert!(stale_card(&d(40)).unwrap().contains("오래된 것부터 1개만 보여요"), "센 수보다 목록이 짧으면 알린다");
        assert_eq!(stale_card(&json::loads(r#"{"old_knowledge": 0, "old_notes": []}"#).unwrap()).unwrap(), "");
        assert_eq!(stale_card(&Value::Null).unwrap(), "", "API 가 답하지 않으면 그리지 않는다");
    }

    /// 점검 줄 하나의 HTML(공용 아이콘 줄). `meta` 는 이스케이프한 회색 줄이다.
    fn row(lv: &str, name: &str, meta: &str) -> String {
        let (word, ic, tag) = match lv {
            "ok" => ("정상", "check", false),
            "warn" => ("주의", "triangle-alert", true),
            "stop" => ("멈춤", "x", true),
            _ => ("참고", "minus", false),
        };
        let tag = if tag { format!(r#" <span class="pill {lv}">{word}</span>"#) } else { String::new() };
        let meta = if meta.is_empty() { String::new() } else { format!("<small>{meta}</small>") };
        format!(
            r#"<li data-lv="{lv}"><span class="ib" role="img" aria-label="{word}">{}</span><div><b>{name}</b>{tag}{meta}</div></li>"#,
            icon(ic)
        )
    }

    #[test]
    fn incidents_section_lists_fail_and_recovery_and_is_empty_without_rows() {
        let list = json::loads(
            r#"[{"at": "2026-11-19T09:00:00+09:00", "source": "backup", "kind": "fail", "text": "백업 실패 <rc=1>"},
                {"at": "2026-11-19T08:26:00+09:00", "source": "pg-watchdog", "kind": "ok", "text": "회복"}]"#,
        )
        .unwrap();
        let html = incidents_section(&list).unwrap();
        assert!(html.contains(r#"<span class="stop">장애</span></td><td>백업 실패 &lt;rc=1&gt;</td>"#), "{html}");
        assert!(html.contains(r#"<td>Postgres 감시</td><td><span class="ok">회복</span>"#), "{html}");
        assert!(incidents_section(&Value::Null).unwrap().contains("기록이 없어요"));
    }

    #[test]
    fn status_names_failed_db_functions_apart_from_a_db_that_is_down() {
        let body = |engram: &str| {
            let s = json::loads(&format!(
                r#"{{"overall": "주의", "postgres": true, "engram": "{engram}", "engram_writable": false, "alert": false,
                    "halted": false, "notice": false, "backup_at": "2026-10-27T21:00:00+09:00", "backup_stale": false,
                    "drive_at": null, "restore_check": null, "restore_running": false}}"#
            ))
            .unwrap();
            status_body(&s, "", true, &json::loads(r#"{"days": []}"#).unwrap(), &Value::Null).unwrap()
        };
        assert!(
            body("functions_down").contains(&row("warn", "Engram API", "DB 함수 실패(engram functions_down)")),
            "{}",
            body("functions_down")
        );
        assert!(body("db_down").contains(&row("warn", "Engram API", "engram db_down")), "{}", body("db_down"));
        assert!(body("up").contains(&row("ok", "Engram API", "응답 있음")), "{}", body("up"));
        assert!(body("up").contains(r#"<div class="head"><h1>시스템</h1><span class="hpill warn">주의</span></div>"#), "제목 옆 알약");
    }

    #[test]
    fn status_names_tokens_that_end_soon() {
        let s = json::loads(
            r#"{"overall": "주의", "postgres": true, "engram": "up", "engram_writable": true, "alert": false,
                "halted": false, "notice": false, "backup_at": "2026-10-27T21:00:00+09:00", "backup_stale": false,
                "drive_at": null, "restore_check": null, "restore_running": false,
                "tokens_soon": [{"actor": "box", "days": 0}, {"actor": "claude-code", "days": 3}]}"#,
        )
        .unwrap();
        let body = status_body(&s, "", true, &json::loads(r#"{"days": []}"#).unwrap(), &Value::Null).unwrap();
        let want =
            r#"<b>토큰</b> <span class="pill warn">주의</span><small>토큰 만료 확인 필요(box 오늘 만료, claude-code 3일 남음) | 기준"#;
        assert!(body.contains(want), "{body}");
    }

    /// 항목마다 상태 글자, 이름, 값, 기준이 한 줄이고, 요약은 주의와 멈춤 줄 수를 센다.
    #[test]
    fn status_lists_each_check_with_its_own_state() {
        let s = json::loads(
            r#"{"overall": "멈춤", "postgres": false, "engram": "up", "engram_writable": true, "alert": false,
                "halted": false, "notice": true, "backup_at": "2026-10-27T21:00:00+09:00", "backup_stale": true,
                "drive_at": null, "restore_check": {"ok": false, "finished_at_kst": "2026-10-27T20:00:00+09:00", "failed_step": null},
                "restore_running": false, "embed_missing": 3, "images": {"n": 12, "bytes": 3670016}, "drill_at": null, "drill_stale": true,
                "prune_alarm": "백업 정리가 끝나지 않음", "tokens_soon": [],
                "incidents_open": [{"source": "backup", "text": "백업 실패 <rc=1>"}], "incidents": []}"#,
        )
        .unwrap();
        let body = status_body(&s, "", false, &json::loads(r#"{"days": []}"#).unwrap(), &Value::Null).unwrap();
        for want in [
            r#"<p class="m">확인할 항목 7개</p><ul class="irows">"#.to_owned(),
            row("stop", "Postgres", "postgres 응답 없음"),
            row("warn", "감시 알림", "감시 NOTICE 있음"),
            row("warn", "백업", "10/27 21:00 | 백업이 90분 넘게 없음 | KST | 기준 90분 안"),
            row("warn", "백업 정리", "백업 정리가 끝나지 않음"),
            r#"<span class="ib" role="img" aria-label="참고">"#.to_owned(),
            r#"<b>복원 점검</b> <span class="pill warn">주의</span><small>10/27 20:00 실패(비교 불일치) | 기준"#.to_owned(),
            r#"<b>복원 연습</b> <span class="pill warn">주의</span><small>기록 없음 | 기준 35일 안 | 월 1회"#.to_owned(),
            row("m", "벡터", "벡터 없는 원문 3개"),
            row("m", "그림", "12장, 3.5 MB | 한 장 2MB까지 | DB와 백업에 함께 실림"),
            r#"<b>토큰</b><small>곧 끝나는 토큰 없음 | 기준 만료까지 14일 넘게 남음</small>"#.to_owned(),
            row("warn", "열린 장애", "백업 장애: 백업 실패 &lt;rc=1&gt;"),
            r#"<p class="m">복원 점검 버튼은 이 기기 안(127.0.0.1)에서만</p>"#.to_owned(),
            r#"<span class="hpill stop">멈춤</span>"#.to_owned(),
        ] {
            assert!(body.contains(&want), "{want}\n{body}");
        }
        assert!(!body.contains("<form"), "다른 기기에는 단추가 없다");
    }

    /// 출처마다 30칸 띠, 장애 날은 빨간 칸, 펼치면 기록 줄. 값이 없는 옛 상태에서는 칸이 없다.
    #[test]
    fn strips_show_each_source_by_day() {
        let list = json::loads(
            r#"[{"source": "backup", "from": "2026-11-08", "open": true,
                 "days": ["ok","ok","ok","ok","ok","ok","ok","ok","ok","ok","ok","ok","ok","ok","ok","ok","ok","ok","ok","ok","ok","ok","ok","ok","ok","ok","ok","ok","stop","stop"],
                 "lines": [{"at": "2026-12-06T23:50:00+09:00", "source": "backup", "kind": "fail", "text": "백업 실패 <rc=1>"}]},
                {"source": "export", "from": "2026-11-08", "open": false, "days": [], "lines": []}]"#,
        )
        .unwrap();
        let html = strips_section(&list).unwrap();
        for want in [
            r#"<b>백업</b><span class="stop">장애</span></span><ol class="ubars" aria-label="30일 중 장애 2일">"#,
            r#"<li class="ok" title="11/8 장애 없음"></li>"#,
            r#"<li class="stop" title="12/7 장애"></li></ol>"#,
            r#"<span class="ux"><span>11/8</span><span>30일 중 장애 2일</span><span>오늘</span></span></summary><ul class="log"><li><span class="stop">장애</span> 12/06 23:50 | 백업 실패 &lt;rc=1&gt;</li></ul></details>"#,
            r#"<b>내보내기</b><span class="ok">정상</span>"#,
            r#"<p class="m">이 기간 기록이 없어요</p>"#,
        ] {
            assert!(html.contains(want), "{want}\n{html}");
        }
        assert_eq!(strips_section(&Value::Null).unwrap(), "");
    }

    #[test]
    fn opened_days_show_visits_as_bars_against_the_busiest_day() {
        let t = json::loads(
            r#"{"since": "2026-11-05", "opened_days": 2, "visits": 15, "days": [
                {"day": "2026-11-06", "all": 10, "local": 8, "tailnet": 2, "marks": []},
                {"day": "2026-11-05", "all": 5, "local": 5, "tailnet": 0, "marks": []}]}"#,
        )
        .unwrap();
        let html = opens_section(&t).unwrap();
        assert!(html.contains(&format!(r#"<td>10</td><td class="g">{}</td>"#, bar(10, 10))), "{html}");
        assert!(html.contains(&format!(r#"<td>5</td><td class="g">{}</td>"#, bar(5, 10))), "{html}");
        assert!(!html.contains("많이 연 화면"), "{html}");
    }

    #[test]
    fn top_screens_show_in_order_with_bars_and_escaped_names() {
        let t = json::loads(r#"{"days": [], "pages": [{"page": "/item", "opens": 8}, {"page": "/<b>", "opens": 2}]}"#).unwrap();
        let html = opens_section(&t).unwrap();
        let want = format!(
            r#"<h2>지난 7일 많이 연 화면</h2><div class="scroll"><table><tr><th>화면</th><th>여는 횟수</th><th class="g"></th></tr><tr><td>/item</td><td>8</td><td class="g">{}</td></tr><tr><td>/&lt;b&gt;</td><td>2</td><td class="g">{}</td></tr></table></div><h2>접속한 날</h2>"#,
            bar(8, 8),
            bar(2, 8)
        );
        assert!(html.starts_with(&want), "{html}");
    }
}
