//! Engram 읽기 MCP(stdio). 도구 search·get·status·ms_context·ms_findings 는 같은 이름의 engram-cli 명령을 그대로 띄운다(`ms_context` 는 `ms context`).
//! 한 줄이 JSON-RPC 메시지 하나다. 포트를 열지 않고 DB 에도 API 에도 직접 붙지 않는다. 읽기만 하는 것은 이 파일의 모양이 지킨다.
//! 봇이 준 값은 `--` 뒤의 자리 인자로만 들어간다. 선택 칸은 정수이거나 정해진 낱말 중 하나만 받아 `--part 2` 처럼 `--` 앞에 둔다.

use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use engram_core::json::{LoadError, Value, dumps, loads_flag};
use engram_core::proc;
use engram_core::py::{self, str_of, truthy};
use indexmap::IndexMap;

type Dict = IndexMap<String, Value>;

// 악수(initialize)를 쓰는 개정. 첫 값이 기본.
const VERSIONS: [&str; 4] = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];
const LIMIT: Duration = Duration::from_secs(60);
const INTERNAL: &str = "내부 오류예요";
const BAD_ARGS: &str = "칸이 맞지 않아요";
const NO_CLI: &str = "engram-cli 가 없어요. engram-mcp 와 같은 폴더에 있어야 해요";

/// 원고 맥락의 일. 이 낱말만 `--job` 뒤에 놓인다.
#[cfg(feature = "manuscript")]
const JOBS: [&str; 4] = ["draft", "polish", "check", "digest"];

/// 지적의 상태. 이 낱말만 `--status` 뒤에 놓인다.
#[cfg(feature = "manuscript")]
const FINDING_STATUS: [&str; 3] = ["open", "fixed", "skipped"];

const TOOLS: &[(&str, &str)] = &[
    ("search", "원문 글에 맞는 항목. engram-cli search 와 같은 결과"),
    (
        "get",
        "항목 하나의 지금 상태와 본문. id 는 search 줄의 id. 긴 본문은 쪽으로 나뉘고, 끝 줄이 알려주는 대로 part(1부터)로 다음 쪽을 연다",
    ),
    ("status", "API, DB, 쓰기, 의미 검색, 리랭커 상태"),
    #[cfg(feature = "manuscript")]
    (
        "ms_context",
        "원고 글 하나의 봇 맥락 묶음. 작품 고정부, 아크 요약, 이은 시트, 직전 글, 관련 과거 대목, 이번 글을 글자 예산 안에서 준다. id 는 원고 글 id. job 은 draft(기본), polish, check, digest",
    ),
    #[cfg(feature = "manuscript")]
    (
        "ms_findings",
        "원고 글 하나에 올라온 지적(설정 충돌, 시간 어긋남, 말투, 미회수 복선) 목록. id 는 원고 글 id. status 는 open, fixed, skipped 중 하나로 거른다",
    ),
];

/// 칸은 모두 필수이고, 적힌 순서대로 `--` 뒤의 자리 인자가 된다.
fn fields(name: &str) -> &'static [(&'static str, &'static str)] {
    match name {
        "search" => &[("q", "string")],
        "get" | "ms_context" | "ms_findings" => &[("id", "integer")],
        _ => &[],
    }
}

fn optional(name: &str) -> &'static [(&'static str, &'static str)] {
    match name {
        "get" => &[("part", "integer")],
        "ms_context" => &[("job", "job")],
        "ms_findings" => &[("status", "finding_status")],
        _ => &[],
    }
}

/// 정해진 낱말만 받는 칸의 낱말들.
fn words(kind: &str) -> Option<&'static [&'static str]> {
    match kind {
        #[cfg(feature = "manuscript")]
        "job" => Some(&JOBS),
        #[cfg(feature = "manuscript")]
        "finding_status" => Some(&FINDING_STATUS),
        _ => None,
    }
}

