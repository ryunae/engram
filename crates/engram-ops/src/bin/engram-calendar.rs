//! 일정 미리보기와 캘린더 읽기.
//!
//!   engram-calendar preview --id <항목 id> --action create|edit|delete   캘린더를 부르지 않고 항목도 쓰지 않는다
//!   engram-calendar import --actor A [--reader 도구 [--days N] | --file F] [--area 영역] [--dry-run]
//!
//! `import` 는 맥 캘린더를 읽는 도구가 낸 JSON(`{"timezone": .., "events": [{id, title, start, end, all_day, occurrence?}]}`)을
//! Engram 일정으로 넣는다. 캘린더에는 쓰지 않는다. 같은 일정은 출처 키 `calendar:<id>[:<회차 날짜>]` 로 한 번만 만들고,
//! 제목·날짜·시각이 달라졌으면 그 칸만 고친다. 읽기 도구는 `<도구> read --days N --json` 으로 부른다. 없으면 표준 입력을 읽는다.

use std::io::Read;
use std::process::{Command, ExitCode};
use std::time::Duration;

use engram_cli::args::{Act, Arg, Nargs, Ns, Parser};
use engram_cli::{Status, Stop};
use engram_core::json::{self, Value};
use engram_core::pg::lit_str;
use engram_core::py;
use engram_ops::pg::Pg;
use engram_ops::{err, out};

const ACTIONS: [&str; 3] = ["create", "edit", "delete"];
const PROVIDERS: [&str; 2] = ["icloud", "google"];
const SHOWN: [&str; 8] = ["id", "kind", "title", "day", "end_day", "starts_at", "ends_at", "version"];
const TIMEOUT: Duration = Duration::from_secs(30);
/// 캘린더 값을 따라가는 칸. 본문·태그·영역·연결은 Engram 에서 붙인 그대로 둔다.
const MIRRORED: [&str; 5] = ["title", "day", "end_day", "starts_at", "ends_at"];

fn int_conv(s: &str) -> Result<Value, String> {
    py::parse_int(s).map(Value::Int).ok_or_else(|| format!("invalid int value: {}", py::repr(&Value::str(s))))
}

fn hold(ids: &[Value], provider: &str, action: &str, family: bool, kinds: &[Value]) -> Value {
    let why = if !PROVIDERS.contains(&provider)
        || !ACTIONS.contains(&action)
        || ids.is_empty()
        || kinds.len() != ids.len()
        || kinds.iter().any(|k| !matches!(k, Value::Str(s) if s == "event"))
    {
        "refused"
    } else if family || ids.len() > 1 || matches!(action, "edit" | "delete") {
        "needs_confirm"
    } else if action == "create" && provider == "icloud" {
        "unconfirmed"
    } else {
        "refused"
    };
    Value::dict([
        ("held", Value::Bool(true)),
        ("reason", Value::str(why)),
        ("provider", Value::str(provider)),
        ("action", Value::str(action)),
        ("family", Value::Bool(family)),
        ("ids", Value::List(ids.to_vec())),
    ])
}

fn sub_parser(prog: &str, name: &str) -> Option<Parser> {
    let args = match name {
        "preview" => vec![
            engram_ops::help_arg(),
            Arg::opt("--config"),
            Arg::opt("--id").conv(int_conv).append().req(),
            Arg::opt("--provider").default(Value::str("icloud")).choices(&PROVIDERS),
            Arg::opt("--action").req().choices(&ACTIONS),
            Arg::flag("--family"),
        ],
        "import" => vec![
            engram_ops::help_arg(),
            Arg::opt("--config"),
            Arg::opt("--actor").req(),
            Arg::opt("--reader"),
            Arg::opt("--days").conv(int_conv).default(Value::int(30)),
            Arg::opt("--file"),
            Arg::opt("--area"),
            Arg::flag("--dry-run"),
        ],
        _ => return None,
    };
    Some(Parser { prog: format!("{prog} {name}"), about: "", args, sub: None })
}

fn text<'a>(e: &'a Value, k: &str) -> Option<&'a str> {
    match e {
        Value::Dict(m) => match m.get(k) {
            Some(Value::Str(s)) if !s.is_empty() => Some(s),
            _ => None,
        },
        _ => None,
    }
}

/// `YYYY-MM-DD` 또는 `YYYY-MM-DDTHH:MM:SS+09:00` 을 (날짜, 시각)으로 가른다. 모양만 본다. 값은 API 가 다시 본다.
fn split(at: &str) -> Option<(&str, Option<&str>)> {
    match at.len() {
        10 => Some((at, None)),
        _ if at.as_bytes().get(10) == Some(&b'T') => Some((at.get(..10)?, Some(at.get(11..19)?))),
        _ => None,
    }
}

