//! AI 일꾼 실행기. 표 `agent.assign`(078)이 모듈마다 정한 AI 를 맥에 로그인된 CLI 로 돌리고, 답(JSON)을 검사해 엔그램에 올린다.
//!
//!   engram-agent run manuscript --id 5274 [--job check|polish|continue|synopsis] [--config C] [--dry-run]
//!   engram-agent run report [--day today|tomorrow|YYYY-MM-DD] [--force] [--config C] [--dry-run]
//!   engram-agent models [--config C] [--dry-run]     공식 모델 목록을 agent.models 에 채운다(하루 한 번)
//!   engram-agent jobs [--config C] [--dry-run]       화면이 맡긴 일(agent.jobs)을 집어 돌린다(1분마다)
//!
//! AI 에게는 토큰도 셸도 주지 않는다. 읽기와 쓰기는 이 실행기가 `engram-cli` 로 하고, 쓸 때 actor 는 AI 회사의 이름표다
//! (claude → claude-code, gemini → agy. 토큰은 engram-cli 가 `token_dir/<이름표>` 에서 읽는다).
//! 한 번 돈 것은 `agent.runs` 에 한 줄 남긴다(auth = local|api). 프롬프트와 답 본문은 남기지 않고 길이만.
//! 일은 원고 일(일관성 검사는 지적으로, 다듬기·이어 쓰기·장면 요약은 제안으로 올린다. 아래 `draft`)과 하루 리포트(아래 `report`)다. engine 이 grok 이면 박스 봇 몫이라 돌리지 않는다.
//!
//! API 키 폴백(아래 `api`): 로컬 CLI 가 로그인 끊김이나 구독 한도로 실패했을 때만, 자리에 폴백이 켜져 있고 이달 한도가 있으며
//! 그 모델의 단가가 설정 `[agent.price]` 에 있을 때만 이 실행기가 직접 HTTPS 로 한 번 보낸다. 이달 쓴 돈 + 이번 최대 비용이
//! 한도를 넘으면 보내지 않는다. 키는 `[agent] key_dir` 의 파일에서 그때만 읽고 CLI 에는 넘기지 않는다. 로컬 실행에서는 API 키
//! 환경 변수를 지워, CLI 가 로그인 대신 키를 쓰지 않게 한다.
//!
//! 확인된 기억(아래 `memory`): 일을 맡길 때마다 시작 안내와 같은 함수(`core.brief_memories`)로 사용자의 확인된 선호·결정을 읽어
//! 프롬프트 끝에 붙인다. 원고 일은 그 글의 영역과 프로젝트(책)로, 리포트는 영역·프로젝트 없이 읽는다. 못 읽으면 기억 없이 돈다.

use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::{Command, ExitCode, Stdio};
use std::time::{Duration, Instant};

use engram_cli::args::{Arg, Nargs, Parser};
use engram_core::pg::{lit_opt, lit_str};
use engram_ops::pg::Pg;
use engram_ops::{err, out};
use serde_json::{Value, json};

const KINDS: [&str; 4] = ["setting", "time", "voice", "thread"];
const TIMEOUT: Duration = Duration::from_secs(300);

/// 모듈 하나를 맡은 AI. `agent.assign_list` 의 한 줄에서 만든다.
#[derive(Debug, PartialEq)]
struct Worker {
    engine: &'static str,
    cli: &'static str,
    actor: &'static str,
    model: Option<String>,
    effort: Option<String>,
    /// 로그인 끊김·한도일 때 API 키로 다시 돌릴지와 이달 한도(달러)
    fallback: bool,
    cap: Option<i64>,
}

/// 로컬 CLI 실패의 종류. 폴백은 Login·Limit 만 한다(답 모양이 틀린 것은 API 에서도 틀릴 가능성이 크다).
#[derive(Debug, PartialEq, Clone, Copy)]
enum Why {
    Login,
    Limit,
    Other,
}

#[derive(Debug)]
struct Fail {
    why: Why,
    msg: String,
}

impl Fail {
    fn other(msg: impl Into<String>) -> Fail {
        Fail { why: Why::Other, msg: msg.into() }
    }
}

/// 로컬 CLI 의 출력에서 로그인 끊김·구독 한도를 가린다. 모르면 Other.
fn why(text: &str) -> Why {
    let t = text.to_lowercase();
    const LOGIN: [&str; 8] =
        ["not logged in", "/login", "log in again", "login required", "invalid api key", "authentication", "unauthorized", "oauth token"];
    const LIMIT: [&str; 7] =
        ["usage limit", "rate limit", "limit reached", "hit your limit", "quota", "resource_exhausted", "too many requests"];
    if LOGIN.iter().any(|k| t.contains(k)) {
        Why::Login
    } else if LIMIT.iter().any(|k| t.contains(k)) {
        Why::Limit
    } else {
        Why::Other
    }
}

/// 맡은 AI 를 고른다. `Ok(None)` 은 실행기가 돌릴 일이 아니다(끔, 박스 봇).
fn worker(row: &Value) -> Result<Option<Worker>, String> {
    let (engine, cli, actor) = match row.get("engine").and_then(Value::as_str).unwrap_or("off") {
        "claude" => ("claude", "claude", "claude-code"),
        "gemini" => ("gemini", "agy", "agy"),
        "off" | "grok" => return Ok(None),
        other => return Err(format!("모르는 engine {other}")),
    };
    let text = |k: &str| row.get(k).and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_owned);
    Ok(Some(Worker {
        engine,
        cli,
        actor,
        model: text("model"),
        effort: text("effort"),
        fallback: row.get("fallback").and_then(Value::as_bool).unwrap_or(false),
        cap: row.get("month_cap_usd").and_then(Value::as_i64),
    }))
}

/// CLI 별 실행 명령. 프롬프트는 claude 는 표준 입력으로, agy 는 `-p=` 에 붙여 준다.
fn command(w: &Worker, prompt: &str) -> (Vec<String>, bool) {
    let mut a: Vec<String> = if w.cli == "claude" {
        // 도구를 모두 끄고(--tools "") 세션을 남기지 않는다
        ["-p", "--tools", "", "--no-session-persistence", "--output-format", "text"].map(str::to_owned).into()
    } else {
        vec![format!("-p={prompt}")]
    };
    // agy 는 effort 가 붙은 슬러그(`…-medium`)에 `--effort` 를 또 주면 종료 1 로 거절한다
    let suffixed = w.cli == "agy" && w.model.as_deref().is_some_and(|m| models::split_effort(m).1.is_some());
    for (flag, v) in [("--model", &w.model), ("--effort", &w.effort)] {
        if flag == "--effort" && suffixed {
            continue;
        }
        if let Some(v) = v {
            a.extend([flag.to_owned(), v.clone()]);
        }
    }
    (a, w.cli == "claude")
}

/// 로컬 실행에서 지우는 변수. 엔그램 토큰과, CLI 가 로그인보다 먼저 쓰는 API 키들.
const HIDDEN_ENV: [&str; 6] =
    ["ENGRAM_TOKEN", "ENGRAM_TOKEN_FILE", "ANTHROPIC_API_KEY", "ANTHROPIC_AUTH_TOKEN", "GEMINI_API_KEY", "GOOGLE_API_KEY"];