/// 칸의 JSON Schema. `job`·`finding_status` 는 정해진 낱말만 받는 글자다.
fn schema(kind: &str) -> Value {
    match words(kind) {
        Some(list) => Value::dict([("type", Value::str("string")), ("enum", Value::List(list.iter().map(|w| Value::str(*w)).collect()))]),
        None => Value::dict([("type", Value::str(kind))]),
    }
}

fn tool_list() -> Value {
    Value::List(
        TOOLS
            .iter()
            .map(|(name, desc)| {
                let props: Dict = fields(name).iter().chain(optional(name)).map(|(k, kind)| ((*k).to_owned(), schema(kind))).collect();
                let required = fields(name).iter().map(|(k, _)| Value::str(*k)).collect();
                Value::dict([
                    ("name", Value::str(*name)),
                    ("description", Value::str(*desc)),
                    (
                        "inputSchema",
                        Value::dict([
                            ("type", Value::str("object")),
                            ("properties", Value::Dict(props)),
                            ("required", Value::List(required)),
                            ("additionalProperties", Value::Bool(false)),
                        ]),
                    ),
                ])
            })
            .collect(),
    )
}

fn right_form(v: &Value, kind: &str) -> bool {
    match (v, words(kind)) {
        (Value::Str(s), Some(list)) => list.contains(&s.as_str()),
        (_, Some(_)) => false,
        _ => matches!((v, kind), (Value::Str(_), "string") | (Value::Int(_), "integer")),
    }
}

/// 칸이 틀리면 None. 값이 없을 때는 `--` 를 붙이지 않는다. CLI 가 `status --` 를 거절한다.
fn argv(name: &str, args: &Value) -> Option<Vec<String>> {
    let Value::Dict(args) = args else { return None };
    let (need, extra) = (fields(name), optional(name));
    if !need.iter().all(|(k, _)| args.contains_key(*k)) {
        return None;
    }
    for (key, v) in args {
        let (_, kind) = need.iter().chain(extra).find(|(k, _)| k == key)?;
        if !right_form(v, kind) {
            return None;
        }
    }
    // 도구 이름의 `_` 는 CLI 의 낱말 사이다(`ms_context` → `ms context`)
    let mut cmd: Vec<String> = name.split('_').map(str::to_owned).collect();
    for (key, _) in extra {
        if let Some(v) = args.get(*key) {
            cmd.extend([format!("--{key}"), str_of(v)]);
        }
    }
    if !need.is_empty() {
        cmd.push("--".to_owned());
        cmd.extend(need.iter().map(|(k, _)| str_of(&args[*k])));
    }
    Some(cmd)
}

fn tool_text(text: String, is_error: bool) -> Value {
    Value::dict([
        ("content", Value::List(vec![Value::dict([("type", Value::str("text")), ("text", Value::Str(text))])])),
        ("isError", Value::Bool(is_error)),
    ])
}

/// tools/call 결과. 칸이 틀리면 CLI 를 띄우지 않는다. Err 는 내부 오류다.
fn run(cli: &Path, name: &str, args: &Value, lone: bool) -> Result<Value, ()> {
    let Some(cmd) = argv(name, args) else { return Ok(tool_text(BAD_ARGS.to_owned(), true)) };
    if lone {
        return Err(()); // 짝 없는 서로게이트는 프로그램 인자가 될 수 없다
    }
    // stdin 을 물려받으면 다음 JSON-RPC 줄을 자식이 가져간다
    let out = proc::run(Command::new(cli).args(&cmd).stdin(Stdio::null()), LIMIT).map_err(|_| ())?;
    let text = proc::text(&out.stdout).ok_or(())? + &proc::text(&out.stderr).ok_or(())?;
    Ok(tool_text(text.trim_end_matches('\n').to_owned(), !out.status.success()))
}

fn result(id: &Value, r: Value) -> Value {
    Value::dict([("jsonrpc", Value::str("2.0")), ("id", id.clone()), ("result", r)])
}