/// 읽은 일정 하나의 (출처 키, 따라갈 칸). Engram 이 낸 일정이면 `None`.
fn want(e: &Value) -> Result<Option<(String, Value)>, String> {
    let id = text(e, "id").ok_or("id 가 없음")?;
    // 맥 캘린더가 Engram 의 구독 주소(/calendar.ics, UID `engram-<id>-<날짜>@engram`)를 받고 있으면 그 일정은 다시 들이지 않는다
    if id.contains("engram-") && id.ends_with("@engram") {
        return Ok(None);
    }
    let (day, starts) = text(e, "start").and_then(split).ok_or("start 를 못 읽음")?;
    let (last, ends) = text(e, "end").and_then(split).ok_or("end 를 못 읽음")?;
    let all_day = matches!(e, Value::Dict(m) if m.get("all_day") == Some(&Value::Bool(true)));
    let starts = starts.filter(|_| !all_day);
    // 같은 날에 시작보다 늦지 않은 끝은 Engram 이 받지 않는다(invalid_event_range). 길이가 없는 일정은 끝을 비운다
    let ends = ends.filter(|t| !all_day && starts.is_some() && (last != day || Some(*t) > starts));
    let opt = |v: Option<&str>| v.map_or(Value::Null, Value::str);
    let key = match text(e, "occurrence") {
        Some(o) => format!("calendar:{id}:{o}"),
        None => format!("calendar:{id}"),
    };
    Ok(Some((
        key,
        Value::dict([
            ("title", Value::str(text(e, "title").unwrap_or("(제목 없음)"))),
            ("day", Value::str(day)),
            ("end_day", opt((last != day).then_some(last))),
            ("starts_at", opt(starts)),
            ("ends_at", opt(ends)),
        ]),
    )))
}

/// 읽기 도구의 JSON. `--reader` 는 도구를 띄우고, `--file` 은 파일을, 둘 다 없으면 표준 입력을 읽는다.
fn read_input(a: &Ns) -> Result<Value, String> {
    let raw = if let Some(reader) = a.str("reader") {
        let o = Command::new(reader)
            .args(["read", "--days", &py::str_of(a.get("days")), "--json"])
            .output()
            .map_err(|e| format!("읽기 도구를 못 띄움: {e}"))?;
        if !o.status.success() {
            let why = String::from_utf8_lossy(&o.stderr);
            return Err(format!("읽기 도구가 실패함({}): {}", o.status, why.lines().last().unwrap_or("")));
        }
        o.stdout
    } else if let Some(file) = a.str("file") {
        std::fs::read(file).map_err(|e| format!("{file}: {e}"))?
    } else {
        let mut buf = Vec::new();
        std::io::stdin().read_to_end(&mut buf).map_err(|e| e.to_string())?;
        buf
    };
    json::loads_bytes(&raw).map_err(|_| "읽은 것이 JSON 이 아님".to_owned())
}

/// 쓰기 하나. 거절(4xx·5xx 답)은 그 일정만 실패로 세고 다음으로 간다. 닿지 않거나 늦으면 거기서 멈춘다.
fn write(url: &str, method: &str, path: &str, body: &Value) -> Result<Result<Value, String>, Stop> {
    match engram_cli::http::call(url, method, path, Some(json::dumps(body, false, false).as_bytes()), TIMEOUT) {
        Ok(v) => Ok(Ok(v)),
        Err(Stop::Api(Status::Code(c), body)) => Ok(Err(format!("{c} {}", engram_cli::render::reason(&body).unwrap_or_default()))),
        Err(e) => Err(e),
    }
}

