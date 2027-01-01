//! 외부 달력(구글, 아이클라우드)의 일정. 맥의 달력 앱을 읽는 `engram-calendar pull` 이 `<state_dir>/calendar.json` 에 남긴 것을
//! `/period` 의 일정 줄에 섞는다. 보여 주기만 한다: DB 에 넣지 않고 화면에서 고치는 칸도 없다. 고칠 것은 그 달력에서 고친다.
//!
//! 섞은 줄은 번호가 음수이고 `out`(달력 이름)과 `hue`(달력 색 1~6)가 있다. 구독 글(`/calendar.ics`)에는 섞지 않는다.

use std::io::ErrorKind;
use std::path::Path;

use indexmap::IndexMap;

use crate::date::{self, Date, Stamp, parse_stamp};
use crate::v::{R, Value, at, get, items, s_of, str_of, truthy};

/// 이보다 오래 새로 읽지 못했으면 일정 화면에 알린다. 읽기는 15분마다다(launchd 견본).
const STALE_MICROS: i64 = 3 * 3600 * 1_000_000;
/// 달력을 가르는 색의 수(page.css `.ca1`~`.ca6`). 더 많으면 처음 색부터 다시 쓴다.
const HUES: usize = 6;

/// 읽은 파일. 파일이 없으면(외부 달력을 쓰지 않으면) `None`, 있는데 못 읽으면 `Some(Null)` 이다.
pub fn load(state_dir: &Path) -> Option<Value> {
    let raw = match std::fs::read_to_string(state_dir.join("calendar.json")) {
        Ok(raw) => raw,
        Err(e) if e.kind() == ErrorKind::NotFound => return None,
        Err(_) => return Some(Value::Null),
    };
    let whole = |v: &Value| matches!((get(v, "calendars"), get(v, "events")), (Ok(Value::List(_)), Ok(Value::List(_))));
    Some(engram_core::json::loads(&raw).ok().filter(whole).unwrap_or(Value::Null))
}

/// 일정 화면에 적을 한 줄. 잘 읽고 있으면(또는 외부 달력을 쓰지 않으면) 빈 글이다.
pub fn late(file: Option<&Value>, now: Stamp) -> String {
    let Some(file) = file else { return String::new() };
    let read = match get(file, "read_at") {
        Ok(Value::Str(s)) => parse_stamp(s).map(|(t, _)| (t, s)),
        _ => None,
    };
    match read {
        None => "외부 달력을 읽지 못했어요.".to_owned(),
        Some((t, _)) if now.micros - t.micros <= STALE_MICROS => String::new(),
        Some((_, s)) => match date::here_of(s) {
            Some(w) => format!("외부 달력을 {}월 {}일 {}부터 읽지 못했어요.", w.date.m, w.date.d, w.hm()),
            None => "외부 달력을 읽지 못했어요.".to_owned(),
        },
    }
}

/// 파일의 일정 하나가 `lo`~`hi` 에 걸치는 날마다의 줄. 모양은 `/period` 의 일정 줄과 같다. 날짜를 못 읽는 줄은 없는 것으로 본다.
fn rows(ev: &Value, id: i128, hue: usize, tz: &Value, lo: Date, hi: Date) -> R<Vec<Value>> {
    let day_at = |k: &str| -> R<Option<Date>> { Ok(if let Value::Str(s) = get(ev, k)? { Date::parse(s) } else { None }) };
    let Some(first) = day_at("day")? else { return Ok(Vec::new()) };
    let last = day_at("end_day")?.filter(|d| *d > first).unwrap_or(first);
    let of = last.since(first) + 1;
    let mut row: IndexMap<String, Value> = IndexMap::new();
    for k in ["title", "day", "starts_at", "ends_at"] {
        row.insert(k.to_owned(), at(ev, k)?.clone());
    }
    row.insert("id".to_owned(), Value::int(id));
    row.insert("tz".to_owned(), tz.clone());
    row.insert("out".to_owned(), Value::Str(str_of(at(ev, "calendar")?)));
    row.insert("hue".to_owned(), Value::int(hue as i128));
    if of == 1 {
        return Ok(if lo <= first && first <= hi { vec![Value::Dict(row)] } else { Vec::new() });
    }
    row.insert("end_day".to_owned(), Value::Str(last.iso()));
    row.insert("of".to_owned(), Value::int(of.into()));
    let (from, to) = (first.max(lo), last.min(hi));
    Ok((0..=to.since(from))
        .map(|n| {
            let (on, mut row) = (from.plus(n), row.clone());
            row.insert("on".to_owned(), Value::Str(on.iso()));
            row.insert("nth".to_owned(), Value::int((on.since(first) + 1).into()));
            Value::Dict(row)
        })
        .collect())
}

