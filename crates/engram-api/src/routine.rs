//! 루틴, 일간 노트, 틀. 읽고-고쳐-쓰기는 프로세스 안 잠금으로 줄 세운다. 한 프로세스를 전제로 한다.

use std::sync::Arc;

use engram_core::json::Value;
use engram_core::pg::{lit_opt, lit_str};
use engram_core::{CHECKED, ROUTINE, fold, hidden, lnps, norm_name, py};

use crate::App;
use crate::args::{first, iso_date, iso_of, isoweekday, jsonb, need_date, need_str, opt_int, ordinal};
use crate::fail::{D, Fail, Q, R, bad, reject};
use crate::reads::paged;
use crate::value::{at, dict_eq, dict_of, eq, i128_of, int_of, into_dict, list_eq, list_of, set_of, text};

const EMOJI_JOINERS: &str = "\u{200c}\u{200d}";
const BLANK: &str = "\u{115f}\u{1160}\u{3164}\u{ffa0}\u{2800}";
const ROUTINE_DAYS: i64 = 62;
/// 식단 틀 이름. 날마다 노트 하나, 끼니마다 칸 하나(`POST /meal`).
const MEAL: &str = "식단";
/// 일간 노트 칸 한 값의 글자 수 한도(`POST /daily`, `POST /meal`).
const DAILY_MAX: usize = 200;
const RETRIES: usize = 5;
const FRAME_HIDDEN: &str = "hidden 은 참거짓이고 꼭 있어야 하는 칸은 숨길 수 없어요";

fn has_hidden(s: &str, allow: &str) -> bool {
    s.chars().any(|c| hidden(c) && !allow.contains(c))
}

fn visible(s: &str) -> bool {
    s.chars().any(|c| lnps(c) && !BLANK.contains(c))
}

fn key_ok(s: &str) -> bool {
    let b = s.as_bytes();
    (2..=10).contains(&b.len()) && b[0] == b'r' && (b'1'..=b'9').contains(&b[1]) && b[2..].iter().all(u8::is_ascii_digit)
}

fn good_label(s: &str) -> bool {
    s == fold(s) && (1..=40).contains(&s.chars().count()) && !has_hidden(s, "") && visible(s)
}

fn good_days(days: &Value) -> bool {
    let Value::List(items) = days else { return false };
    let mut seen = Vec::new();
    for n in items {
        match n {
            Value::Int(s) if matches!(s.as_str(), "1" | "2" | "3" | "4" | "5" | "6" | "7") => seen.push(s.as_str()),
            _ => return false,
        }
    }
    let total = seen.len();
    seen.sort_unstable();
    seen.dedup();
    total == seen.len() && total >= 1
}

fn line_ok(line: &Value) -> bool {
    let Value::Dict(m) = line else { return false };
    if !matches!(m.get("from"), Some(Value::Str(s)) if iso_date(s).is_some()) || m.len() != 2 {
        return false;
    }
    match (m.get("state"), m.get("days")) {
        (Some(state), _) => matches!(state, Value::Str(s) if s == "paused" || s == "ended"),
        (None, Some(days)) => good_days(days),
        _ => false,
    }
}

fn routine_ok(p: &D) -> bool {
    let plan = match p.get("plan") {
        Some(Value::List(plan)) => plan,
        _ => return false,
    };
    p.len() == 5
        && ["name", "label", "format", "options", "plan"].iter().all(|k| p.contains_key(*k))
        && matches!(p.get("name"), Some(Value::Str(n)) if key_ok(n))
        && matches!(p.get("label"), Some(Value::Str(l)) if good_label(l))
        && p.get("format") == Some(&Value::str("select"))
        && p.get("options").is_some_and(|o| eq(o, &Value::List(vec![Value::str(CHECKED)])))
        && (1..=50).contains(&plan.len())
        && plan.iter().all(line_ok)
        && plan.windows(2).all(|w| matches!((text(&w[0], "from"), text(&w[1], "from")), (Ok(a), Ok(b)) if a < b))
}

fn ended(prop: &Value) -> R<bool> {
    let plan = list_of(at(prop, "plan")?)?;
    let last = plan.last().ok_or(Fail::Crash("IndexError"))?;
    Ok(dict_of(last)?.get("state") == Some(&Value::str("ended")))
}

fn echoable_key(prop: &Value) -> D {
    match prop {
        Value::Dict(m) => match m.get("name") {
            Some(Value::Str(n)) if key_ok(n) => [("key".to_owned(), Value::str(n))].into_iter().collect(),
            _ => D::new(),
        },
        _ => D::new(),
    }
}

fn invalid(body: D) -> Fail {
    Fail::Reject("invalid_type".into(), body)
}

fn invalid_at(key: &str, detail: &str) -> Fail {
    invalid([("key".to_owned(), Value::str(key)), ("detail".to_owned(), Value::str(detail))].into_iter().collect())
}

/// 노트 틀의 칸은 지우거나 뜻을 바꾸지 않는다. 그런 변경은 값까지 함께 바꾸는 변환으로만 한다.
fn frame_ok(props: &Value, cur: &[Value]) -> R<()> {
    let Value::List(props) = props else { return Ok(()) };
    let named = |p: &Value| matches!(p, Value::Dict(m) if matches!(m.get("name"), Some(Value::Str(_))));
    if !props.iter().all(named) {
        return Ok(());
    }
    for p in props {
        let m = dict_of(p)?;
        let hide = m.get("hidden").unwrap_or(&Value::Bool(false));
        let required = m.get("required").is_some_and(py::truthy);
        if !matches!(hide, Value::Bool(_)) || (py::truthy(hide) && required) {
            return Err(invalid_at(text(p, "name")?, FRAME_HIDDEN));
        }
    }
    for c in cur {
        let name = text(c, "name")?;
        let now = props.iter().rev().find(|p| text(p, "name").is_ok_and(|n| n == name));
        let was = set_of(dict_of(c)?.get("options"))?;
        let cm = dict_of(c)?;
        let why = match now {
            None => "칸은 지우지 말고 숨겨요. 이름을 바꾸려면 label 을 고쳐요",
            Some(p) => {
                let pm = dict_of(p)?;
                let same = |k: &str| match (pm.get(k), cm.get(k)) {
                    (None, None) => true,
                    (Some(a), None) | (None, Some(a)) => a == &Value::Null,
                    (Some(a), Some(b)) => eq(a, b),
                };
                if !same("format") || !same("ref_kind") {
                    "형식을 바꾸려면 값까지 바꾸는 변환이 필요해요"
                } else {
                    let any_options = cm.get("options").is_some_and(py::truthy) || pm.get("options").is_some_and(py::truthy);
                    let lost = if any_options && was.is_empty() {
                        true
                    } else {
                        let kept = set_of(pm.get("options"))?;
                        was.iter().any(|w| !kept.iter().any(|k| eq(w, k)))
                    };
                    if !lost {
                        continue;
                    }
                    "선택지를 줄이려면 값까지 바꾸는 변환이 필요해요"
                }
            }
        };
        return Err(invalid_at(name, why));
    }
    Ok(())
}

