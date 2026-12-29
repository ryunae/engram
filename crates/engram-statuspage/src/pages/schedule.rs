//! 시스템 > 예약 작업(`/schedule`). 이 맥 launchd 의 engram 작업 목록과 허용된 바꾸기 단추.

use super::*;
use crate::launchd::{self, Change, Plan, Seen};

fn when(d: Date, h: u32, m: u32, today: Date) -> String {
    let day = if d == today {
        "오늘".to_owned()
    } else if d == today.plus(1) {
        "내일".to_owned()
    } else {
        format!("{}월 {}일", d.m, d.d)
    };
    format!("{day} {h:02}:{m:02}")
}

fn plan_text(p: &Plan) -> String {
    match *p {
        Plan::Every(n) if n % 60 == 0 => format!("{}분마다", n / 60),
        Plan::Every(n) => format!("{n}초마다"),
        Plan::Daily(h, m) => format!("매일 {h:02}:{m:02}"),
        Plan::Hourly(m) => format!("매시 {m:02}분"),
        Plan::Always => "늘 켜 둠".to_owned(),
        Plan::Other => "기타 일정".to_owned(),
        Plan::Nothing => "일정 없음".to_owned(),
    }
}

/// 이름 옆에 다는 상태. 켜져 있거나 도는 것은 당연한 상태라 달지 않는다.
fn state_of(s: &Seen) -> Option<(&'static str, &'static str)> {
    if !s.installed {
        Some(("m", "설치 안 됨"))
    } else if s.disabled || !s.loaded {
        Some(("m", "꺼짐"))
    } else if !s.running && s.failed() {
        Some(("warn", "실패"))
    } else {
        None
    }
}

fn form(job: &str, act: &str, fields: &str, label: &str) -> String {
    format!(
        r#"<form method="post" action="/schedule"><input type="hidden" name="job" value="{}"><input type="hidden" name="do" value="{act}">{fields}<button type="submit">{label}</button></form>"#,
        e(job)
    )
}

fn controls(s: &Seen) -> String {
    if !s.installed {
        return String::new();
    }
    let name = s.job.name;
    let mut out = String::new();
    if s.job.toggle {
        let off = s.disabled || !s.loaded;
        out += &form(name, if off { "on" } else { "off" }, "", if off { "켜기" } else { "끄기" });
    }
    match (s.job.change, &s.plan) {
        (Change::Daily, Plan::Daily(h, m)) => {
            let fields = format!(
                r#"<label>시 <input type="number" name="h" min="0" max="23" inputmode="numeric" value="{h}" required></label><label>분 <input type="number" name="m" min="0" max="59" inputmode="numeric" value="{m}" required></label>"#
            );
            out += &form(name, "time", &fields, "시각 변경");
        }
        (Change::Every, Plan::Every(n)) => {
            let fields = format!(
                r#"<label><input type="number" name="every" min="1" max="{}" inputmode="numeric" value="{}" required> 분마다</label>"#,
                launchd::EVERY_MAX_MIN,
                (n / 60).max(1)
            );
            out += &form(name, "every", &fields, "간격 변경");
        }
        _ => {}
    }
    if out.is_empty() { out } else { format!(r#"<div class="acts">{out}</div>"#) }
}

fn row(s: &Seen, now: date::Wall) -> String {
    let state = state_of(s).map_or(String::new(), |(cls, word)| format!(r#"<span class="{cls}">{word}</span>"#));
    let mut facts = vec![plan_text(&s.plan)];
    if s.installed
        && s.loaded
        && !s.disabled
        && let Some((d, h, m)) = launchd::next_run(&s.plan, now)
    {
        facts.push(format!("다음 {}", when(d, h, m, now.date)));
    }
    if let Some(t) = s.logged {
        let w = t.kst();
        facts.push(format!("마지막 기록 {}", when(w.date, w.h, w.mi, now.date)));
    }
    if s.failed()
        && let Some(code) = &s.exit
    {
        facts.push(format!("종료 코드 {code}"));
    }
    if let Some(n) = s.runs {
        facts.push(format!("실행 {n}번"));
    }
    let tail = if s.tail.is_empty() { String::new() } else { format!(r#"<pre class="tail">{}</pre>"#, e(&s.tail.join("\n"))) };
    format!(
        r#"<li class="job{}"><div class="jh"><b>{}</b>{state}</div><p class="m">{}</p><p class="m lbl">{}</p>{tail}{}</li>"#,
        if s.failed() { " bad" } else { "" },
        e(s.job.title),
        e(&facts.join(" | ")),
        e(&s.label),
        controls(s)
    )
}

/// `jobs` 가 None 이면 목록을 보이지 않는다(`mine` 이 거짓이면 주인 기기가 아니고, 참이면 이 기기에 launchd 가 없다).
pub fn schedule_page(jobs: Option<&[Seen]>, said: Option<(&str, bool)>, now: date::Wall, mine: bool) -> R<String> {
    let msg = said.map_or(String::new(), |(t, ok)| format!(r#"<p class="{}" role="status">{}</p>"#, if ok { "ok" } else { "warn" }, e(t)));
    let body = match jobs {
        Some(jobs) => {
            let rows: String = jobs.iter().map(|s| row(s, now)).collect();
            format!(r#"{msg}<ul class="sched">{rows}</ul>"#)
        }
        None if !mine => r#"<p class="m">예약 작업은 주인 기기에서만 볼 수 있어요.</p>"#.to_owned(),
        None => format!(r#"{msg}<p class="m">이 기기에서는 launchd 를 쓸 수 없어요. 맥에서 열어 주세요.</p>"#),
    };
    Ok(format!(
        r#"{}<div class="sheet"><section class="card sched">{body}</section></div><p class="f"><a href="/status">시스템으로</a></p>"#,
        page_head("예약 작업", "")
    ))
}