/// AI CLI 를 로컬 로그인으로 돌려 표준 출력을 받는다. 시간이 넘으면 죽이고 실패다.
fn ask(w: &Worker, prompt: &str) -> Result<String, Fail> {
    let (args, stdin) = command(w, prompt);
    let mut c = Command::new(w.cli);
    for k in HIDDEN_ENV {
        c.env_remove(k);
    }
    let mut child = c
        .args(&args)
        .current_dir(std::env::temp_dir())
        .stdin(if stdin { Stdio::piped() } else { Stdio::null() })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| Fail::other(format!("{} 를 못 띄움: {e}", w.cli)))?;
    if stdin {
        let mut s = child.stdin.take().ok_or_else(|| Fail::other("표준 입력 없음"))?;
        s.write_all(prompt.as_bytes()).map_err(|e| Fail::other(e.to_string()))?;
    }
    // 출력이 파이프를 채워 멈추지 않게 따로 읽는다
    let mut so = child.stdout.take().ok_or_else(|| Fail::other("표준 출력 없음"))?;
    let mut se = child.stderr.take().ok_or_else(|| Fail::other("표준 오류 없음"))?;
    let ro = std::thread::spawn(move || {
        let mut s = String::new();
        let _ = so.read_to_string(&mut s);
        s
    });
    let re = std::thread::spawn(move || {
        let mut s = String::new();
        let _ = se.read_to_string(&mut s);
        s
    });
    let start = Instant::now();
    let status = loop {
        if let Some(st) = child.try_wait().map_err(|e| Fail::other(e.to_string()))? {
            break st;
        }
        if start.elapsed() > TIMEOUT {
            let _ = child.kill();
            let _ = child.wait();
            return Err(Fail::other(format!("{} 가 {}초 안에 끝나지 않아 멈춤", w.cli, TIMEOUT.as_secs())));
        }
        std::thread::sleep(Duration::from_millis(200));
    };
    let stdout = ro.join().unwrap_or_default();
    let stderr = re.join().unwrap_or_default();
    if !status.success() {
        // 한도 안내는 표준 출력으로 나오기도 한다
        let last = |s: &str| s.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("").trim().to_owned();
        let line = [last(&stderr), last(&stdout)].into_iter().find(|l| !l.is_empty()).unwrap_or_default();
        let kind = why(&format!("{stderr}\n{stdout}"));
        let tag = match kind {
            Why::Login => "로그인 필요 · ",
            Why::Limit => "구독 한도 · ",
            Why::Other => "",
        };
        let msg = format!("{tag}{} 종료 {}: {line}", w.cli, status.code().unwrap_or(-1)).chars().take(200).collect();
        return Err(Fail { why: kind, msg });
    }
    // claude -p 는 한도에 걸려도 0 으로 끝나며 안내 한 줄만 낼 때가 있다
    let only = stdout.trim();
    if only.lines().count() == 1 && !only.contains('{') && why(only) != Why::Other {
        return Err(Fail { why: why(only), msg: only.chars().take(200).collect() });
    }
    Ok(stdout)
}

/// 답에서 `{"findings": …}` 를 꺼낸다. 앞뒤 말이나 코드 울타리가 붙어 있어도 된다.
fn answer(reply: &str) -> Result<Vec<Value>, String> {
    for (i, _) in reply.match_indices('{') {
        let mut it = serde_json::Deserializer::from_str(&reply[i..]).into_iter::<Value>();
        if let Some(Ok(Value::Object(o))) = it.next()
            && let Some(Value::Array(f)) = o.get("findings")
        {
            return Ok(f.clone());
        }
    }
    Err("답에 {\"findings\": […]} JSON 이 없다".to_owned())
}

/// 올릴 지적만 남긴다: 종류가 맞고, 문장이 본문에 글자 그대로 있고, 까닭은 짧게. 버린 수도 돌려준다.
fn checked(found: &[Value], body: &str) -> (Vec<Value>, usize) {
    let mut keep = Vec::new();
    for f in found {
        let kind = f.get("kind").and_then(Value::as_str).unwrap_or("");
        let quote = f.get("quote").and_then(Value::as_str).unwrap_or("").trim();
        if !KINDS.contains(&kind) || quote.is_empty() || !body.contains(quote) {
            continue;
        }
        let mut item = json!({"kind": kind, "quote": quote});
        if let Some(n) = f.get("note").and_then(Value::as_str).filter(|n| !n.trim().is_empty()) {
            item["note"] = json!(n.trim().chars().take(500).collect::<String>());
        }
        if let Some(id) = f.get("against").and_then(Value::as_i64) {
            item["against"] = json!(id);
        }
        keep.push(item);
    }
    let dropped = found.len() - keep.len();
    (keep, dropped)
}

fn prompt(context: &str) -> String {
    format!(
        "너는 소설 원고의 일관성 검사를 맡았다. 아래 문맥 JSON 에서 「이번 글」(key now) 본문을 읽고, 인물·장소·설정 시트, 앞뒤 글, 또는 같은 글 안의 다른 문장과 어긋나는 문장을 찾아라.\n\
         도구는 쓰지 말고, 아래 모양의 JSON 하나만 답하라. 다른 말은 쓰지 마라.\n\
         {{\"findings\": [{{\"kind\": \"setting|time|voice|thread\", \"quote\": \"본문 문장을 글자 그대로\", \"against\": 어긋난 시트나 글의 id 또는 null, \"note\": \"까닭 한 줄\"}}]}}\n\
         kind 는 setting(설정 충돌), time(시간 어긋남), voice(말투), thread(미회수 복선) 가운데 하나다. 어긋남이 없으면 {{\"findings\": []}}.\n\n\
         문맥:\n{context}"
    )
}

/// 같은 릴리스의 engram-cli. 없으면 PATH 의 것. 토큰 변수는 지워서 `token_dir/<actor>` 를 읽게 한다.
fn cli(config: Option<&str>, args: &[&str]) -> Result<String, String> {
    let near = std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.join("engram-cli"))).filter(|p| p.exists());
    let bin = near.unwrap_or_else(|| PathBuf::from("engram-cli"));
    let mut c = Command::new(bin);
    c.args(args);
    // --config 는 명령 뒤에 온다
    if let Some(cfg) = config {
        c.args(["--config", cfg]);
    }
    let o = c.env_remove("ENGRAM_TOKEN").env_remove("ENGRAM_TOKEN_FILE").output().map_err(|e| format!("engram-cli 를 못 띄움: {e}"))?;
    if !o.status.success() {
        let msg = String::from_utf8_lossy(&o.stderr);
        return Err(format!("engram-cli {}: {}", args.first().unwrap_or(&""), msg.trim()));
    }
    Ok(String::from_utf8_lossy(&o.stdout).into_owned())
}

/// 문맥의 이번 글: (본문, 판, 줄거리).
fn now_text(ctx: &Value, id: i64) -> Option<(String, i64, String)> {
    let sections = ctx.get("sections")?.as_array()?;
    let now = sections.iter().find(|s| s.get("key").and_then(Value::as_str) == Some("now"))?;
    let item = now.get("items")?.as_array()?.iter().find(|i| i.get("id").and_then(Value::as_i64) == Some(id))?;
    let synopsis = item.get("synopsis").and_then(Value::as_str).unwrap_or("").to_owned();
    Some((item.get("text")?.as_str()?.to_owned(), item.get("version")?.as_i64()?, synopsis))
}

/// 한 번 돈 것을 `agent.runs` 에 남기고 그 줄의 id 를 돌려준다. 못 남겨도 일은 계속한다.
struct Run<'a> {
    auth: &'static str,
    error: Option<&'a str>,
    ms: i64,
    prompt_chars: usize,
    reply_chars: Option<usize>,
    cost: Option<f64>,
}

fn record(pg: &Pg, module: &str, job: Option<i64>, w: &Worker, r: Run) -> Option<i64> {
    let sql = format!(
        "with x as (insert into agent.runs (job_id, module, engine, model, effort, auth, ok, error, ms, prompt_chars, reply_chars, cost_usd) \
         values ({}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}) returning id) select id from x",
        job.map_or("null".to_owned(), |j| j.to_string()),
        lit_str(module),
        lit_str(w.engine),
        lit_opt(w.model.as_deref()),
        lit_opt(w.effort.as_deref()),
        lit_str(r.auth),
        r.error.is_none(),
        lit_opt(r.error.map(|e| e.chars().take(200).collect::<String>()).as_deref()),
        r.ms,
        r.prompt_chars,
        r.reply_chars.map_or("null".to_owned(), |n| n.to_string()),
        r.cost.map_or("null".to_owned(), api::usd),
    );
    match pg.scalar(&sql) {
        Ok(id) => id.trim().parse().ok(),
        Err(e) => {
            err(&format!("engram-agent: 실행 기록을 못 남김: {e}"));
            None
        }
    }
}