fn import(a: &Ns, raw: &toml::Table, url: &str) -> Result<u8, String> {
    let actor = a.str("actor").unwrap_or("");
    let dry = a.on("dry_run");
    let doc = read_input(a)?;
    let Value::Dict(top) = &doc else { return Err("읽은 것이 사전이 아님".to_owned()) };
    let Some(Value::List(events)) = top.get("events") else { return Err("events 가 없음".to_owned()) };
    let tz = text(&doc, "timezone");

    let (mut own, mut failed) = (0, 0);
    let mut wants = Vec::new();
    for e in events {
        match want(e) {
            Ok(Some(w)) => wants.push(w),
            Ok(None) => own += 1,
            Err(why) => {
                err(&format!("engram-calendar: 건너뜀 ({why})"));
                failed += 1;
            }
        }
    }

    // 이미 넣은 일정. 출처 키는 (actor, source_key) 로 하나뿐이라 같은 이름표로 넣은 것만 본다.
    // Engram 에서 지운(purge) 일정은 원문도 같이 지워져 여기 없다. 캘린더에 남아 있으면 다시 만들어진다.
    let mut known = indexmap::IndexMap::new();
    if !wants.is_empty() {
        let keys: Vec<String> = wants.iter().map(|(k, _)| lit_str(k)).collect();
        let rows = Pg::new(raw, None)
            .map_err(|e| e.to_string())?
            .json(&format!(
                "select d.source_key as key, core.item(i.id) as item from core.documents d \
                 join core.items i on i.document_id = d.id where d.actor = {} and d.source_key in ({})",
                lit_str(actor),
                keys.join(", ")
            ))
            .map_err(|e| e.to_string())?;
        if let Value::List(rows) = rows {
            for r in rows {
                if let Value::Dict(mut r) = r
                    && let (Some(Value::Str(k)), Some(Value::Dict(it))) = (r.shift_remove("key"), r.shift_remove("item"))
                {
                    known.insert(k, it);
                }
            }
        }
    }

    let (mut created, mut updated, mut same) = (0, 0, 0);
    for (key, fields) in &wants {
        let Value::Dict(f) = fields else { continue };
        let (method, path, body) = match known.get(key) {
            None => {
                let mut item: indexmap::IndexMap<String, Value> =
                    f.iter().filter(|(_, v)| **v != Value::Null).map(|(k, v)| (k.clone(), v.clone())).collect();
                item.insert("kind".to_owned(), Value::str("event"));
                // 읽기 도구의 시각대. Engram 시각대와 같으면 API 가 비운다. 고칠 때는 건드리지 않는다
                if let Some(tz) = tz.filter(|_| f["starts_at"] != Value::Null) {
                    item.insert("tz".to_owned(), Value::str(tz));
                }
                if let Some(area) = a.str("area") {
                    item.insert("areas".to_owned(), Value::List(vec![Value::str(area)]));
                }
                let body = Value::dict([
                    ("actor", Value::str(actor)),
                    ("source_key", Value::str(key)),
                    ("said_by", Value::str("bot")),
                    ("text", Value::Str(format!("캘린더에서 읽음: {}", py::str_of(&f["title"])))),
                    ("items", Value::List(vec![Value::Dict(item)])),
                ]);
                ("POST", "/capture", body)
            }
            Some(it) => {
                let changes: indexmap::IndexMap<String, Value> = MIRRORED
                    .iter()
                    .filter(|k| it.get(**k).unwrap_or(&Value::Null) != &f[**k])
                    .map(|k| ((*k).to_owned(), f[*k].clone()))
                    .collect();
                if changes.is_empty() {
                    same += 1;
                    continue;
                }
                let body = Value::dict([
                    ("actor", Value::str(actor)),
                    ("id", it.get("id").cloned().unwrap_or(Value::Null)),
                    ("expected_version", it.get("version").cloned().unwrap_or(Value::Null)),
                    ("changes", Value::Dict(changes)),
                ]);
                ("PUT", "/item", body)
            }
        };
        let made = method == "POST";
        if !dry {
            match write(url, method, path, &body) {
                // 그새 다른 실행이 같은 것을 넣었으면 API 가 새로 만들지 않고 replayed 로 답한다
                Ok(Ok(Value::Dict(d))) if d.get("replayed") == Some(&Value::Bool(true)) => {
                    same += 1;
                    continue;
                }
                Ok(Ok(_)) => {}
                Ok(Err(why)) => {
                    err(&format!("engram-calendar: {key} 실패 ({why})"));
                    failed += 1;
                    continue;
                }
                Err(Stop::Api(status, _)) => {
                    let (code, text) = status.exit();
                    err(&format!("engram-calendar: {text}"));
                    return Ok(code as u8);
                }
                Err(Stop::Crash(e) | Stop::Input(e) | Stop::Say(e)) => return Err(e),
            }
        }
        if made {
            created += 1;
        } else {
            updated += 1;
        }
    }
    let n = |v: usize| Value::int(v as i128);
    let sum = Value::dict([
        ("read", n(events.len())),
        ("created", n(created)),
        ("updated", n(updated)),
        ("same", n(same)),
        ("own", n(own)),
        ("failed", n(failed)),
        ("dry_run", Value::Bool(dry)),
    ]);
    out(&json::dumps(&sum, false, false));
    Ok(u8::from(failed > 0))
}

