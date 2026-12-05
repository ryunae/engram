//! 일정 미리보기. 캘린더를 부르지 않고 항목도 쓰지 않는다.

use std::process::ExitCode;
use std::time::Duration;

use engram_cli::Stop;
use engram_cli::args::{Act, Arg, Nargs, Parser};
use engram_core::json::{self, Value};
use engram_core::py;
use engram_ops::{err, out};

const ACTIONS: [&str; 3] = ["create", "edit", "delete"];
const PROVIDERS: [&str; 2] = ["icloud", "google"];
const SHOWN: [&str; 8] = ["id", "kind", "title", "day", "end_day", "starts_at", "ends_at", "version"];
const TIMEOUT: Duration = Duration::from_secs(30);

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

fn preview_parser(prog: &str, name: &str) -> Option<Parser> {
    (name == "preview").then(|| Parser {
        prog: format!("{prog} preview"),
        about: "",
        args: vec![
            engram_ops::help_arg(),
            Arg::opt("--config"),
            Arg::opt("--id").conv(int_conv).append().req(),
            Arg::opt("--provider").default(Value::str("icloud")).choices(&PROVIDERS),
            Arg::opt("--action").req().choices(&ACTIONS),
            Arg::flag("--family"),
        ],
        sub: None,
    })
}

fn run() -> Result<u8, String> {
    let p = Parser {
        prog: "engram-calendar".to_owned(),
        about: "",
        args: vec![engram_ops::help_arg(), Arg { act: Act::Sub, choices: vec!["preview"], ..Arg::pos("cmd").nargs(Nargs::Parser) }.req()],
        sub: Some(preview_parser),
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