fn plan_ok(props: &Value, cur: &[Value]) -> R<()> {
    let Value::List(props) = props else { return Err(reject("invalid_type")) };
    let mut live: Vec<String> = Vec::new();
    for p in props {
        let fine = matches!(p, Value::Dict(m) if routine_ok(m));
        if !fine {
            return Err(invalid(echoable_key(p)));
        }
        let label = norm_name(text(p, "label")?);
        let closed = ended(p)?;
        if !closed && live.contains(&label) {
            return Err(invalid(echoable_key(p)));
        }
        if !closed {
            live.push(label);
        }
    }
    for c in cur {
        let name = text(c, "name")?;
        if !props.iter().any(|p| text(p, "name").is_ok_and(|n| n == name)) {
            return Err(invalid(echoable_key(c)));
        }
    }
    Ok(())
}

fn key_number(name: &str) -> R<i64> {
    name.get(1..).and_then(|n| n.parse().ok()).ok_or(Fail::Crash("ValueError"))
}

fn next_key(props: &[Value]) -> R<String> {
    let mut top = 0;
    for p in props {
        top = top.max(key_number(text(p, "name")?)?);
    }
    Ok(format!("r{}", top + 1))
}

fn history_ok(props: &Value, cur: &[Value], today: &str) -> R<()> {
    let props = list_of(props)?;
    let was = |name: &str| cur.iter().rev().find(|c| text(c, "name").is_ok_and(|n| n == name));
    let mut owner: Vec<(String, &str)> = Vec::new();
    for c in cur {
        if !ended(c)? {
            owner.push((norm_name(text(c, "label")?), text(c, "name")?));
        }
    }
    let start = key_number(&next_key(cur)?)?;
    let mut fresh = Vec::new();
    for p in props {
        let name = text(p, "name")?;
        if was(name).is_none() {
            fresh.push(key_number(name)?);
        }
    }
    fresh.sort_unstable();
    for (i, n) in fresh.into_iter().enumerate() {
        if n != start + i as i64 {
            return Err(invalid_at(&format!("r{n}"), &format!("새 루틴 key 는 r{start} 부터 빈틈 없이 이어야 해요")));
        }
    }
    for p in props {
        let name = text(p, "name")?;
        let label = text(p, "label")?;
        let old = was(name);
        let plan = at(p, "plan")?;
        let moved = match old {
            Some(old) => !eq(plan, at(old, "plan")?),
            None => text(list_of(plan)?.last().ok_or(Fail::Crash("IndexError"))?, "from")? > today,
        };
        let holder = owner.iter().rev().find(|(l, _)| *l == norm_name(label)).map_or(name, |x| x.1);
        let renamed = match old {
            Some(old) => label != text(old, "label")?,
            None => true,
        };
        if moved || (renamed && holder != name) {
            return Err(invalid([("key".to_owned(), Value::str(name))].into_iter().collect()));
        }
    }
    Ok(())
}

fn line_at<'a>(plan: &'a [Value], day: &str) -> R<Option<&'a Value>> {
    for x in plan.iter().rev() {
        if text(x, "from")? <= day {
            return Ok(Some(x));
        }
    }
    Ok(None)
}

fn cells(prop: &Value, checked: &[&str], lo: &str, hi: &str, today: &str) -> R<Vec<Value>> {
    let date = |s: &str| iso_date(s).map(ordinal).ok_or(Fail::Crash("ValueError"));
    let (first_day, last_day) = (date(lo)?, date(hi)?);
    let plan = list_of(at(prop, "plan")?)?;
    let mut out = Vec::new();
    for n in first_day..=last_day {
        let day = iso_of(n);
        let line = line_at(plan, &day)?;
        let days = line.and_then(|l| dict_of(l).ok()?.get("days"));
        let cell = if checked.contains(&day.as_str()) {
            "done"
        } else {
            match days {
                None => "none",
                Some(days) if !list_of(days)?.contains(&Value::int(isoweekday(n).into())) => "free",
                Some(_) if day.as_str() < today => "missed",
                Some(_) => "due",
            }
        };
        out.push(Value::str(cell));
    }
    Ok(out)
}

fn find_routine<'a>(props: &'a [Value], key: Option<&str>, label: Option<&str>) -> R<&'a Value> {
    for p in props {
        let hit = match key {
            Some(key) if !key.is_empty() => text(p, "name")? == key,
            _ => label.is_some_and(|l| text(p, "label").is_ok_and(|x| norm_name(x) == norm_name(l))) && !ended(p)?,
        };
        if hit {
            return Ok(p);
        }
    }
    Err(reject("unknown_routine"))
}

fn routine_row(prop: &Value, today: &str) -> R {
    let plan = list_of(at(prop, "plan")?)?;
    let line = match line_at(plan, today)? {
        Some(line) => line,
        None => plan.first().ok_or(Fail::Crash("IndexError"))?,
    };
    let m = dict_of(line)?;
    Ok(Value::dict([
        ("key", at(prop, "name")?.clone()),
        ("label", at(prop, "label")?.clone()),
        ("days", m.get("days").cloned().unwrap_or(Value::List(Vec::new()))),
        ("state", m.get("state").cloned().unwrap_or(Value::str("active"))),
        ("since", at(line, "from")?.clone()),
    ]))
}

