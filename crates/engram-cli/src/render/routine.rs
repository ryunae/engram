//! 하루 칸(`daily`)과 루틴 답 글. 요일 글과 조사 고르기도 여기 있다.

use super::*;

fn daily_line(it: &Value, fields: &Value) -> R<String> {
    let props = at(it, "props")?;
    let mut parts = vec![format!("## {}", text(it, "title")?)];
    for f in items(fields)? {
        let name = at(f, "name")?;
        if contains(props, name)? {
            parts.push(format!("{} {}", text(f, "label")?, text(props, s_of(name)?)?));
        }
    }
    Ok(parts.join(" | "))
}

pub fn render_daily(d: &Value) -> R<String> {
    if let Value::List(rows) = d {
        if rows.is_empty() {
            return Ok("## 그날 기록 없음".to_owned());
        }
        let lines: Vec<String> = rows.iter().map(|r| daily_line(r, at(r, "fields")?)).collect::<R<_>>()?;
        let joined = lines.join("\n");
        return Ok(if joined.is_empty() { "## 그날 기록 없음".to_owned() } else { joined });
    }
    let fields = at(d, "fields")?;
    let mut out = vec![if yes(d, "noop")? { "## 이미 그대로예요".to_owned() } else { daily_line(at(d, "item")?, fields)? }];
    let was = at(d, "was")?;
    for f in items(fields)? {
        let name = at(f, "name")?;
        if contains(was, name)? {
            out.push(format!("- {} 바꿈, 전 값 {}", text(f, "label")?, text(was, s_of(name)?)?));
        }
    }
    let kept = at(d, "kept")?;
    for f in items(fields)? {
        if contains(kept, at(f, "name")?)? {
            out.push(format!("- {} 그대로 둠", text(f, "label")?));
        }
    }
    Ok(out.join("\n"))
}

fn day_at(n: i128) -> R<&'static str> {
    let i = if n <= 0 { n + 6 } else { n - 1 };
    usize::try_from(i).ok().and_then(|i| DAYS.get(i).copied()).ok_or_else(|| crash("IndexError: 요일"))
}

pub fn days_text(days: &Value) -> R<String> {
    if len(days)? == 7 {
        return Ok("매일".to_owned());
    }
    Ok(items(days)?.iter().map(|n| day_at(num(n)?)).collect::<R<Vec<_>>>()?.concat())
}

/// `date.fromisoformat(day).weekday()` 를 찾아 쓴 `f"{md(day)} {요일}"`.
fn when(day: &Value) -> R<String> {
    let shown = md(day)?;
    let s = s_of(day)?;
    let bad = || crash("ValueError: 날짜");
    let b = s.as_bytes();
    if !(b.len() == 10 && b[4] == b'-' && b[7] == b'-') || !s.bytes().enumerate().all(|(i, c)| i == 4 || i == 7 || c.is_ascii_digit()) {
        return Err(bad());
    }
    let n = |r: std::ops::Range<usize>| s[r].parse::<i64>().map_err(|_| bad());
    let (y, m, d) = (n(0..4)?, n(5..7)?, n(8..10)?);
    let leap = (y % 4 == 0 && y % 100 != 0) || y % 400 == 0;
    let last = match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if leap {
                29
            } else {
                28
            }
        }
        _ => return Err(bad()),
    };
    if y < 1 || d < 1 || d > last {
        return Err(bad());
    }
    // 1970-01-01 은 목요일이다. 시민력 날짜를 날 수로 바꾼다
    let (yy, mm) = if m <= 2 { (y - 1, m + 12) } else { (y, m) };
    let days = 365 * yy + yy / 4 - yy / 100 + yy / 400 + (153 * (mm - 3) + 2) / 5 + d - 719_469;
    Ok(format!("{shown} {}", DAYS[(days + 3).rem_euclid(7) as usize]))
}