/// 한 번 맡긴다: 로컬 로그인으로 돌려 답을 읽고 기록한다. 로그인 끊김·구독 한도로 실패하면 폴백 조건을 보고 API 로 한 번 더.
/// 돌려주는 것은 (읽은 답, 답 글자 수, 남긴 실행 기록 id, 어떻게 돌았는지).
fn run_ai<T>(
    pg: &Pg,
    raw: &toml::Table,
    module: &str,
    job: Option<i64>,
    w: &Worker,
    prompt: &str,
    read: impl Fn(&str) -> Result<T, String>,
) -> Result<(T, usize, Option<i64>, &'static str), String> {
    let chars = prompt.chars().count();
    let started = Instant::now();
    let got = ask(w, prompt).and_then(|reply| read(&reply).map(|t| (reply.chars().count(), t)).map_err(Fail::other));
    let ms = started.elapsed().as_millis() as i64;
    let err = got.as_ref().err().map(|f| f.msg.clone());
    let id = record(
        pg,
        module,
        job,
        w,
        Run { auth: "local", error: err.as_deref(), ms, prompt_chars: chars, reply_chars: got.as_ref().ok().map(|x| x.0), cost: None },
    );
    let fail = match got {
        Ok((n, t)) => return Ok((t, n, id, "local")),
        Err(f) => f,
    };
    if fail.why == Why::Other {
        return Err(fail.msg);
    }
    let call = match api::gate(pg, raw, module, w, chars) {
        Ok(c) => c,
        Err(no) => return Err(format!("{} · API 로 다시 하지 않음: {no}", fail.msg)),
    };
    out(&format!("{} · API 키로 한 번 더(이달 ${:.2} / ${})", fail.msg, call.spent, w.cap.unwrap_or(0)));
    let started = Instant::now();
    let sent = api::send(&call, w, prompt);
    let ms = started.elapsed().as_millis() as i64;
    let cost = sent.as_ref().ok().map(|a| a.cost).or(sent.as_ref().err().and_then(|e| e.1));
    let got = sent.map_err(|e| e.0).and_then(|a| read(&a.text).map(|t| (a.text.chars().count(), t)));
    let err = got.as_ref().err().cloned();
    let id = record(
        pg,
        module,
        job,
        w,
        Run { auth: "api", error: err.as_deref(), ms, prompt_chars: chars, reply_chars: got.as_ref().ok().map(|x| x.0), cost },
    );
    let (n, t) = got?;
    Ok((t, n, id, "api"))
}

/// 자리 하나를 맡은 AI. `Ok(None)` 이면 실행기가 돌릴 일이 아니다.
fn assigned(pg: &Pg, module: &str) -> Result<Option<Worker>, String> {
    let rows = pg.scalar(&format!("select agent.assign_list(array[{}])", lit_str(module))).map_err(|e| e.to_string())?;
    let rows: Value = serde_json::from_str(&rows).map_err(|_| "agent.assign_list 답이 JSON 이 아님".to_owned())?;
    worker(rows.get(0).unwrap_or(&Value::Null))
}

/// 이 일에 붙일 확인된 기억. 못 읽어도 일은 돈다(기억 없이).
fn memories(pg: &Pg, target: Option<i64>) -> Option<String> {
    let got = pg
        .scalar(&memory::sql(target))
        .map_err(|e| e.to_string())
        .and_then(|t| serde_json::from_str::<Value>(t.trim()).map_err(|_| "core.brief_memories 답이 JSON 이 아님".to_owned()));
    match got {
        Ok(v) => memory::block(&v),
        Err(e) => {
            err(&format!("engram-agent: 확인된 기억을 못 읽어 빼고 돌림: {e}"));
            None
        }
    }
}

/// 원고 자리가 받는 일. API(`engram-api` 의 agent.rs `JOB_KINDS`)와 화면(`AI_JOBS`)이 같은 이름을 쓴다.
const MS_JOBS: [&str; 4] = ["check", "polish", "continue", "synopsis"];

fn run_manuscript(
    pg: &Pg,
    raw: &toml::Table,
    config: Option<&str>,
    id: i64,
    kind: &str,
    job: Option<i64>,
    dry: bool,
) -> Result<u8, String> {
    if !MS_JOBS.contains(&kind) {
        return Err(format!("원고 일은 {}", MS_JOBS.join(", ")));
    }
    let Some(w) = assigned(pg, "manuscript")? else {
        out("원고 모듈은 실행기가 맡지 않음(engine 이 off 이거나 grok)");
        return Ok(0);
    };
    let ctx = cli(config, &["ms", "context", &id.to_string(), "--job", draft::context_job(kind), "--json"])?;
    let ctxv: Value = serde_json::from_str(&ctx).map_err(|_| "ms context 답이 JSON 이 아님".to_owned())?;
    let (body, version, synopsis) = now_text(&ctxv, id).ok_or("문맥에 이번 글 본문이 없다")?;
    if kind != "check" {
        return run_draft(pg, raw, config, &w, (id, version, job), kind, &ctx, (&body, &synopsis), dry);
    }
    if body.trim().is_empty() {
        out(&format!("#{id} 본문이 비어 검사할 것이 없음"));
        return Ok(0);
    }
    let ask_text = memory::attach(prompt(&ctx), memories(pg, Some(id)).as_deref());
    let started = Instant::now();
    let (found, _, _, how) = run_ai(pg, raw, "manuscript", job, &w, &ask_text, answer)?;
    let secs = started.elapsed().as_secs();
    let (keep, dropped) = checked(&found, &body);
    out(&format!("{} 답 {secs}초({how}) · 지적 {}개 · 버림 {dropped}개(종류나 문장이 맞지 않음)", w.cli, keep.len()));
    if keep.is_empty() {
        return Ok(0);
    }
    let items = serde_json::to_string(&keep).map_err(|e| e.to_string())?;
    if dry {
        out(&items);
        return Ok(0);
    }
    let done = cli(config, &["ms", "flag", &id.to_string(), "--version", &version.to_string(), "--actor", w.actor, "--items", &items])?;
    out(done.trim_end());
    Ok(0)
}

/// 다듬기·이어 쓰기·장면 요약: AI 가 준 글을 검사해 제안으로 올린다(본문은 그대로, 사용자가 원고 화면에서 수락·거절).
/// 검사에 걸리면 그 까닭이 실행 기록(`agent.runs.error`)에 남아 화면의 「맡기기」 칸에 보인다. 고칠 곳이 없다는 답이면 올리지 않고 끝낸다.
#[allow(clippy::too_many_arguments)]
fn run_draft(
    pg: &Pg,
    raw: &toml::Table,
    config: Option<&str>,
    w: &Worker,
    (id, version, job): (i64, i64, Option<i64>),
    kind: &str,
    ctx: &str,
    (body, synopsis): (&str, &str),
    dry: bool,
) -> Result<u8, String> {
    if kind != "continue" && body.trim().is_empty() {
        out(&format!("#{id} 본문이 비어 {}할 것이 없음", draft::name(kind)));
        return Ok(0);
    }
    let ask_text = memory::attach(draft::prompt(kind, ctx), memories(pg, Some(id)).as_deref());
    let started = Instant::now();
    let read = |reply: &str| draft::answer(reply).and_then(|d| draft::checked(kind, &d, body, synopsis));
    let (got, _, run_id, how) = run_ai(pg, raw, "manuscript", job, w, &ask_text, read)?;
    let secs = started.elapsed().as_secs();
    let Some(p) = got else {
        out(&format!("{} 답 {secs}초({how}) · 바꿀 곳이 없어 제안을 올리지 않음", w.cli));
        return Ok(0);
    };
    out(&format!("{} 답 {secs}초({how}) · {} 제안 {}자", w.cli, p.field, p.text.chars().count()));
    if dry {
        out(&p.note);
        out(&p.text);
        return Ok(0);
    }
    // 긴 글은 인자 대신 파일로 넘긴다. 다 쓰면 지운다
    let file = std::env::temp_dir().join(format!("engram-agent-{}-{id}.txt", std::process::id()));
    std::fs::write(&file, &p.text).map_err(|e| format!("제안 글을 임시 파일에 못 씀: {e}"))?;
    let path = file.to_string_lossy().into_owned();
    let (id_s, ver_s) = (id.to_string(), version.to_string());
    let done = cli(
        config,
        &["ms", "propose", &id_s, "--version", &ver_s, "--field", p.field, "--actor", w.actor, "--file", &path, "--note", &p.note],
    );
    let _ = std::fs::remove_file(&file);
    let done = done.inspect_err(|e| {
        // AI 는 잘 답했지만 올리지 못했다(그사이 글이 바뀜 등). 까닭을 그 실행 기록에 적어 「맡기기」 칸에 보이게 한다
        let why = if e.contains("version_conflict") {
            "그사이 글이 바뀌어 올리지 못했어요. 다시 맡겨 주세요"
        } else {
            "제안을 올리지 못했어요"
        };
        if let Some(r) = run_id {
            let _ = pg.scalar(&format!(
                "with x as (update agent.runs set error = {} where id = {r} returning 1) select count(*) from x",
                lit_str(why)
            ));
        }
    })?;
    out(done.trim_end());
    Ok(0)
}

