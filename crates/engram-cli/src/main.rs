//! engram-cli. 글 출력과 종료 코드가 계약이다.

use std::io::Write;
use std::time::Duration;

use engram_cli::{Status, Stop, http, ids, render};
use engram_core::ROUTINE;
use engram_core::config::load_config;
use engram_core::json::Value;
use engram_core::py::{as_json, plain, str_of};

use engram_cli::args::Ns;
#[cfg(feature = "work")]
use engram_cli::commands::SettleFrom;
use engram_cli::commands::{DEFAULT_CONFIG, Steps, dict, encode, parse_failed, parser, request, with_show};
use engram_cli::render::{
    at, contains, josa, reason, render, render_conflict, render_entangled, render_status, render_unknown, routine_key,
};

const TIMEOUT: f64 = 30.0; // 읽기(검색)도 모델이 쉬다 깨면 10초를 넘는다

fn timeout() -> Duration {
    #[cfg(feature = "testing")]
    if let Some(t) = std::env::var("ENGRAM_TEST_TIMEOUT").ok().and_then(|t| t.parse().ok()) {
        return Duration::from_secs_f64(t);
    }
    Duration::from_secs_f64(TIMEOUT)
}

/// `print`. 받는 쪽이 닫혔으면 종료 1 로 끝낸다.
fn say(text: &str) {
    let mut out = std::io::stdout().lock();
    if out.write_all(text.as_bytes()).and_then(|_| out.write_all(b"\n")).and_then(|_| out.flush()).is_err() {
        std::process::exit(1);
    }
}

fn routine_check(a: &mut Ns, value: &str, api: &mut ids::Api) -> Result<Value, Stop> {
    let d = api("GET", "/routines", None)?;
    let routines = at(&d, "routines")?;
    let name = str_of(a.get("name"));
    let Some(key) = routine_key(routines, &name)? else {
        return Err(Stop::Api(Status::Code(400), Value::Dict(dict([("error", Value::str("unknown_routine"))]))));
    };
    let label = render::items(routines)?.iter().find(|r| at(r, "key").is_ok_and(|k| *k == key)).map(|r| at(r, "label")).transpose()?;
    a.set("name", label.cloned().unwrap_or(Value::Null));
    if !a.on("date") {
        a.set("date", at(&d, "today")?.clone());
    }
    let body = dict([
        ("actor", a.get("actor").clone()),
        ("type", Value::str(ROUTINE)),
        ("set", Value::Dict([(str_of(&key), Value::str(value))].into_iter().collect())),
        ("day", a.get("date").clone()),
        ("source_key", a.get("source_key").clone()),
        ("text", a.get("text").clone()),
    ]);
    api("POST", "/daily", Some(encode(body)))
}