pub fn josa(word: &str, after_final: &str, after_vowel: &str) -> R<String> {
    let c = word.chars().last().ok_or_else(|| crash("IndexError: 빈 이름"))?;
    if !('가'..='힣').contains(&c) {
        let first: String = after_final.chars().take(1).collect();
        return Ok(if after_final == "으로" {
            format!("{word}({first}){after_vowel}")
        } else {
            format!("{word}{after_final}({after_vowel})")
        });
    }
    let last = (c as u32 - '가' as u32) % 28;
    let rieul = '갈' as u32 - '가' as u32;
    Ok(format!("{word}{}", if last != 0 && !(after_final == "으로" && last == rieul) { after_final } else { after_vowel }))
}

pub fn routine_key(routines: &Value, name: &str) -> R<Option<Value>> {
    let want = norm_name(name);
    for r in items(routines)? {
        if !is(at(r, "state")?, "ended") && norm_name(s_of(at(r, "label")?)?) == want {
            return Ok(Some(at(r, "key")?.clone()));
        }
    }
    Ok(None)
}

pub fn render_routine(d: &Value, a: &Ns) -> R<String> {
    let r = at(d, "routine")?;
    let label = text(r, "label")?;
    let days = days_text(at(r, "days")?)?;
    let name = a.str("name").unwrap_or_default();
    let leaf = a.str("leaf").unwrap_or_default();
    let lines = if yes(d, "noop")? {
        vec![format!("{label} 이미 그대로예요")]
    } else if leaf == "set" {
        let mut l = Vec::new();
        if a.on("new_name") {
            l.push(format!("{} {} 바꿈", josa(name, "을", "를")?, josa(&label, "으로", "로")?));
        }
        if a.on("days") {
            l.push(format!("{label} {} 바꿈, {}부터", josa(&days, "으로", "로")?, md(at(r, "since")?)?));
        }
        l
    } else {
        vec![match leaf {
            "add" => format!("{label} 더함 {days}"),
            "pause" => format!("{label} 쉼"),
            "resume" => format!("{label} 다시 {days}"),
            "remove" => format!("{label} 뺌, 지난 체크는 남음"),
            _ => return Err(crash("KeyError: leaf")),
        }]
    };
    let mut out = vec![format!("## 루틴 v{}", text(d, "version")?)];
    out.extend(lines.iter().map(|x| format!("- {x}")));
    Ok(out.join("\n"))
}

pub fn render_routine_check(d: &Value, a: &Ns) -> R<String> {
    let name = str_of(a.get("name"));
    let day = when(a.get("date"))?;
    let noop = yes(d, "noop")?;
    Ok(match (a.str("leaf") == Some("check"), noop) {
        (true, true) => format!("이미 체크돼 있어요 | {name} × {day}"),
        (true, false) => format!("{name} × {day}"),
        (false, true) => format!("이미 풀려 있어요 | {name} {day}"),
        (false, false) => format!("{name} 체크 풀림 {day}"),
    })
}

fn mark(cell: &Value) -> Option<&'static str> {
    match cell {
        Value::Str(s) => match s.as_str() {
            "done" => Some("×"),
            "due" => Some("•"),
            "missed" => Some("놓침"),
            "free" => Some("쉬는 날"),
            _ => None,
        },
        _ => None,
    }
}

pub fn render_routine_list(d: &Value, a: &Ns) -> R<String> {
    let routines = at(d, "routines")?;
    let mut lines = Vec::new();
    let mut out;
    if a.on("all") {
        for r in items(routines)? {
            if is(at(r, "state")?, "ended") {
                continue;
            }
            let plan = if is(at(r, "state")?, "paused") { "쉼".to_owned() } else { days_text(at(r, "days")?)? };
            lines.push(format!("- {} {plan}, {}부터 [{}]", text(r, "label")?, md(at(r, "since")?)?, text(r, "key")?));
        }
        out = vec![if yes(d, "version")? { format!("## 루틴 v{}", text(d, "version")?) } else { "## 루틴".to_owned() }];
    } else {
        for r in items(routines)? {
            let cell = items(at(r, "cells")?)?.first().ok_or_else(|| crash("IndexError: cells"))?;
            if let Some(m) = mark(cell) {
                lines.push(format!("- {m} {}", text(r, "label")?));
            }
        }
        out = vec![format!("## 루틴 {}", when(at(d, "from")?)?)];
    }
    if lines.is_empty() {
        lines.push("없음".to_owned());
    }
    out.append(&mut lines);
    Ok(out.join("\n"))
}