fn error(id: &Value, code: i32, message: impl Into<String>) -> Value {
    Value::dict([
        ("jsonrpc", Value::str("2.0")),
        ("id", id.clone()),
        ("error", Value::dict([("code", Value::int(code.into())), ("message", Value::Str(message.into()))])),
    ])
}

/// 요청 하나에 응답 하나를 돌려준다. 알림(id 없음)이면 None 이다.
fn answer(cli: &Path, msg: &Dict, lone: bool) -> Option<Value> {
    let id = msg.get("id").filter(|v| !matches!(v, Value::Null))?;
    let empty = Dict::new();
    let params = match msg.get("params") {
        Some(Value::Dict(p)) => p,
        _ => &empty,
    };
    let method = match msg.get("method") {
        Some(Value::Str(m)) => m.as_str(),
        _ => "",
    };
    Some(match method {
        "initialize" => {
            let asked = match params.get("protocolVersion") {
                Some(Value::Str(v)) if VERSIONS.contains(&v.as_str()) => v.as_str(),
                _ => VERSIONS[0],
            };
            result(
                id,
                Value::dict([
                    ("protocolVersion", Value::str(asked)),
                    ("capabilities", Value::dict([("tools", Value::dict([]))])),
                    ("serverInfo", Value::dict([("name", Value::str("engram")), ("version", Value::str("0.1.0"))])),
                ]),
            )
        }
        "ping" => result(id, Value::dict([])),
        "tools/list" => result(id, Value::dict([("tools", tool_list())])),
        "tools/call" => {
            let name = params.get("name").unwrap_or(&Value::Null);
            if matches!(name, Value::List(_) | Value::Dict(_)) {
                return Some(error(id, -32603, INTERNAL));
            }
            let tool = TOOLS.iter().find(|(t, _)| matches!(name, Value::Str(n) if n == t));
            let Some((tool, _)) = tool else { return Some(error(id, -32602, format!("읽기 도구가 아니에요: {}", str_of(name)))) };
            let none = Value::Dict(Dict::new());
            let args = params.get("arguments").filter(|a| truthy(a)).unwrap_or(&none);
            match run(cli, tool, args, lone) {
                Ok(r) => result(id, r),
                Err(()) => error(id, -32603, INTERNAL),
            }
        }
        _ => error(id, -32601, "없는 메서드예요"),
    })
}

fn handle(cli: &Path, line: &[u8]) -> Option<Value> {
    let null = Value::Null;
    let Ok(text) = std::str::from_utf8(line) else { return Some(error(&null, -32700, "JSON 이 아니에요")) };
    if py::strip(text).is_empty() {
        return None;
    }
    match loads_flag(text) {
        Err(LoadError::Invalid) => Some(error(&null, -32700, "JSON 이 아니에요")),
        Err(LoadError::TooDeep) => Some(error(&null, -32603, INTERNAL)),
        Ok((Value::Dict(msg), lone)) => answer(cli, &msg, lone),
        Ok(_) => Some(error(&null, -32600, "객체가 아니에요")),
    }
}

fn cli_path() -> Option<PathBuf> {
    Some(std::env::current_exe().ok()?.with_file_name("engram-cli")).filter(|p| p.is_file())
}

/// 한 줄 읽고 한 줄 쓴다. 차례로 처리한다. stdin 이 닫히면 끝난다.
fn main() {
    let Some(cli) = cli_path() else {
        eprintln!("{NO_CLI}");
        std::process::exit(1);
    };
    let mut stdin = std::io::stdin().lock();
    let mut stdout = std::io::stdout().lock();
    let mut line = Vec::new();
    loop {
        line.clear();
        match stdin.read_until(b'\n', &mut line) {
            Ok(0) | Err(_) => return,
            Ok(_) => {}
        }
        if let Some(reply) = handle(&cli, &line) {
            let text = dumps(&reply, false, false) + "\n";
            if stdout.write_all(text.as_bytes()).and_then(|_| stdout.flush()).is_err() {
                std::process::exit(1);
            }
        }
    }
}