fn fail_api(status: Status, mut body: Value, cmd: &str, a: &Ns, url: &str) -> Result<i32, Stop> {
    if cmd == "routine" && render::get_key(&body, "error")?.is_some_and(|e| *e == Value::str("unknown_routine")) {
        let detail = format!("{} 루틴에 없어요", josa(&str_of(a.get("name")), "은", "는")?);
        if let Value::Dict(m) = &mut body {
            m.insert("detail".to_owned(), Value::Str(detail));
        }
    }
    let (code, mut text) = status.exit();
    // 작업판의 상태 명령은 같은 글이어도 새 요청이다(키가 매번 다르다). 그대로 다시 보내면 작업일지가 두 벌이 된다
    if status == Status::Timeout && cmd == "work" && matches!(a.str("leaf"), Some("claim" | "post" | "done" | "release")) {
        text = "Engram 답이 늦어요. 남았을 수 있으니 다시 보내기 전에 work start 의 마지막 글로 확인하세요";
    }
    let has = |k: &str| contains(&body, &Value::str(k));
    // 서버가 붙인 「다음에 할 명령」. 후보 줄이 있으면 그 아래에 낸다
    let next = match render::get_key(&body, "next")? {
        Some(Value::Str(n)) if !a.on("json") && !status.unanswered() => Some(n.clone()),
        _ => None,
    };
    if let Some(n) = next.as_ref().filter(|_| !has("candidates").unwrap_or(false)) {
        say(n);
    }
    if a.on("json") && !status.unanswered() {
        say(&as_json(&body));
    } else if status == Status::Code(409) && has("item")? {
        say(&render_conflict(at(&body, "item")?)?);
    } else if status == Status::Code(409) && has("candidates")? {
        say(&render_unknown(&body)?);
        if let Some(n) = &next {
            say(n);
        }
        // 읽기는 바꿀 것이 없었다. 「충돌이라 아무것도 바꾸지 않았어요」를 붙이지 않는다
        if matches!(cmd, "todos" | "agenda" | "find" | "search" | "resolve") || (cmd == "project" && a.str("leaf") == Some("show")) {
            return Ok(code);
        }
    } else if status == Status::Code(409) && has("entangled")? {
        say(&render_entangled(at(&body, "entangled")?)?);
    } else if cmd == "work" && status == Status::Code(409) && render::get_key(&body, "error")?.is_some_and(|e| *e == Value::str("blocked"))
    {
        say("막힌 일은 잡기 전에 풀어요: engram-cli work post <id> --unblock --text \"<풀린 까닭>\"");
    } else if cmd == "status" && status == Status::Code(503) && matches!(body, Value::Dict(_)) {
        let shown = render_status(&body)?;
        if !shown.is_empty() {
            say(&shown);
        }
    }
    let why = if status.unanswered() { url.to_owned() } else { reason(&body)? };
    let why = if why.is_empty() { status.text() } else { why };
    eprintln!("{}", plain(&format!("engram-cli: {text} ({why})")));
    Ok(code)
}

fn run(argv: Vec<String>) -> Result<i32, Stop> {
    let ap = parser();
    let mut a = match ap.parse(&with_show(argv)) {
        Ok(a) => a,
        Err(halt) => return Ok(parse_failed(halt)),
    };
    let cmd = str_of(a.get("cmd"));
    let name = match a.str("leaf") {
        Some(leaf) => format!("{cmd} {leaf}"),
        None => cmd.clone(),
    };
    let config = a
        .str("config")
        .filter(|c| !c.is_empty())
        .map(str::to_owned)
        .or(std::env::var("ENGRAM_CONFIG").ok().filter(|c| !c.is_empty()))
        .unwrap_or(DEFAULT_CONFIG.to_owned());
    let conf = load_config(&config).map_err(|e| Stop::Input(e.to_string()))?;
    if let Some(dir) = conf.get("token_dir").and_then(|v| v.as_str()).filter(|d| !d.is_empty()) {
        let _ = http::TOKEN_DIR.set(engram_core::expand(dir));
    }
    let url = conf.get("engram_url").ok_or_else(|| Stop::Input("'engram_url'".to_owned()))?.as_str();
    // 문자열이 아닌 주인은 누구와도 같지 않다
    let owner = conf.get("owner_actor").map_or(Value::Null, |v| v.as_str().map_or(Value::Float(f64::NAN), Value::str));
    if a.str("actor") == Some("devbot") {
        a.set("actor", Value::Str(ids::fresh_actor("devbot")));
    }
    let steps = request(&name, &a)?;
    let wait = timeout();
    let mut api = |method: &str, path: &str, body: Option<Vec<u8>>| match url {
        Some(url) => http::call(url, method, path, body.as_deref(), wait),
        None => Err(Stop::Crash("AttributeError: engram_url".to_owned())),
    };
    let got = match steps {
        // 읽기는 본문이 없어 본문 actor 로 토큰을 못 찾는다. brief 만 --actor 로 찾아 싣는다(부른 봇마다 답이 달라서)
        Steps::Call(method, path, None) if name == "brief" => match url {
            Some(url) => http::call_with(url, method, &path, None, wait, http::token_as(a.str("actor"))),
            None => Err(Stop::Crash("AttributeError: engram_url".to_owned())),
        },
        Steps::Call(method, path, body) => api(method, &path, body),
        Steps::Doctor => {
            let Some(url) = url else { return Err(Stop::Crash("AttributeError: engram_url".to_owned())) };
            return doctor(url, a.str("actor"), wait);
        }
        Steps::Routine(value) => routine_check(&mut a, value, &mut api),
        Steps::Eval(file) => engram_cli::commands::find_eval(&file, &mut api),
        #[cfg(feature = "work")]
        Steps::Settle(who, from) => (|| {
            let rows = match from {
                SettleFrom::All => at(&api("GET", "/work/now", None)?, "check")?.clone(),
                SettleFrom::Repo(r) => {
                    let path = format!("/work?{}", engram_core::py::urlencode(&[("repo", r)]));
                    at(&api("GET", &path, None)?, "items")?.clone()
                }
            };
            engram_cli::work::settle(&rows, &mut api, &who)
        })(),
        Steps::Nothing => Ok(Value::List(Vec::new())),
    };
    let out = match got {
        Ok(out) => out,
        Err(Stop::Api(status, body)) => return fail_api(status, body, &cmd, &a, url.unwrap_or_default()),
        Err(e) => return Err(e),
    };
    // 영역 거르기를 모르는 옛 API 는 area= 를 버리고 전체를 준다. 그 답을 걸러진 것처럼 보이지 않는다
    if matches!(name.as_str(), "todos" | "agenda" | "find" | "search") && a.on("area") && render::get_key(&out, "area")?.is_none() {
        return Err(Stop::Say("engram-cli: 서버가 영역 거르기를 몰라요. API 를 먼저 올려 주세요".to_owned()));
    }
    // today --only 는 칸이 빠진 답이라 글로 바꾸지 않는다
    let text = if a.on("json") || (name == "today" && a.on("only")) { as_json(&out) } else { render(&name, &out, &a, &owner)? };
    if !text.is_empty() {
        say(&text);
    }
    Ok(0)
}