/// 틀과 오늘.
struct Frame {
    props: Vec<Value>,
    version: Option<Value>,
    today: String,
}

impl Frame {
    fn listing(&self) -> R<D> {
        let rows = self.props.iter().map(|p| routine_row(p, &self.today)).collect::<R<Vec<_>>>()?;
        Ok([("version".to_owned(), self.version.clone().unwrap_or(Value::Null)), ("routines".to_owned(), Value::List(rows))]
            .into_iter()
            .collect())
    }
}

/// `routine_edit`. 고친 목록과 고친 칸.
fn routine_edit(
    props: &[Value],
    op: &str,
    key: Option<&str>,
    label: Option<&str>,
    days: Option<&Value>,
    new_label: Option<&str>,
    today: &str,
) -> R<(Vec<Value>, Value)> {
    let target = if op == "add" { None } else { Some(find_routine(props, key, label)?) };
    if let Some(p) = target
        && ended(p)?
        && op != "remove"
    {
        return Err(reject("unknown_routine"));
    }
    let new_label = if op == "add" { label } else { new_label };
    if let Some(wanted) = new_label.filter(|l| !l.is_empty()) {
        for p in props {
            if target.is_some_and(|t| std::ptr::eq(t, p)) {
                continue;
            }
            if norm_name(text(p, "label")?) == norm_name(wanted) && !ended(p)? {
                return Err(reject("routine_exists"));
            }
        }
    }
    let mut prop = match target {
        Some(p) => dict_of(p)?.clone(),
        None => {
            let mut p = D::new();
            p.insert("name".into(), Value::Str(next_key(props)?));
            p.insert("format".into(), Value::str("select"));
            p.insert("options".into(), Value::List(vec![Value::str(CHECKED)]));
            p.insert("plan".into(), Value::List(Vec::new()));
            p
        }
    };
    let plan = list_of(prop.get("plan").ok_or(Fail::Crash("KeyError"))?)?.to_vec();
    let days_of = |d: &Value| Value::dict([("days", d.clone())]);
    let line: Option<Value> = match op {
        "add" => days.map(days_of),
        "set" => days.map(days_of),
        "pause" => Some(Value::dict([("state", Value::str("paused"))])),
        "resume" => {
            let known = match days.filter(|d| py::truthy(d)) {
                Some(d) => Some(d.clone()),
                None => plan.iter().rev().find_map(|x| dict_of(x).ok()?.get("days").cloned()),
            };
            match known.filter(py::truthy) {
                Some(d) => Some(days_of(&d)),
                None => {
                    let name = at(&Value::Dict(prop.clone()), "name")?.clone();
                    let Value::Str(name) = name else { return Err(Fail::Crash("TypeError")) };
                    let shown = py::str_of(prop.get("label").ok_or(Fail::Crash("KeyError"))?);
                    return Err(invalid_at(&name, &format!("{shown} 루틴은 다시 할 요일이 없어요. routine set 으로 요일을 정해 주세요")));
                }
            }
        }
        _ => Some(Value::dict([("state", Value::str("ended"))])),
    };
    let mut plan = plan;
    if let Some(line) = line {
        let mut kept = Vec::new();
        for x in &plan {
            if text(x, "from")? < today {
                kept.push(x.clone());
            }
        }
        let same = match kept.last() {
            Some(last) => {
                let mut tail = dict_of(last)?.clone();
                tail.shift_remove("from");
                dict_eq(&tail, dict_of(&line)?)
            }
            None => false,
        };
        if !same {
            let mut row = D::new();
            row.insert("from".into(), Value::str(today));
            row.extend(dict_of(&line)?.clone());
            kept.push(Value::Dict(row));
        }
        plan = kept;
    }
    let shown = match new_label.filter(|l| !l.is_empty()) {
        Some(l) => Value::str(l),
        None => prop.get("label").cloned().ok_or(Fail::Crash("KeyError"))?,
    };
    prop.insert("label".into(), shown);
    prop.insert("plan".into(), Value::List(plan));
    let edited = Value::Dict(prop);
    let mut out: Vec<Value> =
        props.iter().map(|p| if target.is_some_and(|t| std::ptr::eq(t, p)) { edited.clone() } else { p.clone() }).collect();
    if op == "add" {
        out.push(edited.clone());
    }
    Ok((out, edited))
}

fn field_label(prop: &Value) -> R {
    match dict_of(prop)?.get("label") {
        Some(l) if py::truthy(l) => Ok(l.clone()),
        _ => at(prop, "name").cloned(),
    }
}

fn daily_fields(props: &[Value]) -> R {
    let mut out = Vec::new();
    for p in props {
        if !dict_of(p)?.get("hidden").is_some_and(py::truthy) {
            out.push(Value::dict([("name", at(p, "name")?.clone()), ("label", field_label(p)?)]));
        }
    }
    Ok(Value::List(out))
}

/// 차례는 틀에서 온다. jsonb 는 props 의 키 차례를 지키지 않는다.
fn daily_body(fields: &[Value], props: &D) -> R<String> {
    let mut lines = Vec::new();
    for f in fields {
        if let Value::Str(name) = at(f, "name")?
            && let Some(v) = props.get(name)
        {
            lines.push(format!("- {}: {}", py::str_of(&field_label(f)?), py::str_of(v)));
        }
    }
    Ok(lines.join("\n"))
}

fn one_line_value(name: &str, v: &str) -> R<String> {
    if has_hidden(name, EMOJI_JOINERS) {
        return Err(bad("칸 이름에 제어 글자가 있음"));
    }
    let v = fold(v);
    if has_hidden(&v, EMOJI_JOINERS) {
        return Err(bad(format!("{name} 칸 값에 제어 글자가 있음")));
    }
    Ok(if visible(&v) { v } else { String::new() })
}