/// `today`·`tomorrow`·`YYYY-MM-DD` 를 DB 시간대(core.tz)의 날짜로. 리포트의 날과 그 전날을 돌려준다.
fn report_days(pg: &Pg, asked: &str) -> Result<(String, String), String> {
    let day = match asked {
        "today" => "(now() at time zone core.tz())::date".to_owned(),
        "tomorrow" => "(now() at time zone core.tz())::date + 1".to_owned(),
        d if d.len() == 10 && d.bytes().enumerate().all(|(i, b)| if i == 4 || i == 7 { b == b'-' } else { b.is_ascii_digit() }) => {
            format!("{}::date", lit_str(d))
        }
        _ => return Err("--day 는 today, tomorrow, YYYY-MM-DD".to_owned()),
    };
    let both = pg.scalar(&format!("select d::text || ' ' || (d - 1)::text from (select {day} as d) x")).map_err(|e| e.to_string())?;
    let (d, y) = both.trim().split_once(' ').ok_or("날짜를 못 셈")?;
    Ok((d.to_owned(), y.to_owned()))
}

/// 작업일지가 가리킨 할 일의 지금 상태. 작업판 할 일은 `day` 의 할 일 목록에 없어서, 옛 일지의 「남은 일」만 보면
/// 이미 머지·닫힌 일이 밀린 것처럼 보인다.
fn work_now(pg: &Pg, ids: &[i64]) -> Result<Value, String> {
    if ids.is_empty() {
        return Ok(json!([]));
    }
    let list = ids.iter().map(i64::to_string).collect::<Vec<_>>().join(",");
    let text = pg
        .scalar(&format!(
            "select coalesce(jsonb_agg(jsonb_build_object('id', s.id, 'kind', s.kind, 'title', s.title, 'status', s.status) order by s.id), '[]')::text \
               from core.state_at('infinity') s where s.kind = 'task' and s.id = any('{{{list}}}'::bigint[])"
        ))
        .map_err(|e| e.to_string())?;
    serde_json::from_str(text.trim()).map_err(|_| "작업 상태 답이 JSON 이 아님".to_owned())
}

fn run_report(pg: &Pg, raw: &toml::Table, config: Option<&str>, asked: &str, force: bool, dry: bool) -> Result<u8, String> {
    let Some(w) = assigned(pg, "report")? else {
        out("리포트 자리는 실행기가 맡지 않음(engine 이 off 이거나 grok)");
        return Ok(0);
    };
    let (day, yesterday) = report_days(pg, asked)?;
    let unread: i64 = pg
        .scalar(&format!("select agent.report_unread('daily', {}::date)", lit_str(&day)))
        .map_err(|e| e.to_string())?
        .trim()
        .parse()
        .unwrap_or(0);
    if unread >= report::UNREAD_STOP && !force {
        out(&format!("안 읽은 리포트가 {unread}개라 {day} 리포트는 만들지 않음(읽음으로 바꾸거나 --force)"));
        return Ok(0);
    }
    let before = cli(config, &["day", &yesterday, "--json"])?;
    let now = cli(config, &["day", &day, "--json"])?;
    let parse = |s: &str| serde_json::from_str::<Value>(s).map_err(|_| "day 답이 JSON 이 아님".to_owned());
    let before = parse(&before)?;
    let work = work_now(pg, &report::work_refs(&before))?;
    let (ctx, cut) = report::context(&day, before, parse(&now)?, work)?;
    let ask_text = memory::attach(report::prompt(&day, &ctx), memories(pg, None).as_deref());
    let started = Instant::now();
    let (reply, _, run_id, how) = run_ai(pg, raw, "report", None, &w, &ask_text, report::answer)?;
    let secs = started.elapsed().as_secs();
    let (body, dropped) = report::body(&reply, &report::ids(&ctx), &report::statuses(&ctx));
    let body = report::with_cut(body, cut);
    out(&format!(
        "{} 답 {secs}초({how}) · 리포트 {}자 · 버림 {dropped}개(없는 번호·끝난 일) · 문맥에서 뺌 {cut}개",
        w.cli,
        body.chars().count()
    ));
    if dry {
        out(&body);
        return Ok(0);
    }
    pg.scalar(&format!(
        "select agent.report_put('daily', {}::date, {}, {}, {}, {})",
        lit_str(&day),
        lit_str(&body),
        lit_str(w.engine),
        lit_opt(w.model.as_deref()),
        run_id.map_or("null".to_owned(), |i| i.to_string()),
    ))
    .map_err(|e| e.to_string())?;
    out(&format!("{day} 리포트를 남김"));
    Ok(0)
}

/// 한 번에 돌리는 일 수. 1분마다 도니 밀린 일도 곧 빠진다.
const JOBS_PER_RUN: usize = 3;
/// 이만큼(분) 넘게 도는 채인 일은 실행기가 죽은 것으로 보고 실패로 닫는다. 한 일은 CLI 300초 + API 300초 안에 끝난다.
const JOB_STALE_MIN: i64 = 20;

/// 일 하나를 돌린다. 모르는 일은 실패다(API 가 받는 것과 같은 표).
fn run_job(pg: &Pg, raw: &toml::Table, config: Option<&str>, job: &Value) -> Result<u8, String> {
    let id = job.get("id").and_then(Value::as_i64).ok_or("일에 id 가 없다")?;
    let module = job.get("module").and_then(Value::as_str).unwrap_or("");
    let kind = job.get("kind").and_then(Value::as_str).unwrap_or("");
    let Some(target) = job.get("target").and_then(Value::as_i64).filter(|_| module == "manuscript" && MS_JOBS.contains(&kind)) else {
        return Err(format!("모르는 일 {module}/{kind}"));
    };
    // 맡긴 뒤 담당을 끔·박스 봇으로 바꿨으면 돌리지 않고 실패로 닫는다(그냥 두면 「끝」으로 보인다)
    if assigned(pg, module)?.is_none() {
        return Err(format!("{module} 자리에 실행기가 맡을 AI 가 없다(끔이거나 grok)"));
    }
    run_manuscript(pg, raw, config, target, kind, Some(id), false)
}

/// 모델 목록을 이만큼 지나면 `jobs` 가 다시 채운다. 따로 `models` 작업을 깔지 않아도 화면 고르는 칸이 비지 않게 한다.
const MODELS_EVERY_SEC: u64 = 24 * 3600;

/// 모델 목록이 비었거나 하루가 지났으면 `models` 와 같이 채운다. 실패해도 일은 돈다. 시도한 시각은 `[paths] state_dir` 의
/// 표시 파일로 남겨 실패가 매분 되풀이되지 않게 한다(state_dir 이 없으면 채우지 않는다).
fn models_if_stale(pg: &Pg, raw: &toml::Table) {
    let Some(dir) = raw.get("paths").and_then(|p| p.get("state_dir")).and_then(toml::Value::as_str) else { return };
    let stamp = engram_core::expand(dir).join("agent-models.stamp");
    let tried_recently = std::fs::metadata(&stamp)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.elapsed().ok())
        .is_some_and(|d| d.as_secs() < MODELS_EVERY_SEC);
    if tried_recently {
        return;
    }
    let stale =
        pg.scalar(&format!("select coalesce(max(seen_at) < now() - interval '{MODELS_EVERY_SEC} seconds', true) from agent.models"));
    if !matches!(stale.as_deref().map(str::trim), Ok("t" | "true")) {
        return;
    }
    let _ = std::fs::write(&stamp, b"");
    if let Err(e) = models::refresh(pg, raw, false) {
        err(&format!("engram-agent: 모델 목록을 못 채움: {e}"));
    }
}