/// 붙기 점검. 줄마다 「통과」나 「문제」, 끝에 결과. 문제가 하나라도 있으면 종료 1, API 에 아예 안 닿으면 그 종료 코드.
fn doctor(url: &str, actor: Option<&str>, wait: Duration) -> Result<i32, Stop> {
    let mut lines = vec![format!("## 붙기 점검: {}", actor.unwrap_or("이름표 없이"))];
    let mut bad = 0;
    let mut row = |ok: bool, text: String| {
        bad += usize::from(!ok);
        lines.push(format!("- {} {text}", if ok { "통과" } else { "문제" }));
    };
    let flat = |h: &Value| render_status(h).map(|s| s.replace('\n', ", "));
    match http::call_with(url, "GET", "/health", None, wait, None) {
        Ok(h) => row(true, format!("닿음: {}", flat(&h)?)),
        Err(Stop::Api(st, _)) if st.unanswered() => {
            row(false, format!("닿음: {} ({url})", st.exit().1));
            say(&lines.join("\n"));
            return Ok(st.exit().0);
        }
        Err(Stop::Api(st, h)) => row(false, format!("닿음: 답은 오는데 상태가 나빠요({}) {}", st.text(), flat(&h)?)),
        Err(e) => return Err(e),
    }
    let token = http::token_as(actor);
    match (&token, actor) {
        (Some(_), _) => row(true, "토큰: 실음".to_owned()),
        (None, Some(a)) => row(false, format!("토큰: 없음(ENGRAM_TOKEN, ENGRAM_TOKEN_FILE, token_dir/{a} 가 다 없어요)")),
        (None, None) => row(true, "토큰: 안 실음(--actor 없이 토큰 없는 읽기만 봐요)".to_owned()),
    }
    let sent = token.is_some();
    match http::call_with(url, "GET", "/brief", None, wait, token) {
        Ok(d) => {
            match (render::get_key(&d, "who")?, sent) {
                (Some(w), _) => {
                    let who = render::text(w, "actor")?;
                    let scopes: Vec<String> = render::items(at(w, "scopes")?)?.iter().map(str_of).collect();
                    let mine = actor.is_none_or(|a| a == who);
                    let tail = if mine { String::new() } else { format!(" (부른 이름표 {}와 달라요)", actor.unwrap_or_default()) };
                    row(mine, format!("이름표: {who} | 범위 {}{tail}", scopes.join(", ")));
                }
                (None, true) => row(false, "이름표: 토큰을 실었는데 이름표 칸이 없어요".to_owned()),
                (None, false) => {}
            }
            let areas = render::items(at(&d, "areas")?)?.len();
            let decisions = render::items(at(&d, "decisions")?)?.len();
            match at(&d, "rules")? {
                r @ Value::Dict(_) => {
                    row(true, format!("시작 안내: 영역 {areas}개 | 규칙 노트 #{} | 최근 결정 {decisions}개", render::text(r, "id")?))
                }
                _ => row(false, format!("시작 안내: 영역 {areas}개 | 규칙 노트가 없어요 | 최근 결정 {decisions}개")),
            }
        }
        Err(Stop::Api(st, body)) => {
            let why = if st.unanswered() { st.text() } else { format!("{} {}", st.text(), reason(&body)?) };
            row(false, format!("시작 안내: 못 읽음({})", why.trim_end()));
        }
        Err(e) => return Err(e),
    }
    lines.push(if bad == 0 { "## 결과: 통과".to_owned() } else { format!("## 결과: 문제 {bad}개") });
    say(&lines.join("\n"));
    Ok(i32::from(bad > 0))
}