fn run() -> Result<u8, String> {
    let p = Parser {
        prog: "engram-calendar".to_owned(),
        about: "",
        args: vec![
            engram_ops::help_arg(),
            Arg { act: Act::Sub, choices: vec!["preview", "import"], ..Arg::pos("cmd").nargs(Nargs::Parser) }.req(),
        ],
        sub: Some(sub_parser),
    };
    let a = match engram_ops::parse(&p, &engram_ops::args()) {
        Ok(a) => a,
        Err(code) => return Ok(code as u8),
    };
    let config = a
        .str("config")
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .or_else(|| std::env::var("ENGRAM_CONFIG").ok().filter(|s| !s.is_empty()));
    let raw =
        engram_core::pyos::load_config(config.as_deref().unwrap_or(engram_cli::commands::DEFAULT_CONFIG)).map_err(|e| e.to_string())?;
    let url = match raw.get("engram_url") {
        Some(toml::Value::String(s)) => s.clone(),
        Some(_) => return Err("AttributeError: engram_url".to_owned()),
        None => return Err("KeyError: 'engram_url'".to_owned()),
    };
    if a.str("cmd") == Some("import") {
        if let Some(dir) = raw.get("token_dir").and_then(|v| v.as_str()).filter(|d| !d.is_empty()) {
            let _ = engram_cli::http::TOKEN_DIR.set(engram_core::expand(dir));
        }
        return import(&a, &raw, &url);
    }
    let ids = match a.get("id") {
        Value::List(ids) => ids.clone(),
        _ => Vec::new(),
    };
    let mut items = Vec::new();
    for i in &ids {
        match engram_cli::http::call(&url, "GET", &format!("/item?id={}", py::str_of(i)), None, TIMEOUT) {
            Ok(it) => items.push(it),
            Err(Stop::Api(status, body)) => {
                let (code, text) = status.exit();
                let why = engram_cli::render::reason(&body).map_err(|_| "TypeError: reason".to_owned())?;
                err(&format!("engram-calendar: {text} ({})", if why.is_empty() { status.text() } else { why }));
                return Ok(code as u8);
            }
            Err(Stop::Crash(e) | Stop::Input(e) | Stop::Say(e)) => return Err(e),
        }
    }
    let kind_of = |it: &Value| -> Result<Value, String> {
        match it {
            Value::Dict(m) => Ok(m.get("kind").cloned().unwrap_or(Value::Null)),
            _ => Err("AttributeError: 'get'".to_owned()),
        }
    };
    let kinds = items.iter().map(kind_of).collect::<Result<Vec<_>, _>>()?;
    let mut held = hold(&ids, a.str("provider").unwrap_or(""), a.str("action").unwrap_or(""), a.on("family"), &kinds);
    let shown: Vec<Value> = items
        .iter()
        .map(|it| match it {
            Value::Dict(m) => Value::Dict(SHOWN.iter().map(|k| ((*k).to_owned(), m.get(*k).cloned().unwrap_or(Value::Null))).collect()),
            _ => Value::Null,
        })
        .collect();
    if let Value::Dict(m) = &mut held {
        m.insert("items".to_owned(), Value::List(shown));
    }
    out(&json::dumps(&held, false, false));
    Ok(0)
}

fn main() -> ExitCode {
    match run() {
        Ok(code) => ExitCode::from(code),
        Err(e) => {
            err(&format!("engram-calendar: {e}"));
            ExitCode::from(1)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reasons() {
        let ev = || vec![Value::str("event")];
        let why = |ids: usize, provider: &str, action: &str, family: bool, kinds: Vec<Value>| {
            let ids: Vec<Value> = (0..ids).map(|i| Value::int(i as i128)).collect();
            json::dumps(&hold(&ids, provider, action, family, &kinds), false, false)
        };
        assert!(why(1, "icloud", "create", false, ev()).contains("\"unconfirmed\""));
        assert!(why(1, "icloud", "create", true, ev()).contains("\"needs_confirm\""));
        assert!(why(2, "icloud", "create", false, vec![Value::str("event"), Value::str("event")]).contains("\"needs_confirm\""));
        assert!(why(1, "icloud", "edit", false, ev()).contains("\"needs_confirm\""));
        assert!(why(1, "google", "create", false, ev()).contains("\"refused\""));
        assert!(why(0, "icloud", "create", false, vec![]).contains("\"refused\""));
        assert!(why(1, "icloud", "create", false, vec![Value::str("task")]).contains("\"refused\""));
    }
}
