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

fn opens_section(t: &Value) -> R<String> {
    let days = at(t, "days")?;
    if !truthy(days) {
        return Ok(r#"<h2>접속한 날</h2><p class="m">아직 집계된 기록이 없어요</p>"#.to_owned());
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
        r#"<h2>접속한 날</h2><p>{}부터 {span}일 중 접속한 날 {}일 | 접속 횟수 {}번</p><div class="scroll"><table><tr><th>날짜</th><th>접속 횟수</th><th class="g"></th><th>이 맥</th><th>다른 기기</th><th>표시</th></tr>{rows}</table></div>"#,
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

/// 점검 항목 한 줄: 상태(글자와 색, 정상은 체크 아이콘) | 이름 | 값 | 기준. `value` 와 `rule` 은 날 글자다.
fn check_row(lv: Lv, name: &str, value: &str, rule: &str) -> String {
    let (cls, said) = match lv {
        Lv::Ok => ("ok", format!("{}정상", icon("check"))),
        Lv::Warn => ("warn", "주의".to_owned()),
        Lv::Stop => ("stop", "멈춤".to_owned()),
        Lv::Note => ("m", "참고".to_owned()),
    };
    let rule = if rule.is_empty() { String::new() } else { format!(r#"<small>{}</small>"#, e(rule)) };
    format!(r#"<li><span class="st {cls}">{said}</span><b>{name}</b><span class="v">{}{rule}</span></li>"#, e(value))
}

/// 시스템 점검 항목. 전체 상태(`overall`)를 정하는 조건을 한 줄씩 적는다(`Ops::status` 와 같은 조건).
fn checks(s: &Value) -> R<Vec<(Lv, String)>> {
    let mut rows = Vec::new();
    let mut add = |lv: Lv, name: &str, value: &str, rule: &str| rows.push((lv, check_row(lv, name, value, rule)));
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

pub fn status_body(s: &Value, msg: &str, local: bool, opened: &Value) -> R<String> {
    let rows = checks(s)?;
    let bad = rows.iter().filter(|r| matches!(r.0, Lv::Warn | Lv::Stop)).count();
    let summary = if bad == 0 { "확인할 항목 없음".to_owned() } else { format!("확인할 항목 {bad}개") };
    let list: String = rows.into_iter().map(|r| r.1).collect();
    let restore = if local {
        format!(
            r#"<form method="post" action="/restore-check"><button {}>복원 점검</button></form>"#,
            if truthy(at(s, "restore_running")?) { "disabled" } else { "" }
        )
    } else {
        r#"<p class="m">복원 점검 버튼은 이 기기 안(127.0.0.1)에서만</p>"#.to_owned()
    };
    let state = format!(
        r#"<p class="s {}">{}</p><p class="m">{summary}</p><ul class="syschk">{list}</ul>{restore}<p><a href="/schedule">예약 작업</a> <span class="m">이 맥의 launchd 작업</span></p><p class="m">{}</p>"#,
        overall(s)?,
        es(s, "overall")?,
        e(msg)
    );
    Ok(format!(
        r#"{}<div class="sheet">{}{}<section class="card">{}</section></div><p class="f">복호화 복원은 개인키가 있는 다른 기기에서만 가능</p>"#,
        page_head("시스템", ""),
        card("status", "상태", "", &state),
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
            status_body(&s, "", true, &json::loads(r#"{"days": []}"#).unwrap()).unwrap()
        };
        let row = |v: &str| format!(r#"<li><span class="st warn">주의</span><b>Engram API</b><span class="v">{v}</span></li>"#);
        assert!(body("functions_down").contains(&row("DB 함수 실패(engram functions_down)")), "{}", body("functions_down"));
        assert!(body("db_down").contains(&row("engram db_down")), "{}", body("db_down"));
        let fine = format!(r#"<span class="st ok">{}정상</span><b>Engram API</b><span class="v">응답 있음</span>"#, icon("check"));
        assert!(body("up").contains(&fine), "{}", body("up"));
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
        let body = status_body(&s, "", true, &json::loads(r#"{"days": []}"#).unwrap()).unwrap();
        let want = r#"<span class="st warn">주의</span><b>토큰</b><span class="v">토큰 만료 확인 필요(box 오늘 만료, claude-code 3일 남음)<small>"#;
        assert!(body.contains(want), "{body}");
    }

    /// 항목마다 상태 글자, 이름, 값, 기준이 한 줄이고, 요약은 주의와 멈춤 줄 수를 센다.
    #[test]
    fn status_lists_each_check_with_its_own_state() {
        let s = json::loads(
            r#"{"overall": "멈춤", "postgres": false, "engram": "up", "engram_writable": true, "alert": false,
                "halted": false, "notice": true, "backup_at": "2026-10-27T21:00:00+09:00", "backup_stale": true,
                "drive_at": null, "restore_check": {"ok": false, "finished_at_kst": "2026-10-27T20:00:00+09:00", "failed_step": null},
                "restore_running": false, "embed_missing": 3, "drill_at": null, "drill_stale": true,
                "prune_alarm": "백업 정리가 끝나지 않음", "tokens_soon": [],
                "incidents_open": [{"source": "backup", "text": "백업 실패 <rc=1>"}], "incidents": []}"#,
        )
        .unwrap();
        let body = status_body(&s, "", false, &json::loads(r#"{"days": []}"#).unwrap()).unwrap();
        for want in [
            r#"<p class="m">확인할 항목 7개</p><ul class="syschk">"#,
            r#"<li><span class="st stop">멈춤</span><b>Postgres</b><span class="v">postgres 응답 없음</span></li>"#,
            r#"<span class="st warn">주의</span><b>감시 알림</b><span class="v">감시 NOTICE 있음</span>"#,
            r#"<span class="st warn">주의</span><b>백업</b><span class="v">10/27 21:00 | 백업이 90분 넘게 없음<small>KST | 기준 90분 안</small>"#,
            r#"<span class="st warn">주의</span><b>백업 정리</b><span class="v">백업 정리가 끝나지 않음</span>"#,
            r#"<span class="st m">참고</span><b>Drive 사본</b>"#,
            r#"<span class="st warn">주의</span><b>복원 점검</b><span class="v">10/27 20:00 실패(비교 불일치)<small>"#,
            r#"<span class="st warn">주의</span><b>복원 연습</b><span class="v">기록 없음<small>기준 35일 안 | 월 1회"#,
            r#"<span class="st m">참고</span><b>벡터</b><span class="v">벡터 없는 원문 3개</span>"#,
            r#"<b>토큰</b><span class="v">곧 끝나는 토큰 없음<small>기준 만료까지 14일 넘게 남음</small>"#,
            r#"<span class="st warn">주의</span><b>열린 장애</b><span class="v">백업 장애: 백업 실패 &lt;rc=1&gt;</span>"#,
            r#"<p class="m">복원 점검 버튼은 이 기기 안(127.0.0.1)에서만</p>"#,
        ] {
            assert!(body.contains(want), "{want}\n{body}");
        }
        assert!(!body.contains("<form"), "다른 기기에는 단추가 없다");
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
    }
}