#[cfg(feature = "manuscript")]
/// engram-cli 옆(링크면 가리키는 곳 옆)의 모듈 실행 파일에 인자를 그대로 넘기고 그 종료 코드를 돌려준다.
fn module(name: &str, args: &[String]) -> i32 {
    let dir = std::env::current_exe().and_then(|p| p.canonicalize()).ok().and_then(|p| p.parent().map(|d| d.to_path_buf()));
    let Some(bin) = dir.map(|d| d.join(name)).filter(|p| p.is_file()) else {
        eprintln!("engram-cli: error: 이 명령은 모듈 {name} 이 하는데 engram-cli 옆에 그 실행 파일이 없어요");
        return 2;
    };
    match std::process::Command::new(&bin).args(args).status() {
        Ok(status) => status.code().unwrap_or(1),
        Err(e) => {
            eprintln!("engram-cli: error: {} 을 띄우지 못했어요: {e}", bin.display());
            2
        }
    }
}

fn main() {
    let args: Vec<_> = std::env::args_os().skip(1).map(|a| a.into_string()).collect();
    let Ok(argv) = args.into_iter().collect::<Result<Vec<_>, _>>() else {
        // UTF-8 이 아닌 인자는 입력 오류다
        eprintln!("engram-cli: error: 인자가 UTF-8 이 아니에요");
        std::process::exit(2);
    };
    // 저장소 문서 규칙은 이 맥의 폴더만 본다. 설정과 API 가 없어도 된다
    if argv.first().is_some_and(|a| a == "repo-docs") {
        std::process::exit(engram_cli::repodocs::main(&argv[1..]));
    }
    // 스크리브너 가져오기·내보내기는 모듈의 일이다. 코어는 옆에 놓인 모듈 실행 파일을 부르기만 한다(DESIGN.md 「모듈의 스키마와 서비스」)
    #[cfg(feature = "manuscript")]
    if argv.len() >= 2 && argv[0] == "ms" && matches!(argv[1].as_str(), "import" | "export") {
        std::process::exit(module("engram-scriv", &argv[1..]));
    }
    let code = match run(argv) {
        Ok(code) => code,
        Err(Stop::Input(e)) => {
            eprintln!("engram-cli: error: {}", plain(&format!("설정이나 입력 파일을 읽지 못했어요: {e}")));
            2
        }
        Err(Stop::Say(text)) => {
            eprintln!("{text}");
            1
        }
        Err(Stop::Crash(what)) => {
            eprintln!("engram-cli: 처리하지 못한 답이에요: {what}");
            1
        }
        Err(Stop::Api(status, _)) => status.exit().0,
    };
    std::process::exit(code);
}