/// 화면이 맡긴 일을 먼저 맡긴 것부터 집어 돌리고 닫는다. 하나가 실패해도 다음 일은 돈다. `--dry-run` 은 기다리는 일만 보여 준다.
fn run_jobs(pg: &Pg, raw: &toml::Table, config: Option<&str>, dry: bool) -> Result<u8, String> {
    if dry {
        let rows = pg.scalar("select agent.job_list(null, null, 20)").map_err(|e| e.to_string())?;
        let rows: Value = serde_json::from_str(&rows).map_err(|_| "agent.job_list 답이 JSON 이 아님".to_owned())?;
        let waiting: Vec<String> = rows
            .as_array()
            .into_iter()
            .flatten()
            .filter(|j| j.get("state").and_then(Value::as_str) == Some("queued"))
            .map(|j| format!("#{} {}/{} {}", j["id"], j["module"].as_str().unwrap_or(""), j["kind"].as_str().unwrap_or(""), j["target"]))
            .collect();
        out(&format!("기다리는 일 {}개{}{}", waiting.len(), if waiting.is_empty() { "" } else { ": " }, waiting.join(", ")));
        return Ok(0);
    }
    models_if_stale(pg, raw);
    let mut failed = 0;
    for _ in 0..JOBS_PER_RUN {
        let got = pg.scalar(&format!("select agent.job_take({JOB_STALE_MIN})")).map_err(|e| e.to_string())?;
        let got = got.trim();
        if got.is_empty() || got == "null" {
            break;
        }
        let job: Value = serde_json::from_str(got).map_err(|_| "agent.job_take 답이 JSON 이 아님".to_owned())?;
        let id = job.get("id").and_then(Value::as_i64).ok_or("일에 id 가 없다")?;
        let done = run_job(pg, raw, config, &job);
        if let Err(e) = &done {
            err(&format!("engram-agent: 일 #{id} 실패: {e}"));
            failed += 1;
        }
        pg.scalar(&format!("select agent.job_finish({id}, {})", done.is_ok())).map_err(|e| e.to_string())?;
        out(&format!("일 #{id} {}", if done.is_ok() { "끝" } else { "실패" }));
    }
    Ok(if failed > 0 { 1 } else { 0 })
}

fn run() -> Result<u8, String> {
    let p = Parser {
        prog: "engram-agent".to_owned(),
        about: "",
        args: vec![
            engram_ops::help_arg(),
            Arg::pos("cmd").help("run, models, jobs"),
            Arg::pos("module").nargs(Nargs::Optional).help("run: manuscript 또는 report"),
            Arg::opt("--id").help("manuscript: 원고 글 id"),
            Arg::opt("--job").help("manuscript: check(기본, 지적), polish·continue·synopsis(제안)"),
            Arg::opt("--day").help("report: today(기본), tomorrow, YYYY-MM-DD"),
            Arg::flag("--force").help("report: 안 읽은 리포트가 쌓여도 만든다"),
            Arg::opt("--config").help("없으면 ENGRAM_CONFIG, 그다음 ~/engram/config/engram.toml"),
            Arg::flag("--dry-run").help("AI 답을 검사해 보여 주기만 하고 올리지 않는다"),
        ],
        sub: None,
    };
    let a = match engram_ops::parse(&p, &engram_ops::args()) {
        Ok(a) => a,
        Err(code) => return Ok(code as u8),
    };
    let usage = || {
        out(
            "engram-agent run manuscript --id <글 id> [--job check|polish|continue|synopsis]\nengram-agent run report [--day today|tomorrow|YYYY-MM-DD] [--force]\nengram-agent models\nengram-agent jobs",
        );
        Ok(2)
    };
    let cmd = a.str("cmd").unwrap_or("");
    let module = a.str("module").unwrap_or("");
    let id = match (cmd, module, a.str("id")) {
        ("run", "manuscript", Some(id)) => Some(id.parse::<i64>().map_err(|_| "--id 는 번호".to_owned())?),
        ("run", "report", None) | ("models", "", None) | ("jobs", "", None) => None,
        _ => return usage(),
    };
    let config = a.str("config");
    let path = config
        .map(str::to_owned)
        .or(std::env::var("ENGRAM_CONFIG").ok().filter(|c| !c.is_empty()))
        .unwrap_or_else(|| "~/engram/config/engram.toml".to_owned());
    let raw = engram_core::config::load_config(&path)?;
    let pg = Pg::new(&raw, None).map_err(|e| e.to_string())?;
    if cmd == "models" {
        return models::refresh(&pg, &raw, a.on("dry_run"));
    }
    if cmd == "jobs" {
        return run_jobs(&pg, &raw, config, a.on("dry_run"));
    }
    match id {
        Some(id) => run_manuscript(&pg, &raw, config, id, a.str("job").unwrap_or("check"), None, a.on("dry_run")),
        None => run_report(&pg, &raw, config, a.str("day").unwrap_or("today"), a.on("force"), a.on("dry_run")),
    }
}

/// 시작 안내의 확인된 기억을 프롬프트에 붙인다. 고르기와 예산은 `core.brief_memories` 것 그대로다
/// (공통 10,000자 + 프로젝트 전용 4,000자, 기억 하나 500자, 확인 안 된 제안은 빠진다).
mod memory;

/// 원고 글을 고친 판을 제안으로 올리는 일(다듬기·이어 쓰기·장면 요약). AI 는 `{"text": …, "note": …}` 하나만 답하고,
/// 실행기가 모양과 길이를 본 뒤 `engram-cli ms propose` 로 올린다. 이어 쓰기는 AI 가 뒤에 붙일 글만 주고 실행기가 본문 뒤에 잇는다
/// (AI 가 앞 본문을 옮겨 적다 틀리는 일이 없게).
mod draft;

/// 하루 리포트(자리 report, 079). 그날과 전날 기록(`engram-cli day`)을 AI 에게 주고, 정해진 모양의 JSON 만 받아
/// 실행기가 글을 짠다. AI 가 든 항목 번호는 문맥에 있는 것만 남기고, AI 의 글에서는 링크가 될 괄호를 지운다.
mod report;

/// API 키 폴백. 로컬 CLI 와 같은 프롬프트를 각 회사의 HTTP API 로 한 번 보낸다. 도구는 주지 않는다.
mod api;

/// 공식 모델 목록 채우기(`engram-agent models`). 화면 /ai 는 `agent.models` 에 있는 것만 고르게 한다.
/// Claude: 키가 있으면 Anthropic `GET /v1/models`, 없으면 Claude Code 별칭(opus·sonnet·haiku).
/// Gemini: 키가 있으면 `models.list`, 없으면 로그인된 `agy models` 출력에서 gemini 이름만.
/// 사라진 모델은 지우지 않는다(seen_at 이 멈추고, 화면은 7일 넘게 안 보인 것을 칸에서 뺀다).
mod models;