fn daily_merge(cur: &D, want: &[(String, String)], only_empty: bool) -> (D, D, Vec<String>) {
    let (mut merged, mut was, mut kept) = (cur.clone(), D::new(), Vec::new());
    for (k, v) in want {
        let old = cur.get(k).filter(|o| **o != Value::Null);
        if old.is_some_and(|o| o == &Value::str(v)) || (old.is_none() && v.is_empty()) {
            continue;
        }
        if only_empty && old.is_some() {
            kept.push(k.clone());
            continue;
        }
        if let Some(old) = old {
            was.insert(k.clone(), old.clone());
        }
        if v.is_empty() {
            merged.shift_remove(k);
        } else {
            merged.insert(k.clone(), Value::str(v));
        }
    }
    (merged, was, kept)
}

/// 식단처럼 칸에 더하기만 한다. 값은 쉼표로 이은 것들이고, 이미 있는 것은 두고 없는 것만 뒤에 붙인다. 지우거나 바꾸지 않는다.
/// 붙인 값이 [`DAILY_MAX`] 자를 넘으면 거절한다.
fn daily_add(cur: &D, want: &[(String, String)]) -> R<(D, D, Vec<String>)> {
    let (mut merged, mut was) = (cur.clone(), D::new());
    for (k, v) in want {
        let old = match cur.get(k) {
            Some(Value::Str(o)) => o.trim().to_owned(),
            _ => String::new(),
        };
        let have: Vec<&str> = old.split(',').map(str::trim).filter(|x| !x.is_empty()).collect();
        let more: Vec<&str> = meal_pieces(v).into_iter().filter(|x| !have.contains(x)).collect();
        if more.is_empty() {
            continue;
        }
        let value = if old.is_empty() { more.join(", ") } else { format!("{old}, {}", more.join(", ")) };
        if value.chars().count() > DAILY_MAX {
            return Err(bad(format!("{k} 칸은 {DAILY_MAX}자까지")));
        }
        if !old.is_empty() {
            was.insert(k.clone(), Value::Str(old));
        }
        merged.insert(k.clone(), Value::Str(value));
    }
    Ok((merged, was, Vec::new()))
}

/// 먹은 것 글을 쉼표로 나눈 것(앞뒤 빈칸 빼고, 빈 것과 겹친 것 빼고, 차례 그대로).
fn meal_pieces(v: &str) -> Vec<&str> {
    let mut out: Vec<&str> = Vec::new();
    for x in v.split(',').map(str::trim).filter(|x| !x.is_empty()) {
        if !out.contains(&x) {
            out.push(x);
        }
    }
    out
}

fn daily_day(day: Option<&str>) -> String {
    format!("to_char(coalesce({}::date, (now() at time zone core.tz())::date), 'YYYY-MM-DD')", lit_opt(day))
}

fn label_of(d: &D, k: &str) -> R<Option<String>> {
    let wrong = || bad(format!("{k} 는 1~40자이고 보이는 글자가 있으며 제어 글자가 없음"));
    match d.get(k) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Str(v)) if !has_hidden(v, "") => {
            let v = fold(v);
            if good_label(&v) { Ok(Some(v)) } else { Err(wrong()) }
        }
        Some(_) => Err(wrong()),
    }
}

impl App {
    async fn routine_type(&self) -> R<Frame> {
        let k = self
            .sj(&format!(
                "select jsonb_build_object('today', {}, 'type', (select jsonb_build_object('props', props, 'version', version) from core.types where name = {}))",
                daily_day(None),
                lit_str(ROUTINE)
            ))
            .await?;
        let today = text(&k, "today")?.to_owned();
        Ok(match at(&k, "type")? {
            Value::Null => Frame { props: Vec::new(), version: None, today },
            t => Frame { props: list_of(at(t, "props")?)?.to_vec(), version: Some(at(t, "version")?.clone()), today },
        })
    }

    #[allow(clippy::too_many_arguments)] // core.put_type 의 칸을 그대로 받는다
    async fn save_type(&self, w: &str, name: &str, kind: &str, subkinds: &str, statuses: &Value, props: &Value, ev: Option<&Value>) -> R {
        let ev = ev.map_or("null".to_owned(), py::str_of);
        let v = self
            .pg
            .scalar(&format!(
                "select core.put_type({w}, {}, {}, {subkinds}, {}, {}, {ev})",
                lit_str(name),
                lit_str(kind),
                jsonb(statuses),
                jsonb(props)
            ))
            .await?;
        int_of(&v)
    }

    pub async fn put_type(&self, d: D) -> R {
        let w = self.writer(&d)?;
        let name = need_str(&d, "name")?;
        let kind = need_str(&d, "kind")?;
        let empty = Value::List(Vec::new());
        let subkinds = d.get("subkinds").unwrap_or(&empty);
        if !matches!(subkinds, Value::List(items) if items.iter().all(|s| matches!(s, Value::Str(_)))) {
            return Err(bad("subkinds 는 문자열 목록"));
        }
        let props = d.get("props").unwrap_or(&empty);
        let ev = opt_int(&d, "expected_version")?;
        if name == ROUTINE {
            let frame = self.routine_type().await?;
            if let (Some(version), Some(ev)) = (&frame.version, ev)
                && !eq(version, &Value::int(ev.into()))
            {
                return Err(reject("version_conflict"));
            }
            if kind != "note" {
                return Err(reject("invalid_type"));
            }
            plan_ok(props, &frame.props)?;
            history_ok(props, &frame.props, &frame.today)?;
        } else if matches!(props, Value::List(items) if items.iter().any(|p| matches!(p, Value::Dict(m) if m.contains_key("plan")))) {
            return Err(reject("invalid_type"));
        }
        if kind == "note" && name != ROUTINE {
            let rows = self
                .pg
                .json(&format!(
                    "select coalesce((select props from core.types where name = {} and kind = 'note'), '[]'::jsonb) as props",
                    lit_str(name)
                ))
                .await?;
            let cur = at(list_of(&rows)?.first().ok_or(Fail::Crash("IndexError"))?, "props")?;
            frame_ok(props, list_of(cur)?)?;
        }
        let subkinds = engram_core::pg::lit(subkinds).map_err(Fail::Crash)?;
        let version = self
            .save_type(&w, name, kind, &subkinds, d.get("statuses").unwrap_or(&empty), props, ev.map(|e| Value::int(e.into())).as_ref())
            .await?;
        Ok(Value::dict([("name", Value::str(name)), ("version", version)]))
    }