/// `/period` 의 답에 `lo`~`hi` 의 외부 일정을 더한다. 더한 것이 있으면 줄을 날짜, 시작 시각 차례로 다시 세운다(이어지는 날과 종일이 먼저).
pub fn mix(mut period: Value, file: Option<&Value>, lo: Date, hi: Date) -> R<Value> {
    let Some(file) = file.filter(|f| truthy(f)) else { return Ok(period) };
    let (names, events, tz) = (items(at(file, "calendars")?)?, items(at(file, "events")?)?, get(file, "timezone")?);
    let mut more = Vec::new();
    for (i, ev) in events.iter().enumerate() {
        let hue = names.iter().position(|n| get(ev, "calendar").is_ok_and(|c| c == n)).unwrap_or(0) % HUES + 1;
        // 번호는 음수로, 파일의 차례가 그대로 남게 준다
        more.extend(rows(ev, i as i128 - events.len() as i128, hue, tz, lo, hi)?);
    }
    if let Value::Dict(p) = &mut period
        && !more.is_empty()
        && let Some(Value::List(all)) = p.get_mut("events")
    {
        all.extend(more);
        let key = |ev: &Value| -> R<(String, String)> {
            let (on, day) = (get(ev, "on")?, at(ev, "day")?);
            let cont = truthy(on) && on != day;
            let start = at(ev, "starts_at")?;
            Ok((
                s_of(if truthy(on) { on } else { day })?.to_owned(),
                if cont || !truthy(start) { String::new() } else { s_of(start)?.to_owned() },
            ))
        };
        let mut keyed = std::mem::take(all).into_iter().map(|ev| Ok((key(&ev)?, ev))).collect::<R<Vec<_>>>()?;
        keyed.sort_by(|a, b| a.0.cmp(&b.0));
        *all = keyed.into_iter().map(|x| x.1).collect();
    }
    Ok(period)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(s: &str) -> Value {
        engram_core::json::loads(s).unwrap()
    }

    #[test]
    fn mix_cuts_long_events_to_the_asked_days_and_keeps_the_order() {
        let file = read(
            r#"{"calendars": ["가", "나"], "timezone": "Asia/Seoul", "events": [
                {"calendar": "나", "title": "긴", "day": "2026-12-30", "end_day": "2027-01-03", "starts_at": "22:00:00", "ends_at": "06:00:00"},
                {"calendar": "가", "title": "아침", "day": "2027-01-02", "end_day": null, "starts_at": "08:00:00", "ends_at": null},
                {"calendar": "가", "title": "날짜가 이상함", "day": "2027-13-02", "end_day": null, "starts_at": null, "ends_at": null}]}"#,
        );
        let period = read(r#"{"events": [{"id": 5, "title": "내 일정", "day": "2027-01-02", "starts_at": "07:00:00", "ends_at": null}]}"#);
        let (lo, hi) = (Date::of("2027-01-01").unwrap(), Date::of("2027-01-02").unwrap());
        let got = mix(period.clone(), Some(&file), lo, hi).unwrap();
        let rows: Vec<String> = items(at(&got, "events").unwrap())
            .unwrap()
            .iter()
            .map(|r| ["title", "on", "nth", "of", "hue"].map(|k| str_of(get(r, k).unwrap())).join(" "))
            .collect();
        assert_eq!(rows, ["긴 2027-01-01 3 5 2", "긴 2027-01-02 4 5 2", "내 일정 None None None None", "아침 None None None 1"]);
        // 파일이 없거나 깨졌으면 손대지 않는다
        for none in [None, Some(&Value::Null)] {
            assert_eq!(mix(period.clone(), none, lo, hi).unwrap(), period);
        }
    }
}
