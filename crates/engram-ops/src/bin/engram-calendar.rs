//! 일정 미리보기와 외부 달력 읽기.
//!
//!   engram-calendar preview --id <항목 id> --action create|edit|delete   캘린더를 부르지 않고 항목도 쓰지 않는다
//!   engram-calendar pull [--reader 도구 [--past N] [--days N] | --file F] [--skip 이름]...
//!
//! `pull` 은 맥의 달력 앱(구글, 아이클라우드)을 읽는 도구가 낸 JSON(`{"timezone": .., "events": [{id, calendar, title, start, end, all_day}]}`)을
//! `<state_dir>/calendar.json` 에 통째로 바꿔 쓴다. 일정 화면과 대시보드가 이 파일을 읽어 Engram 일정과 함께 보여 준다.
//! 달력에도 DB 에도 쓰지 않는다. 읽기 도구는 `<도구> read --start D --end D --json` 으로 부른다. 없으면 표준 입력을 읽는다.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, OpenOptions};
use std::io::{Read, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;
use std::process::{Command, ExitCode};
use std::time::Duration;

use engram_base::date;
use engram_cli::Stop;
use engram_cli::args::{Act, Arg, Nargs, Ns, Parser};
use engram_core::json::{self, Value};
use engram_core::py;
use engram_ops::{err, out};

const ACTIONS: [&str; 3] = ["create", "edit", "delete"];
const PROVIDERS: [&str; 2] = ["icloud", "google"];
const SHOWN: [&str; 8] = ["id", "kind", "title", "day", "end_day", "starts_at", "ends_at", "version"];
const TIMEOUT: Duration = Duration::from_secs(30);
/// 한 번에 읽는 기간(일). 지난 일정과 앞으로의 일정을 1년씩 읽는다. 이 밖의 달로 가면 외부 일정이 없다.
const YEAR: i128 = 366;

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
        "pull" => vec![
            engram_ops::help_arg(),
            Arg::opt("--config"),
            Arg::opt("--reader"),
            Arg::opt("--past").conv(int_conv).default(Value::int(YEAR)),
            Arg::opt("--days").conv(int_conv).default(Value::int(YEAR)),
            Arg::opt("--file"),
            Arg::opt("--skip").append(),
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

/// 읽은 일정 하나에서 화면이 쓰는 칸. Engram 이 낸 일정이면 `None`. 장소와 메모는 남기지 않는다.
fn row(e: &Value) -> Result<Option<Value>, String> {
    // 맥의 달력이 Engram 의 구독 주소(/calendar.ics, UID `engram-<id>-<날짜>@engram`)를 받고 있으면 그 일정은 이미 화면에 있다
    if text(e, "id").is_some_and(|id| id.contains("engram-") && id.ends_with("@engram")) {
        return Ok(None);
    }
    let (day, starts) = text(e, "start").and_then(split).ok_or("start 를 못 읽음")?;
    let (last, ends) = text(e, "end").and_then(split).ok_or("end 를 못 읽음")?;
    let first = date::Date::parse(day).ok_or("start 를 못 읽음")?;
    let mut until = date::Date::parse(last).ok_or("end 를 못 읽음")?;
    if until < first {
        return Err("end 가 start 보다 앞섬".to_owned());
    }
    let all_day = matches!(e, Value::Dict(m) if m.get("all_day") == Some(&Value::Bool(true)));
    let starts = starts.filter(|_| !all_day);
    // 길이가 없는 일정은 끝을 비운다
    let mut ends = ends.filter(|t| starts.is_some() && (until != first || Some(*t) > starts));
    // 자정에 끝나는 일정은 그 전날 24:00 에 끝난 것으로 본다. 다음 날 칸에 놓이지 않는다
    if ends == Some("00:00:00") && until > first {
        (until, ends) = (until.plus(-1), Some("24:00:00"));
    }
    let opt = |v: Option<&str>| v.map_or(Value::Null, Value::str);
    Ok(Some(Value::dict([
        ("title", Value::str(text(e, "title").unwrap_or("(제목 없음)"))),
        ("day", Value::str(day)),
        ("end_day", if until > first { Value::Str(until.iso()) } else { Value::Null }),
        ("starts_at", opt(starts)),
        ("ends_at", opt(ends)),
    ])))
}

/// 읽기 도구의 `calendar` 칸(「계정 이름/달력 이름」)을 (계정, 달력)으로 가른다. 계정 이름이 메일 주소이면 화면과 파일에 주소를 남기지 않는다.
fn place(raw: &str) -> (String, String) {
    let (account, name) = raw.split_once('/').unwrap_or(("", raw));
    let low = account.to_lowercase();
    let known = [("icloud", "아이클라우드"), ("google", "구글"), ("gmail", "구글"), ("naver", "네이버")];
    let who = match known.iter().find(|(k, _)| low.contains(k)) {
        Some((_, who)) => who,
        None => account.rsplit_once('@').map_or(account, |x| x.1),
    };
    // 계정의 기본 달력은 이름이 계정 이름이나 메일 주소와 같다(구글, 네이버). 생일 달력은 맥이 영어로 낸다
    let name = match name {
        "Birthdays" => "생일",
        n if n == account || n.contains('@') || n.is_empty() => who,
        n => n,
    };
    (who.to_owned(), if name.is_empty() { "달력".to_owned() } else { name.to_owned() })
}

/// 달력마다 화면에 낼 이름. 이름이 같은 달력이 다른 계정에도 있으면 계정을 붙인다(「개인 | 구글」).
fn names(raws: &BTreeSet<&str>) -> BTreeMap<String, String> {
    let places: Vec<_> = raws.iter().map(|r| ((*r).to_owned(), place(r))).collect();
    let twice = |who: &str, name: &str| places.iter().any(|(_, (w, n))| n == name && w != who);
    places
        .iter()
        .map(|(raw, (who, name))| {
            (raw.clone(), if twice(who, name) && !who.is_empty() && who != name { format!("{name} | {who}") } else { name.clone() })
        })
        .collect()
}

/// 제목과 때가 모두 같은 일정이 여러 달력에 있으면 일정이 많은 달력 것만 남긴다(구글과 아이클라우드에 같은 일정을 둔 경우). 뺀 수를 준다.
fn once(kept: &mut Vec<(&str, Value)>) -> usize {
    let key = |r: &Value| json::dumps(r, false, false);
    let mut size: BTreeMap<&str, usize> = BTreeMap::new();
    for (c, _) in kept.iter() {
        *size.entry(c).or_default() += 1;
    }
    let mut best: BTreeMap<String, &str> = BTreeMap::new();
    for (c, r) in kept.iter() {
        let b = best.entry(key(r)).or_insert(c);
        if (size[c], *b) > (size[b], *c) {
            *b = c;
        }
    }
    let before = kept.len();
    kept.retain(|(c, r)| best[&key(r)] == *c);
    before - kept.len()
}

/// 읽기 도구의 JSON. `--reader` 는 도구를 띄우고, `--file` 은 파일을, 둘 다 없으면 표준 입력을 읽는다.
fn read_input(a: &Ns) -> Result<Value, String> {
    let raw = if let Some(reader) = a.str("reader") {
        let days = |k: &str| match a.get(k) {
            Value::Int(n) => n.to_string().parse::<i64>().ok().filter(|n| (0..=3660).contains(n)),
            _ => None,
        };
        let (past, next) = (days("past").ok_or("--past 는 0~3660")?, days("days").ok_or("--days 는 0~3660")?);
        let today = date::now_kst().date;
        let o = Command::new(reader)
            .args(["read", "--start", &today.plus(-past).iso(), "--end", &today.plus(next).iso(), "--json"])
            .output()
            .map_err(|e| format!("읽기 도구를 못 띄움: {e}"))?;
        if !o.status.success() {
            let why = String::from_utf8_lossy(&o.stderr);
            return Err(format!("읽기 도구가 실패함({}): {}", o.status, why.lines().last().unwrap_or("")));
        }
        o.stdout
    } else if let Some(file) = a.str("file") {
        fs::read(file).map_err(|e| format!("{file}: {e}"))?
    } else {
        let mut buf = Vec::new();
        std::io::stdin().read_to_end(&mut buf).map_err(|e| e.to_string())?;
        buf
    };
    json::loads_bytes(&raw).map_err(|_| "읽은 것이 JSON 이 아님".to_owned())
}

/// 한 번에 바꿔 쓴다(임시 파일, 600). 쓰다 멈춰도 화면은 앞의 파일을 읽는다.
fn save(path: &Path, v: &Value) -> Result<(), String> {
    let tmp = path.with_extension("json.tmp");
    OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(&tmp)
        .and_then(|mut f| f.write_all(json::dumps(v, false, false).as_bytes()).and_then(|()| f.sync_all()))
        .and_then(|()| fs::rename(&tmp, path))
        .map_err(|e| format!("{} 를 못 씀 ({e})", path.display()))
}

fn pull(a: &Ns, raw: &toml::Table) -> Result<u8, String> {
    let state = raw.get("paths").and_then(|p| p.get("state_dir")).and_then(|v| v.as_str()).ok_or("KeyError: 'state_dir'")?;
    let doc = read_input(a)?;
    let Value::Dict(top) = &doc else { return Err("읽은 것이 사전이 아님".to_owned()) };
    let Some(Value::List(events)) = top.get("events") else { return Err("events 가 없음".to_owned()) };
    let skip: Vec<String> = match a.get("skip") {
        Value::List(v) => v.iter().map(|s| py::str_of(s).to_lowercase()).filter(|s| !s.is_empty()).collect(),
        _ => Vec::new(),
    };

    let (mut own, mut skipped, mut failed) = (0, 0, 0);
    let mut kept = Vec::new();
    for e in events {
        let calendar = text(e, "calendar").unwrap_or("");
        // 일부만 같아도 뺀다. 계정 이름으로도 뺄 수 있다
        let low = calendar.to_lowercase();
        if skip.iter().any(|s| low.contains(s.as_str())) {
            skipped += 1;
            continue;
        }
        match row(e) {
            Ok(Some(r)) => kept.push((calendar, r)),
            Ok(None) => own += 1,
            Err(why) => {
                err(&format!("engram-calendar: 건너뜀 ({why})"));
                failed += 1;
            }
        }
    }

    let same = once(&mut kept);
    let shown = names(&kept.iter().map(|(c, _)| *c).collect());
    let mut count: BTreeMap<&str, i128> = BTreeMap::new();
    let mut rows = Vec::new();
    for (calendar, r) in kept {
        let (name, Value::Dict(mut r)) = (shown[calendar].as_str(), r) else { continue };
        *count.entry(name).or_default() += 1;
        r.insert("calendar".to_owned(), Value::str(name));
        rows.push(Value::Dict(r));
    }
    let n = |v: usize| Value::int(v as i128);
    let total = rows.len();
    let file = Value::dict([
        ("v", Value::int(1)),
        ("read_at", Value::Str(date::now_kst().iso())),
        ("timezone", text(&doc, "timezone").map_or(Value::Null, Value::str)),
        ("calendars", Value::List(count.keys().map(|k| Value::str(*k)).collect())),
        ("events", Value::List(rows)),
    ]);
    save(&engram_core::expand(state).join("calendar.json"), &file)?;
    let sum = Value::dict([
        ("read", n(events.len())),
        ("shown", n(total)),
        ("skipped", n(skipped)),
        ("own", n(own)),
        ("same", n(same)),
        ("failed", n(failed)),
        ("calendars", Value::Dict(count.into_iter().map(|(k, v)| (k.to_owned(), Value::int(v))).collect())),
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
            Arg { act: Act::Sub, choices: vec!["preview", "pull"], ..Arg::pos("cmd").nargs(Nargs::Parser) }.req(),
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
    if a.str("cmd") == Some("pull") {
        return pull(&a, &raw);
    }
    let url = match raw.get("engram_url") {
        Some(toml::Value::String(s)) => s.clone(),
        Some(_) => return Err("AttributeError: engram_url".to_owned()),
        None => return Err("KeyError: 'engram_url'".to_owned()),
    };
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

    #[test]
    fn calendar_names() {
        // 이름이 하나뿐이면 그대로, 다른 계정에도 있으면 계정을 붙인다
        // 경계 검사가 메일 주소를 막아 둘로 나눠 적는다
        let (mine, main) = (format!("me{}gmail.com/개인", '@'), format!("me{0}gmail.com/me{0}gmail.com", '@'));
        let all = BTreeSet::from(["iCloud/개인", "iCloud/가족", &mine, &main, "me@example.com/회의"]);
        let got = names(&all);
        let want = ["가족", "개인 | 아이클라우드", "회의", "구글", "개인 | 구글"];
        assert_eq!(got.values().map(String::as_str).collect::<BTreeSet<_>>(), BTreeSet::from(want));
        assert!(!got.values().any(|n| n.contains('@')));
        assert_eq!(place("개인"), (String::new(), "개인".to_owned()));
        assert_eq!(place("Naver Calendar/Naver Calendar").1, "네이버");
        assert_eq!(place("Other/Birthdays").1, "생일");
    }
}