    async fn last_days(&self, key: &str, version: &Value) -> R<Option<Value>> {
        let found = self
            .pg
            .scalar(&format!(
                "select p -> 'plan' -> -1 -> 'days' from core.type_events e, jsonb_array_elements(e.definition -> 'props') p \
                 where e.name = {} and e.version <= {} and p ->> 'name' = {} \
                 and (p -> 'plan' -> -1) ? 'days' order by e.version desc limit 1",
                lit_str(ROUTINE),
                py::str_of(version),
                lit_str(key)
            ))
            .await?;
        if found.is_empty() {
            return Ok(None);
        }
        engram_core::json::loads(&found).map(Some).map_err(|_| Fail::Crash("JSONDecodeError"))
    }

    pub async fn routine(&self, d: D) -> R {
        let w = self.writer(&d)?;
        let (op, key, days) = (d.get("op"), d.get("key"), d.get("days"));
        let ev = opt_int(&d, "expected_version")?;
        let (name, new_name) = (label_of(&d, "name")?, label_of(&d, "new_name")?);
        let op = match op {
            Some(Value::Str(op)) if matches!(op.as_str(), "add" | "set" | "pause" | "resume" | "remove") => op.as_str(),
            _ => return Err(bad("op 는 add, set, pause, resume, remove")),
        };
        let key = match key {
            None | Some(Value::Null) => None,
            Some(Value::Str(k)) if key_ok(k) => Some(k.as_str()),
            Some(_) => return Err(bad("key 는 r 다음 1~9자리 숫자")),
        };
        let days = days.filter(|v| **v != Value::Null);
        if days.is_some_and(|v| !good_days(v)) {
            return Err(bad("days 는 서로 다른 1~7, 하나 이상"));
        }
        let wrong = if op == "add" {
            name.is_none() || days.is_none() || key.is_some() || new_name.is_some()
        } else {
            key.is_none() == name.is_none() || (days.is_some() || new_name.is_some()) != (op == "set")
        };
        if wrong {
            return Err(bad(
                "add 는 name 과 days 가 꼭 있다. 다른 op 는 key 나 name 하나로 찾고, set 만 days 나 new_name 을 하나 이상 받는다",
            ));
        }
        let mut sorted = days.map(|v| {
            let mut items = list_of(v).map_or(Vec::new(), <[Value]>::to_vec);
            items.sort_by_key(|n| i128_of(n).unwrap_or(0));
            Value::List(items)
        });
        let wanted = ev.map(|e| Value::int(e.into()));
        let _held = self.routine_lock.lock().await;
        for attempt in 0..=RETRIES {
            let frame = self.routine_type().await?;
            let today = &frame.today;
            if let Some(ev) = &wanted
                && !frame.version.as_ref().is_some_and(|v| eq(v, ev))
            {
                return Err(Fail::Reject("version_conflict".into(), frame.listing()?));
            }
            if op == "resume" {
                let found = find_routine(&frame.props, key, name.as_deref())?;
                sorted = self.last_days(text(found, "name")?, frame.version.as_ref().ok_or(Fail::Crash("TypeError"))?).await?;
            }
            let (edited, prop) = routine_edit(&frame.props, op, key, name.as_deref(), sorted.as_ref(), new_name.as_deref(), today)?;
            let row = routine_row(&prop, today)?;
            if list_eq(&edited, &frame.props) {
                let version = frame.version.clone().ok_or(Fail::Crash("TypeError"))?;
                return Ok(Value::dict([("version", version), ("routine", row), ("noop", Value::Bool(true))]));
            }
            let edited = Value::List(edited);
            plan_ok(&edited, &frame.props)?;
            let empty = Value::List(Vec::new());
            match self.save_type(&w, ROUTINE, "note", "array[]::text[]", &empty, &edited, frame.version.as_ref()).await {
                Ok(v) => return Ok(Value::dict([("version", v), ("routine", row), ("noop", Value::Bool(false))])),
                Err(Fail::Reject(reason, _)) if reason == "version_conflict" => {
                    if ev.is_some() || attempt == RETRIES {
                        return Err(Fail::Reject(reason, self.routine_type().await?.listing()?));
                    }
                }
                Err(e) => return Err(e),
            }
        }
        Err(Fail::Crash("TypeError"))
    }

    pub async fn routines(&self, q: &Q) -> R {
        let lo = if q.contains_key("from") { Some(need_date(q, "from")?) } else { None };
        let hi = if q.contains_key("to") { Some(need_date(q, "to")?) } else { None };
        let k = self
            .sj(&format!(
                "select jsonb_build_object('today', k.today, 'from', k.lo, 'to', k.hi, 'type', \
                 (select jsonb_build_object('props', props, 'version', version) from core.types where name = {routine}), \
                 'notes', case when k.hi - k.lo between 0 and {top} then \
                 (select coalesce(jsonb_agg(jsonb_build_object('day', substr(d.source_key, 7, 10), 'props', i.props)), '[]') \
                 from core.documents d join core.items i on i.document_id = d.id \
                 where d.source_key in (select 'daily:' || to_char(k.lo + n, 'YYYY-MM-DD') || ':' || {routine} \
                 from generate_series(0, k.hi - k.lo) n) and core.item(i.id) ->> 'status' = 'active') end) \
                 from (select coalesce({lo}::date, t) lo, coalesce({hi}::date, t) hi, t today \
                 from (select (now() at time zone core.tz())::date t) x) k",
                routine = lit_str(ROUTINE),
                top = ROUTINE_DAYS - 1,
                lo = lit_opt(lo),
                hi = lit_opt(hi)
            ))
            .await?;
        let notes = at(&k, "notes")?;
        if notes == &Value::Null {
            return Err(bad(format!("from 은 to 보다 늦지 않고 기간은 {ROUTINE_DAYS}일까지")));
        }
        let mut checked: Vec<(&str, &str)> = Vec::new();
        for n in list_of(notes)? {
            for (key, v) in dict_of(at(n, "props")?)? {
                if v == &Value::str(CHECKED) {
                    checked.push((key, text(n, "day")?));
                }
            }
        }
        let (today, from, to) = (text(&k, "today")?, text(&k, "from")?, text(&k, "to")?);
        let t = at(&k, "type")?;
        let empty = Vec::new();
        let props = if t == &Value::Null { &empty[..] } else { list_of(at(t, "props")?)? };
        let mut rows = Vec::new();
        for p in props {
            let name = text(p, "name")?;
            let days: Vec<&str> = checked.iter().filter(|c| c.0 == name).map(|c| c.1).collect();
            let mut row = into_dict(routine_row(p, today)?)?;
            row.insert("cells".into(), Value::List(cells(p, &days, from, to, today)?));
            rows.push(Value::Dict(row));
        }
        let version = if t == &Value::Null { Value::Null } else { at(t, "version")?.clone() };
        Ok(Value::dict([
            ("today", Value::str(today)),
            ("from", Value::str(from)),
            ("to", Value::str(to)),
            ("version", version),
            ("routines", Value::List(rows)),
        ]))
    }