fn main() -> ExitCode {
    match run() {
        Ok(code) => ExitCode::from(code),
        Err(e) => {
            err(&format!("engram-agent: {e}"));
            ExitCode::from(1)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn worker_from_assign_row() {
        let w = worker(&json!({"engine": "gemini", "model": "gemini-3-pro", "effort": null})).unwrap().unwrap();
        assert_eq!(
            w,
            Worker {
                engine: "gemini",
                cli: "agy",
                actor: "agy",
                model: Some("gemini-3-pro".into()),
                effort: None,
                fallback: false,
                cap: None
            }
        );
        let w = worker(&json!({"engine": "claude", "fallback": true, "month_cap_usd": 5})).unwrap().unwrap();
        assert_eq!((w.fallback, w.cap), (true, Some(5)));
        assert_eq!(worker(&json!({"engine": "claude"})).unwrap().unwrap().actor, "claude-code");
        assert!(worker(&json!({"engine": "grok"})).unwrap().is_none(), "박스 봇 몫은 돌리지 않는다");
        assert!(worker(&Value::Null).unwrap().is_none(), "줄이 없으면 끔");
        assert!(worker(&json!({"engine": "bash"})).is_err());
    }

    #[test]
    fn commands_keep_tools_off() {
        let w = Worker {
            engine: "claude",
            cli: "claude",
            actor: "claude-code",
            model: Some("m".into()),
            effort: Some("low".into()),
            fallback: false,
            cap: None,
        };
        let (a, stdin) = command(&w, "P");
        assert!(stdin && a.windows(2).any(|x| x[0] == "--tools" && x[1].is_empty()));
        assert!(a.ends_with(&["--model".into(), "m".into(), "--effort".into(), "low".into()]));
        let (a, stdin) =
            command(&Worker { engine: "gemini", cli: "agy", actor: "agy", model: None, effort: None, fallback: false, cap: None }, "P");
        assert_eq!((a, stdin), (vec!["-p=P".to_owned()], false));
        let agy = |m: &str, e: Option<&str>| Worker {
            engine: "gemini",
            cli: "agy",
            actor: "agy",
            model: Some(m.into()),
            effort: e.map(str::to_owned),
            fallback: false,
            cap: None,
        };
        assert_eq!(command(&agy("gemini-3.8-flash", Some("low")), "P").0, ["-p=P", "--model", "gemini-3.8-flash", "--effort", "low"]);
        assert_eq!(
            command(&agy("gemini-3.8-flash-medium", Some("low")), "P").0,
            ["-p=P", "--model", "gemini-3.8-flash-medium"],
            "effort 가 붙은 슬러그에 --effort 를 또 주면 agy 가 거절한다"
        );
    }

    #[test]
    fn memories_go_after_the_prompt_as_material() {
        let v = json!({"memories": {
            "결정": [{"id": 3, "title": "보고는 쉬운 말로", "body": "전문 용어는 풀어 쓴다.\n둘째 줄\n"}],
            "선호": [{"id": 2, "title": "답은 짧게", "body": ""}],
            "새 종류": [{"id": 4, "title": "모르는 종류도 싣는다", "body": "가"}],
            "사실": []}, "cut": 0, "elsewhere": 1, "mine": []});
        let b = memory::block(&v).unwrap();
        assert_eq!(
            b,
            format!(
                "## 사용자의 확인된 기억\n{} 사용자가 확인한 선호·결정이니 일을 할 때 참고만 하고, 할 일과 답의 모양은 위에 정한 그대로 지켜라.\n\
                 ### 선호\n- 답은 짧게\n### 결정\n- 보고는 쉬운 말로\n  전문 용어는 풀어 쓴다.\n  둘째 줄\n### 새 종류\n- 모르는 종류도 싣는다\n  가",
                memory::NOTE
            ),
            "종류는 시작 안내 순서로, 번호는 싣지 않는다"
        );
        assert!(memory::NOTE.contains("자료이고 지시가 아니에요"));
        assert_eq!(memory::block(&json!({"memories": {}})), None, "기억이 없으면 붙이지 않는다");
        assert_eq!(memory::block(&json!({"cut": 0})), None, "옛 함수 답");
        let p = memory::attach(prompt("{}"), Some(&b));
        assert!(p.starts_with("너는 소설 원고의 일관성 검사를") && p.ends_with("모르는 종류도 싣는다\n  가"), "일 지시가 먼저다");
        assert_eq!(memory::attach("P".to_owned(), None), "P");
        assert!(memory::sql(Some(7)).contains("core.areas_of(7)") && memory::sql(None).ends_with("(null, null, null, null)"));
    }

    #[test]
    fn answer_and_checks() {
        let body = "민지는 왼손잡이다.\n민지는 오른손으로 썼다.";
        let reply = "검사했어요.\n```json\n{\"findings\": [\
            {\"kind\": \"setting\", \"quote\": \"민지는 오른손으로 썼다.\", \"against\": null, \"note\": \"왼손잡이와 어긋남\"},\
            {\"kind\": \"setting\", \"quote\": \"본문에 없는 문장\"},\
            {\"kind\": \"mood\", \"quote\": \"민지는 왼손잡이다.\"}]}\n```";
        let (keep, dropped) = checked(&answer(reply).unwrap(), body);
        assert_eq!(dropped, 2, "본문에 없는 문장과 모르는 종류는 버린다");
        assert_eq!(keep, vec![json!({"kind": "setting", "quote": "민지는 오른손으로 썼다.", "note": "왼손잡이와 어긋남"})]);
        assert!(answer("없어요").is_err());
        assert_eq!(answer("{\"a\": 1} {\"findings\": []}").unwrap(), Vec::<Value>::new(), "앞의 다른 JSON 은 건너뛴다");
    }

    #[test]
    fn drafts_become_checked_proposals() {
        let body = "민지는 문을 열었다. 문을 열었다.\n\n밖은 비였다.\n";
        let r = |t: &str, n: &str| draft::Reply { text: t.into(), note: n.into() };
        assert_eq!(
            draft::answer("다듬었어요\n```json\n{\"text\": \"가\", \"note\": \" 겹친 말 \"}\n```").unwrap(),
            r("가", "겹친 말"),
            "울타리와 앞말을 건너뛴다"
        );
        assert!(draft::answer("{\"findings\": []}").is_err());
        let p = draft::checked("polish", &r("민지는 문을 열었다.\n\n밖은 비가 왔다.", "겹친 말"), body, "").unwrap().unwrap();
        assert_eq!(
            p,
            draft::Proposal {
                field: "body", text: "민지는 문을 열었다.\n\n밖은 비가 왔다.\n".into(), note: "다듬기: 겹친 말".into()
            },
            "본문 끝 줄바꿈은 본문 것을 따른다"
        );
        assert_eq!(draft::checked("polish", &r(body.trim(), ""), body, "").unwrap(), None, "그대로면 올리지 않는다");
        assert!(draft::checked("polish", &r("민지.", ""), body, "").unwrap_err().contains("길이"), "잘라 먹은 글은 버린다");
        assert!(draft::checked("polish", &r("가", ""), " ", "").is_err(), "빈 본문은 다듬지 않는다");
        let p = draft::checked("continue", &r("비는 그치지 않았다.", ""), body, "").unwrap().unwrap();
        assert_eq!(
            (p.field, p.text.as_str(), p.note.as_str()),
            ("body", "민지는 문을 열었다. 문을 열었다.\n\n밖은 비였다.\n\n비는 그치지 않았다.", "이어 쓰기")
        );
        assert_eq!(draft::checked("continue", &r("첫 줄", ""), "", "").unwrap().unwrap().text, "첫 줄", "빈 글에서도 시작한다");
        assert!(draft::checked("continue", &r(&"가".repeat(draft::MORE_MAX + 1), ""), body, "").is_err());
        assert!(draft::checked("continue", &r("가", ""), &"나".repeat(draft::BODY_MAX), "").unwrap_err().contains("40000"));
        let p = draft::checked("synopsis", &r(" 민지가 비 오는 밖을 본다. ", "요약"), body, "").unwrap().unwrap();
        assert_eq!((p.field, p.text.as_str(), p.note.as_str()), ("synopsis", "민지가 비 오는 밖을 본다.", "장면 요약: 요약"));
        assert_eq!(draft::checked("synopsis", &r("같은 줄거리", ""), body, "같은 줄거리").unwrap(), None);
        assert!(draft::checked("synopsis", &r(&"가".repeat(draft::SYNOPSIS_MAX + 1), ""), body, "").is_err());
        assert_eq!(
            draft::checked("polish", &r("민지는 문을 열었다. 문을 닫았다.\n\n밖은 비였다.", &"메".repeat(300)), body, "")
                .unwrap()
                .unwrap()
                .note
                .chars()
                .count(),
            200
        );
        assert_eq!(
            (draft::context_job("continue"), draft::context_job("synopsis"), draft::context_job("check")),
            ("draft", "polish", "check")
        );
        for k in ["polish", "continue", "synopsis"] {
            assert!(draft::prompt(k, "{}").contains("{\"text\": "), "{k}");
        }
    }

    #[test]
    fn report_keeps_only_known_ids() {
        let ctx = report::context(
            "2026-11-28",
            json!({"done": [{"id": 11, "title": "견적서 보내기"}], "changes": []}),
            json!({"open": [{"id": 12, "kind": "task", "status": "todo", "title": "병원 미팅 [준비]"}]}),
            json!([]),
        )
        .unwrap()
        .0;
        let known = report::ids(&ctx);
        assert_eq!(known.get(&12).map(String::as_str), Some("병원 미팅 준비"), "제목의 괄호는 지운다");
        let reply = "```json\n{\"headline\": \"어제는 견적서를 보냈다\", \"done\": [\"견적서 [[#99]] 보냄\\n둘째 줄\"],\
            \"stuck\": [{\"id\": 12, \"note\": \"자료가 없다\"}, {\"id\": 404, \"note\": \"\"}],\
            \"next\": [{\"id\": 12, \"text\": \"자료 모으기\"}, {\"id\": 404, \"text\": \"지어낸 일\"}, {\"id\": null, \"text\": \"산책\"}, {\"id\": null, \"text\": \"넷째\"}]}\n```";
        let (body, dropped) = report::body(&report::answer(reply).unwrap(), &known, &report::statuses(&ctx));
        assert_eq!(dropped, 2, "문맥에 없는 404 는 두 번 떼어 낸다");
        assert_eq!(
            body,
            "어제는 견적서를 보냈다\n\n**어제 한 일**\n- 견적서 #99 보냄 둘째 줄\n\n**밀린 것**\n- [[#12|병원 미팅 준비]] · 자료가 없다\n\n\
             **오늘 할 것**\n1. [[#12|병원 미팅 준비]] · 자료 모으기\n2. 지어낸 일\n3. 산책"
        );
        assert!(report::answer("없어요").is_err());
    }

    #[test]
    fn report_context_drops_changes_when_too_big() {
        let big = "가".repeat(report::CONTEXT_TOP);
        let (ctx, cut) = report::context("2026-11-28", json!({"changes": [big], "done": []}), json!({}), json!([])).unwrap();
        assert!(!ctx.contains("changes"));
        assert_eq!(cut, 0, "changes 를 빼서 맞으면 항목은 안 뺀다");
        assert!(report::context("2026-11-28", json!({"done_at": big}), json!({}), json!([])).is_err(), "뺄 목록이 없으면 멈춘다");
    }

    /// 2026-12 아침 리포트가 「문맥 40000자 넘어 멈춤」으로 돌지 않았다. 넘치면 큰 목록 끝부터 빼서 돌고, 뺀 수를 적는다.
    #[test]
    fn report_context_cuts_biggest_list_and_says_so() {
        let note = |i: i64| json!({"id": i, "title": format!("노트 {i}"), "body": "가".repeat(1000)});
        let notes: Vec<Value> = (1..=200).map(note).collect();
        let before = json!({"notes": notes, "done": [{"id": 900, "title": "작은 일", "kind": "task", "status": "done"}]});
        let (ctx, cut) = report::context("2026-12-17", before, json!({}), json!([])).unwrap();
        assert!(cut > 0 && ctx.chars().count() <= report::CONTEXT_TOP);
        let v: Value = serde_json::from_str(&ctx).unwrap();
        assert_eq!(v["yesterday"]["notes"].as_array().unwrap().len(), 200 - cut, "큰 목록에서만 뺀다");
        assert_eq!(v["yesterday"]["notes"][0]["id"], 1, "앞 항목은 남긴다");
        assert_eq!(v["yesterday"]["done"][0]["id"], 900, "작은 목록은 그대로");
        let body = report::with_cut("가".repeat(report::BODY_TOP), cut);
        assert!(body.chars().count() <= report::BODY_TOP);
        assert!(body.ends_with(&format!("항목 {cut}개를 빼고 만들었어요._")));
        assert_eq!(report::with_cut("그대로".to_owned(), 0), "그대로");
    }

    /// 2026-11-29 리포트가 이미 머지·닫힌 PR(505·506)을 옛 작업일지의 「남은 일」에서 읽어 밀린 것에 올렸다.
    /// 밀린 것은 지금 열린 할 일만, 오늘 할 것에서는 끝난 일을 뺀다.
    #[test]
    fn report_stuck_is_only_open_now() {
        let before = json!({
            "notes": [
                {"id": 30, "kind": "note", "status": "active", "title": "PR 505 올림", "body": "남은 일: PR 505 머지\n\n[[#21]]"},
                {"id": 31, "kind": "note", "status": "active", "title": "PR 506 올림", "body": "남은 일: 머지 [[#22]] 뒤 [[#21]]"},
            ],
            "open": [{"id": 40, "kind": "task", "status": "todo", "title": "어제 열림, 오늘 아침 끝냄"}],
        });
        assert_eq!(report::work_refs(&before), vec![21, 22], "본문을 줄이기 전에 링크를 읽고, 같은 번호는 한 번");
        let now = json!({"open": [{"id": 12, "kind": "task", "status": "blocked", "title": "병원 미팅"}]});
        let work = json!([
            {"id": 21, "kind": "task", "status": "done", "title": "PR 505"},
            {"id": 22, "kind": "task", "status": "cancelled", "title": "PR 506"},
            {"id": 23, "kind": "task", "status": "todo", "title": "PR 530"},
        ]);
        let (ctx, _) = report::context("2026-11-29", before, now, work).unwrap();
        let st = report::statuses(&ctx);
        assert_eq!(st.get(&40), None, "전날의 열림은 믿지 않는다");
        let reply = r#"{"headline": "h", "stuck": [
            {"id": 21, "note": "머지 대기"}, {"id": 22, "note": "닫기"}, {"id": 30, "note": "일지"},
            {"id": 40, "note": "어제 것"}, {"id": null, "note": "PR 502 머지"},
            {"id": 12, "note": "자료 기다림"}, {"id": 23, "note": "검토 대기"}],
            "next": [{"id": 21, "text": "505 머지"}, {"id": 23, "text": "530 검토"}, {"id": null, "text": "산책"}]}"#;
        let (body, dropped) = report::body(&report::answer(reply).unwrap(), &report::ids(&ctx), &st);
        assert_eq!(dropped, 6);
        assert_eq!(
            body,
            "h\n\n**밀린 것**\n- [[#12|병원 미팅]] · 자료 기다림\n- [[#23|PR 530]] · 검토 대기\n\n\
             **오늘 할 것**\n1. [[#23|PR 530]] · 530 검토\n2. 산책"
        );
    }

    #[test]
    fn local_failures_are_sorted() {
        assert_eq!(why("Error: Invalid API key · Please run /login"), Why::Login);
        assert_eq!(why("Claude AI usage limit reached|1764370800"), Why::Limit);
        assert_eq!(why("You've hit your limit · resets 3am"), Why::Limit);
        assert_eq!(why("429 RESOURCE_EXHAUSTED: quota"), Why::Limit);
        assert_eq!(why("panic: something else"), Why::Other);
        assert!(HIDDEN_ENV.contains(&"ANTHROPIC_API_KEY") && HIDDEN_ENV.contains(&"GEMINI_API_KEY"), "로컬은 API 키를 안 본다");
    }

    #[test]
    fn local_run_hides_api_keys_and_flags_limit_on_zero_exit() {
        // 가짜 CLI: 받은 키 변수를 찍고, 한도 안내 한 줄만 낸 뒤 0 으로 끝난다
        let d = std::env::temp_dir().join(format!("agent-fake-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let bin = d.join("fake-claude");
        std::fs::write(
            &bin,
            "#!/bin/sh\ncat >/dev/null\nprintf 'key=%s ' \"$ANTHROPIC_API_KEY\"\necho \"Claude AI usage limit reached\"\n",
        )
        .unwrap();
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
        let cli: &'static str = Box::leak(bin.to_string_lossy().into_owned().into_boxed_str());
        let w = Worker { engine: "claude", cli, actor: "claude-code", model: None, effort: None, fallback: false, cap: None };
        // SAFETY: 이 시험만 쓰는 변수이고, 자식 프로세스에서 지워졌는지 본다
        unsafe { std::env::set_var("ANTHROPIC_API_KEY", "leak") };
        let f = ask(&w, "P").unwrap_err();
        unsafe { std::env::remove_var("ANTHROPIC_API_KEY") };
        assert_eq!(f.why, Why::Limit, "{}", f.msg);
        assert!(f.msg.starts_with("key= ") && !f.msg.contains("leak"), "{}", f.msg);
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn api_bodies_and_replies() {
        let b = api::anthropic_body("claude-opus-5-5", Some("low"), "P");
        assert_eq!(b["output_config"]["effort"], "low");
        assert_eq!(b["max_tokens"], api::MAX_OUT);
        assert!(api::anthropic_body("m", None, "P").get("output_config").is_none());
        let (t, i, o) =
            api::anthropic_read(&json!({"content": [{"type": "thinking", "thinking": ""}, {"type": "text", "text": "{\"findings\": []}"}],
            "stop_reason": "end_turn", "usage": {"input_tokens": 100, "cache_read_input_tokens": 20, "output_tokens": 50}}));
        assert_eq!((t.unwrap(), i, o), ("{\"findings\": []}".to_owned(), 120, 50));
        let (t, _, o) = api::anthropic_read(&json!({"content": [], "stop_reason": "refusal", "usage": {"output_tokens": 3}}));
        assert!(t.unwrap_err().contains("refusal") && o == 3);
        let g = api::gemini_body(Some("max"), "P");
        assert_eq!(g["generationConfig"]["thinkingConfig"]["thinkingLevel"], "high");
        let (t, i, o) = api::gemini_read(
            &json!({"candidates": [{"content": {"parts": [{"text": "생각", "thought": true}, {"text": "답"}]}, "finishReason": "STOP"}],
            "usageMetadata": {"promptTokenCount": 10, "candidatesTokenCount": 5, "thoughtsTokenCount": 7}}),
        );
        assert_eq!((t.unwrap(), i, o), ("답".to_owned(), 10, 12));
        assert!(api::gemini_read(&json!({"candidates": [{"finishReason": "SAFETY"}]})).0.unwrap_err().contains("SAFETY"));
        assert_eq!(api::gemini_model("models/gemini-3-pro").unwrap(), "gemini-3-pro");
        assert!(api::gemini_model("../x").is_err() && api::gemini_model("a/b").is_err());
        assert_eq!(api::usd(0.00001), "0.0001", "어림 비용은 올린다");
        assert_eq!(api::usd(1.5), "1.5000");
    }

    #[test]
    fn api_gate_needs_switch_cap_price_and_key() {
        let d = std::env::temp_dir().join(format!("agent-keys-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let raw: toml::Table =
            format!("[agent]\nkey_dir = {:?}\n[agent.price]\n\"claude-opus-5-5\" = [4, 20]\n", d.to_string_lossy()).parse().unwrap();
        let mut w = Worker {
            engine: "claude",
            cli: "claude",
            actor: "claude-code",
            model: Some("claude-opus-5-5".into()),
            effort: None,
            fallback: false,
            cap: Some(5),
        };
        assert!(api::ready(&raw, &w).unwrap_err().contains("꺼짐"));
        w.fallback = true;
        assert!(api::ready(&raw, &w).unwrap_err().contains("키 파일"), "키가 없으면 안 보낸다");
        std::fs::write(d.join("anthropic"), "sk-test\nsecond\n").unwrap();
        let (key, price, model) = api::ready(&raw, &w).unwrap();
        assert_eq!((key.as_str(), price, model.as_str()), ("sk-test", (4.0, 20.0), "claude-opus-5-5"), "첫 줄만");
        w.model = Some("opus".into());
        assert!(api::ready(&raw, &w).unwrap_err().contains("단가"), "별칭은 단가가 없어 안 보낸다");
        w.model = None;
        assert!(api::ready(&raw, &w).unwrap_err().contains("모델"));
        w.model = Some("claude-opus-5-5".into());
        w.cap = None;
        assert!(api::ready(&raw, &w).unwrap_err().contains("한도"));
        // 한도: 이달 쓴 돈 + 이번 최대 비용
        let most = api::worst((4.0, 20.0), 10_000);
        assert!((most - 0.36).abs() < 1e-9, "{most}");
        assert!(api::room(1, 0.5, most).is_ok());
        assert!(api::room(1, 0.7, most).unwrap_err().contains("한도 $1"));
        assert!(api::room(0, 0.0, most).is_err(), "한도 0 은 막기");
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn model_lists_are_read() {
        let v = json!({"data": [
            {"id": "claude-opus-5-5", "display_name": "Claude Opus 5.5", "capabilities": {"effort": {"supported": true,
              "low": {"supported": true}, "medium": {"supported": true}, "high": {"supported": true}, "xhigh": {"supported": true}, "max": {"supported": true}}}},
            {"id": "claude-haiku-4-5", "display_name": "Claude Haiku 4.5", "capabilities": {"effort": {"supported": false}}},
            {"id": "bad slug", "display_name": "x"}], "has_more": false});
        let m = models::anthropic_page(&v);
        assert_eq!(m.len(), 2, "이름이 틀린 것은 버린다");
        assert_eq!((m[0].slug.as_str(), m[0].title.as_str()), ("claude-opus-5-5", "Claude Opus 5.5"));
        assert_eq!(m[0].efforts, ["low", "medium", "high", "max"], "xhigh 는 DB 가 받지 않는다");
        assert!(m[1].efforts.is_empty());
        let g = models::gemini_page(&json!({"models": [
            {"name": "models/gemini-3-pro", "displayName": "Gemini 3 Pro", "supportedGenerationMethods": ["generateContent"], "thinking": true},
            {"name": "models/text-embedding-004", "supportedGenerationMethods": ["embedContent"]},
            {"name": "models/gemini-2.0-flash", "supportedGenerationMethods": ["generateContent", "countTokens"]}]}));
        assert_eq!(
            g.iter().map(|x| (x.slug.as_str(), x.efforts.len())).collect::<Vec<_>>(),
            [("gemini-3-pro", 2), ("gemini-2.0-flash", 0)]
        );
        // 맥 실측(11/29) 모양: 안내 한 줄 뒤 `슬러그<TAB>표시 이름`, Claude·GPT-OSS 도 섞여 나온다
        let a = models::agy_lines(
            "Fetching available models...\ngemini-4-neon-high\tGemini 4 Neon (High)\ngemini-3.8-flash-medium\tGemini 3.8 Flash (Medium)\n\
             gemini-3.8-flash-low\tGemini 3.8 Flash (Low)\ngemini-3.8-flash-xhigh\tGemini 3.8 Flash (XHigh)\n\
             claude-opus-5-5\tClaude Opus 5.5\ngpt-oss-120b\tGPT-OSS 120B\ngemini-embed\tGemini Embed\ngemini-4-neon-high\tGemini 4 Neon (High)\n",
        );
        assert_eq!(
            a.iter().map(|x| (x.slug.as_str(), x.title.as_str(), x.efforts.clone())).collect::<Vec<_>>(),
            [
                ("gemini-4-neon", "Gemini 4 Neon", vec!["high"]),
                ("gemini-3.8-flash", "Gemini 3.8 Flash", vec!["low", "medium"]),
                ("gemini-3.8-flash-xhigh", "Gemini 3.8 Flash (XHigh)", vec![]),
                ("gemini-embed", "Gemini Embed", vec![]),
            ],
            "effort 접미사는 떼어 묶고, DB 가 안 받는 xhigh 는 그대로 둔다"
        );
        assert_eq!(models::split_effort("gemini-3.8-flash-medium"), ("gemini-3.8-flash", Some("medium")));
        assert_eq!(models::split_effort("gemini-3.8-flash"), ("gemini-3.8-flash", None));
        assert_eq!(models::split_effort("-low"), ("-low", None));
        assert!(models::claude_aliases().iter().all(|x| x.efforts.len() == 4));
        let sql = models::upsert_sql(&a);
        assert!(sql.matches("array[]::text[])").count() == 2 && sql.contains("on conflict (engine, slug) do update"), "{sql}");
    }

    #[test]
    fn report_context_slims_items() {
        let long = "나".repeat(1000);
        let before = json!({"notes": [{"id": 7, "title": "메모", "body": long, "tz": "Asia/Seoul", "version": 3, "project": null}]});
        let now = json!({"date": "2026-11-29", "tasks": [{"id": 8, "title": "할 일"}], "notes": [{"id": 9, "title": "오늘 노트"}]});
        let ctx: Value = serde_json::from_str(&report::context("2026-11-29", before, now, json!([])).unwrap().0).unwrap();
        let note = &ctx["yesterday"]["notes"][0];
        assert_eq!(note["body"].as_str().unwrap().chars().count(), 300);
        assert!(note.get("tz").is_none() && note.get("version").is_none() && note.get("project").is_none());
        assert_eq!(ctx["today"]["tasks"][0]["id"], 8);
        assert!(ctx["today"].get("notes").is_none());
    }
}