    /// (틀, 날)마다 노트 하나. 출처 키 daily:<날>:<틀> 원문이 만든 노트가 그날 노트다. 같은 값이면 아무것도 쓰지 않는다.
    pub async fn daily(self: &Arc<Self>, d: D) -> R {
        self.daily_in(d, false).await
    }

    /// 식단 넣기(`POST /meal`, meal 범위). 본문 {actor, slot, food, day?, text?, source_key?}. 그날 「식단」 노트의 끼니 칸(slot)에
    /// 먹은 것(food, 쉼표로 여럿)을 더한다. 이미 적힌 것은 두고, 지우거나 바꾸지 않는다. 노트가 없으면 만든다.
    /// 답은 {day, slot, added}뿐이다(added 가 거짓이면 이미 적혀 있었다). 그날 다른 끼니와 칸의 글은 싣지 않는다
    /// (바깥 앱이 넣기만 하고 읽지는 못하게). text(원문)가 없으면 「끼니 먹은 것」, source_key 가 없으면 이름표와 시각으로 만든다.
    pub async fn meal(self: &Arc<Self>, d: D) -> R {
        let actor = self.actor(&d)?.to_owned();
        let slot = need_str(&d, "slot")?.trim().to_owned();
        let food = meal_pieces(&one_line_value(&slot, need_str(&d, "food")?)?).join(", ");
        if food.is_empty() {
            return Err(bad("food 는 먹은 것 한 가지 이상"));
        }
        let given = |k: &str| match d.get(k) {
            None | Some(Value::Null) => Ok(None),
            Some(Value::Str(v)) if !v.trim().is_empty() => Ok(Some(v.clone())),
            Some(_) => Err(bad(format!("{k} 는 빈 글이 아닌 글"))),
        };
        let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |t| t.as_nanos());
        let key = given("source_key")?.unwrap_or_else(|| format!("{actor}:meal:{nanos}"));
        let said = given("text")?.unwrap_or_else(|| format!("{slot} {food}"));
        let mut call = D::new();
        call.insert("actor".into(), Value::str(&actor));
        call.insert("type".into(), Value::str(MEAL));
        call.insert("set".into(), Value::dict([(slot.as_str(), Value::str(&food))]));
        call.insert("source_key".into(), Value::Str(key));
        call.insert("text".into(), Value::Str(said));
        if let Some(day) = d.get("day") {
            call.insert("day".into(), day.clone());
        }
        let out = self.daily_in(call, true).await?;
        let day = match at(&out, "item")? {
            Value::Dict(it) => it.get("day").cloned().unwrap_or(Value::Null),
            _ => Value::Null,
        };
        let added = !py::truthy(at(&out, "noop")?);
        Ok(Value::dict([("day", day), ("slot", Value::Str(slot)), ("added", Value::Bool(added))]))
    }

    /// 새 「식단」 노트에 붙일 영역 이름들. 영역이 붙은 최근 식단 노트 30개 가운데 절반 이상에 붙은 영역이다(한 날만 따로 붙인
    /// 영역은 이어받지 않는다). 보관했거나 이름으로 그 영역이 풀리지 않으면 뺀다. 영역이 없다고 끼니 넣기가 거절되면 안 된다.
    async fn meal_areas(&self) -> R {
        self.sj(&format!(
            "with n as (select i.id from core.items i where i.kind = 'note' and i.type = {} \
             and exists (select 1 from core.links l where l.from_id = i.id and l.kind = 'area') order by i.id desc limit 30) \
             select coalesce(jsonb_agg(a.title order by a.id), '[]') from core.items a \
             where a.id in (select l.to_id from n join core.links l on l.from_id = n.id and l.kind = 'area' \
             group by l.to_id having count(*) * 2 >= (select count(*) from n)) \
             and (core.resolve_area(a.title) ->> 'id')::bigint = a.id",
            lit_str(MEAL)
        ))
        .await
    }

    /// `add` 면 칸에 더하기만 한다([`daily_add`], 식단). 아니면 칸 값을 갈아 끼운다([`daily_merge`]).
    async fn daily_in(self: &Arc<Self>, d: D, add: bool) -> R {
        let actor = self.actor(&d)?.to_owned();
        let typ = need_str(&d, "type")?.to_owned();
        let key = need_str(&d, "source_key")?.to_owned();
        let text_said = need_str(&d, "text")?.to_owned();
        let day = match d.get("day") {
            None | Some(Value::Null) => None,
            Some(v) => {
                let s = py::str_of(v);
                if iso_date(&s).is_none() {
                    return Err(bad("day 는 YYYY-MM-DD"));
                }
                Some(s)
            }
        };
        let raw = match d.get("set") {
            Some(Value::Dict(m)) if (1..=20).contains(&m.len()) && m.values().all(|v| matches!(v, Value::Str(_))) => m,
            _ => return Err(bad("set 은 칸 1~20개이고 값은 글")),
        };
        let mut want = Vec::with_capacity(raw.len());
        for (k, v) in raw {
            let Value::Str(v) = v else { continue };
            want.push((k.clone(), one_line_value(k, v)?));
        }
        let only_empty = d.get("only_empty").unwrap_or(&Value::Bool(false));
        if want.iter().any(|(_, v)| v.chars().count() > DAILY_MAX) || !matches!(only_empty, Value::Bool(_)) {
            return Err(bad(format!("값은 {DAILY_MAX}자까지, only_empty 는 true 또는 false")));
        }
        let only_empty = py::truthy(only_empty) && !add;
        let _held = self.daily_lock.lock().await;
        let found = self
            .pg
            .scalar(&format!(
                "select jsonb_build_object('day', k.day, 'today', {}, 'kind', t.kind, 'props', t.props, 'item', \
                 (select core.item(i.id) from core.documents d join core.items i on i.document_id = d.id \
                 where d.source_key = 'daily:' || k.day || ':' || t.name order by i.id limit 1)) \
                 from core.types t, (select {} as day) k where t.name = {}",
                daily_day(None),
                daily_day(day.as_deref()),
                lit_str(&typ)
            ))
            .await?;
        if found.is_empty() {
            return Err(reject("invalid_type"));
        }
        let t = engram_core::json::loads(&found).map_err(|_| Fail::Crash("JSONDecodeError"))?;
        if dict_of(&t)?.get("kind") != Some(&Value::str("note")) {
            return Err(reject("invalid_type"));
        }
        if typ == ROUTINE && text(&t, "day")? > text(&t, "today")? {
            return Err(bad("루틴 체크와 풀기는 오늘이나 지난날에만 함"));
        }
        let fields = list_of(at(&t, "props")?)?;
        let mut known = Vec::with_capacity(fields.len());
        for f in fields {
            known.push(at(f, "name")?);
        }
        if want.iter().any(|(k, _)| !known.contains(&&Value::str(k))) {
            return Err(reject("invalid_props"));
        }
        let mut out = D::new();
        out.insert("item".into(), Value::Null);
        out.insert("created".into(), Value::Bool(false));
        out.insert("noop".into(), Value::Bool(true));
        out.insert("replayed".into(), Value::Bool(false));
        out.insert("was".into(), Value::Dict(D::new()));
        out.insert("kept".into(), Value::List(Vec::new()));
        out.insert("fields".into(), daily_fields(fields)?);
        let mut it = at(&t, "item")?.clone();
        if it == Value::Null {
            let props: D = want.iter().filter(|(_, v)| !v.is_empty()).map(|(k, v)| (k.clone(), Value::str(v))).collect();
            if props.is_empty() {
                return Ok(Value::Dict(out));
            }
            let the_day = text(&t, "day")?;
            let areas = if typ == MEAL { self.meal_areas().await? } else { Value::List(Vec::new()) };
            let item = Value::dict([
                ("kind", Value::str("note")),
                ("type", Value::str(&typ)),
                ("title", Value::Str(format!("{typ} {the_day}"))),
                ("tags", Value::List(vec![Value::str(&typ)])),
                ("areas", areas),
                ("day", Value::str(the_day)),
                ("props", Value::Dict(props.clone())),
                ("body", Value::Str(daily_body(fields, &props)?)),
            ]);
            let call = Value::dict([
                ("actor", Value::str(&actor)),
                ("source_key", Value::Str(format!("daily:{the_day}:{typ}"))),
                ("said_by", Value::str("user")),
                ("text", Value::str(&text_said)),
                ("items", Value::List(vec![item])),
            ]);
            let made = self.capture(into_dict(call)?).await?;
            out.insert("item".into(), list_of(at(&made, "items")?)?.first().cloned().ok_or(Fail::Crash("IndexError"))?);
            out.insert("created".into(), Value::Bool(true));
            out.insert("noop".into(), Value::Bool(false));
            out.insert("replayed".into(), at(&made, "replayed")?.clone());
            return Ok(Value::Dict(out));
        }
        for attempt in 0..=RETRIES {
            let props = dict_of(at(&it, "props")?)?;
            let (merged, was, kept) = if add { daily_add(props, &want)? } else { daily_merge(props, &want, only_empty) };
            let cancelled = text(&it, "status").is_ok_and(|s| s == "cancelled");
            let unchanged = dict_eq(&merged, props);
            let revive = cancelled && if only_empty { !unchanged } else { want.iter().any(|(_, v)| !v.is_empty()) };
            let kept = crate::value::strings(kept);
            if unchanged && !revive {
                out.insert("item".into(), paged(it, 1)?);
                out.insert("kept".into(), kept);
                return Ok(Value::Dict(out));
            }
            let mut changes = D::new();
            let body = daily_body(fields, &merged)?;
            changes.insert("props".into(), Value::Dict(merged));
            changes.insert("body".into(), Value::Str(body));
            if revive {
                changes.insert("status".into(), Value::str("active"));
            }
            let call = Value::dict([
                ("actor", Value::str(&actor)),
                ("id", at(&it, "id")?.clone()),
                ("expected_version", at(&it, "version")?.clone()),
                ("changes", Value::Dict(changes)),
                ("source_key", Value::str(&key)),
                ("text", Value::str(&text_said)),
            ]);
            match self.update_item(into_dict(call)?).await {
                Ok(done) => {
                    out.insert("item".into(), at(&done, "item")?.clone());
                    out.insert("noop".into(), Value::Bool(false));
                    out.insert("replayed".into(), at(&done, "replayed")?.clone());
                    out.insert("was".into(), Value::Dict(was));
                    out.insert("kept".into(), kept);
                    return Ok(Value::Dict(out));
                }
                Err(Fail::Reject(reason, mut body)) if reason == "version_conflict" && attempt < RETRIES => {
                    it = body.shift_remove("item").ok_or(Fail::Crash("KeyError"))?;
                }
                Err(e) => return Err(e),
            }
        }
        Err(Fail::Crash("TypeError"))
    }

    pub async fn daily_read(&self, q: &Q) -> R {
        let typ = first(q, "type");
        let day = daily_day(if q.contains_key("day") { Some(need_date(q, "day")?) } else { None });
        let lit_typ = lit_opt(typ);
        let rows = self
            .sj(&format!(
                "select coalesce(jsonb_agg(core.item(i.id) || jsonb_build_object('fields', t.props) order by i.type, i.id), '[]') \
                 from core.documents d join core.items i on i.document_id = d.id join core.types t on t.name = i.type \
                 where starts_with(d.source_key, 'daily:' || {day} || ':') \
                 and ({lit_typ} is null or d.source_key = 'daily:' || {day} || ':' || {lit_typ})"
            ))
            .await?;
        let mut out = Vec::new();
        for r in list_of(&rows)? {
            out.push(Value::dict([
                ("id", at(r, "id")?.clone()),
                ("type", at(r, "type")?.clone()),
                ("title", at(r, "title")?.clone()),
                ("day", at(r, "day")?.clone()),
                ("version", at(r, "version")?.clone()),
                ("fields", daily_fields(list_of(at(r, "fields")?)?)?),
                ("props", at(r, "props")?.clone()),
            ]));
        }
        Ok(Value::List(out))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use engram_core::json::{dumps, loads};

    fn v(s: &str) -> Value {
        loads(s).unwrap()
    }

    fn routine(name: &str, label: &str, plan: &str) -> Value {
        v(&format!(r#"{{"name": "{name}", "label": "{label}", "format": "select", "options": ["했음"], "plan": {plan}}}"#))
    }

    #[test]
    fn cells_follow_the_plan() {
        // 10-05~10-11 한 주. 10-07 만 했고 오늘은 10-08 이다
        let p = routine("r1", "피아노", r#"[{"from": "2026-10-06", "days": [2, 3, 4, 7]}, {"from": "2026-10-10", "state": "paused"}]"#);
        let got = cells(&p, &["2026-10-07"], "2026-10-05", "2026-10-11", "2026-10-08").unwrap();
        assert_eq!(dumps(&Value::List(got), false, false), r#"["none", "missed", "done", "due", "free", "none", "none"]"#);
    }

    #[test]
    fn cells_match_the_python_test() {
        // 통합 시험(`tests/routine.rs`)의 R2 와 같은 값을 함수에서 바로 본다
        let p = routine(
            "r1",
            "피아노",
            r#"[{"from": "2026-10-05", "days": [1, 3]}, {"from": "2026-10-14", "state": "paused"}, {"from": "2026-10-17", "days": [6]}]"#,
        );
        let got = cells(&p, &["2026-10-07", "2026-10-15", "2026-10-18"], "2026-10-03", "2026-10-31", "2026-10-24").unwrap();
        let short: String = got
            .iter()
            .map(|c| match c {
                Value::Str(s) if s == "none" => 'n',
                Value::Str(s) if s == "missed" => 'm',
                Value::Str(s) if s == "free" => 'f',
                Value::Str(s) if s == "done" => 'd',
                _ => 'u',
            })
            .collect();
        assert_eq!(short, "nnmfdffffmfndnmdfffffuffffffu");
    }

    #[test]
    fn routine_shape() {
        assert!(routine_ok(dict_of(&routine("r1", "피아노", r#"[{"from": "2026-10-06", "days": [1]}]"#)).unwrap()));
        for (name, label, plan) in [
            ("r0", "a", r#"[{"from": "2026-10-06", "days": [1]}]"#),
            ("r1", "a  b", r#"[{"from": "2026-10-06", "days": [1]}]"#),
            ("r1", "a", "[]"),
            ("r1", "a", r#"[{"from": "2026-02-30", "days": [1]}]"#),
            ("r1", "a", r#"[{"from": "2026-10-06", "days": [1, 1]}]"#),
            ("r1", "a", r#"[{"from": "2026-10-06", "days": [8]}]"#),
            ("r1", "a", r#"[{"from": "2026-10-06", "days": [true]}]"#),
            ("r1", "a", r#"[{"from": "2026-10-06", "state": "x"}]"#),
            ("r1", "a", r#"[{"from": "2026-10-06", "days": [1]}, {"from": "2026-10-06", "days": [2]}]"#),
        ] {
            assert!(!routine_ok(dict_of(&routine(name, label, plan)).unwrap()), "{name} {label} {plan}");
        }
    }

    #[test]
    fn edits_keep_key_order_and_reuse_lines() {
        let today = "2026-10-10";
        let (out, row) = routine_edit(&[], "add", None, Some("물"), Some(&v("[1, 2]")), None, today).unwrap();
        assert_eq!(
            dumps(&row, false, false),
            r#"{"name": "r1", "format": "select", "options": ["했음"], "plan": [{"from": "2026-10-10", "days": [1, 2]}], "label": "물"}"#
        );
        let (again, _) = routine_edit(&out, "set", Some("r1"), None, Some(&v("[1, 2]")), None, "2026-10-11").unwrap();
        assert!(list_eq(&again, &out));
        assert!(
            matches!(routine_edit(&out, "pause", Some("r9"), None, None, None, today), Err(Fail::Reject(r, _)) if r == "unknown_routine")
        );
        assert!(
            matches!(routine_edit(&out, "add", None, Some("물"), Some(&v("[1]")), None, today), Err(Fail::Reject(r, _)) if r == "routine_exists")
        );
    }

    #[test]
    fn merges_like_python() {
        let cur = dict_of(&v(r#"{"a": "1", "b": "2"}"#)).unwrap().clone();
        let want = |rows: &[(&str, &str)]| rows.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect::<Vec<_>>();
        let (m, was, kept) = daily_merge(&cur, &want(&[("a", "9"), ("b", ""), ("c", "")]), false);
        assert_eq!(dumps(&Value::Dict(m), false, false), r#"{"a": "9"}"#);
        assert_eq!(dumps(&Value::Dict(was), false, false), r#"{"a": "1", "b": "2"}"#);
        assert!(kept.is_empty());
        let (m, _, kept) = daily_merge(&cur, &want(&[("a", "9"), ("c", "3")]), true);
        assert_eq!(dumps(&Value::Dict(m), false, false), r#"{"a": "1", "b": "2", "c": "3"}"#);
        assert_eq!(kept, vec!["a"]);
    }
}
