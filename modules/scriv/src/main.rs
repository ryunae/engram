//! engram-scriv. 닫힌 `.scriv` 를 원고로 가져오고(미리 보기 → 적용), 원고를 공식 앱으로 내보낸다.
//! `engram-cli ms import|export` 가 곁에 있는 이 실행 파일을 부른다. 글 출력과 종료 코드는 engram-cli 와 같은 규칙이다.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use engram_cli::args::{Act, Arg, Halt, Nargs, Ns, Parser};
use engram_cli::commands::{DEFAULT_CONFIG, parse_failed};
use engram_core::config::load_config;
use engram_core::py::str_of;
use engram_scriv::engram::{self, Api, Fail};
use engram_scriv::pack;
use engram_scriv::plan::{self, Opts, Plan};
use serde_json::{Value, json};

const ROLES: [(&str, &str); 5] = [("chapter", "장"), ("scene", "장면"), ("character", "인물"), ("place", "장소"), ("collection", "컬렉션")];
const LINKS: [(&str, &str); 3] = [("cast", "등장인물"), ("setting", "장소"), ("bookmark", "참조")];

fn parser(cmd: &str) -> Option<Parser> {
    let help = Arg { flags: vec!["-h", "--help"], nargs: Nargs::Zero, act: Act::Help, ..Arg::pos("help").nargs(Nargs::Zero) }
        .help("도움말을 찍고 끝낸다");
    let config = Arg::opt("--config").help("없으면 ENGRAM_CONFIG, 그다음 ~/engram/config/engram.toml");
    let json = Arg::flag("--json").help("결과를 JSON 으로 낸다");
    let (about, rest) = match cmd {
        "import" => (
            "닫힌 .scriv 패키지를 원고로 가져온다. --apply 가 없으면 미리 보기만 하고 아무것도 만들지 않는다",
            vec![
                Arg::pos("path").help(".scriv 패키지 폴더"),
                Arg::flag("--apply").exact().help("미리 본 대로 만든다"),
                Arg::opt("--actor").help("--apply 에 필요하다. 멈춘 적용을 이어 하려면 같은 이름표로 다시 돌린다"),
                Arg::opt("--title").help("원고 이름. 없으면 패키지 이름"),
                Arg::opt("--characters").append().help("인물 시트 폴더로 볼 제목. 여러 번 줄 수 있음(기본: 인물, 등장인물, Characters 등)"),
                Arg::opt("--places").append().help("장소 시트 폴더로 볼 제목. 여러 번 줄 수 있음(기본: 장소, 배경, Places 등)"),
            ],
        ),
        "export" => (
            "원고의 포함된 글을 바인더 차례로 내보낸다. 새 파일만 만들고 있는 패키지는 고치지 않는다",
            vec![
                Arg::pos("id").help("원고(프로젝트) id"),
                Arg::opt("--out").req().help("새로 만들 자리. rtf 는 .zip, scriv 는 .scriv"),
                Arg::opt("--format")
                    .choices(&["rtf", "scriv"])
                    .default(engram_core::json::Value::str("rtf"))
                    .help("rtf(기본): 공식 앱이 가져오는 RTF 파일 나무 zip. scriv: 공식 맥 앱으로 여는 닫힌 패키지(열리지 않으면 rtf)"),
            ],
        ),
        _ => return None,
    };
    let mut args = vec![help, config, json];
    args.extend(rest);
    Some(Parser { prog: format!("engram-cli ms {cmd}"), about, args, sub: None })
}

fn list(a: &Ns, k: &str) -> Vec<String> {
    match a.get(k) {
        engram_core::json::Value::List(items) => items.iter().map(str_of).collect(),
        _ => Vec::new(),
    }
}

fn section(out: &mut Vec<String>, head: &str, rows: &[String]) {
    if !rows.is_empty() {
        out.push(format!("### {head}"));
        out.extend(rows.iter().map(|r| format!("- {r}")));
    }
}

fn withheld(plan: &Plan) -> Vec<String> {
    let word = |k: &str| match k {
        "title" => "제목".to_owned(),
        "body" => "본문".to_owned(),
        "tags" => "태그".to_owned(),
        other => format!("칸 {other}"),
    };
    plan.entries
        .iter()
        .flat_map(|e| {
            e.withheld
                .iter()
                .map(move |(k, rule)| format!("「{}」의 {}: 비밀값으로 보여요({rule}). 이 칸만 비우고 나머지는 넣어요", e.title, word(k)))
        })
        .collect()
}

/// 미리 보기와 적용 결과가 함께 쓰는 줄.
fn summary(plan: &Plan, frame: &[String]) -> Vec<String> {
    let count = |pairs: &[(&str, &str)], of: &dyn Fn(&str) -> usize| {
        pairs.iter().map(|(k, w)| (w, of(k))).filter(|(_, n)| *n > 0).map(|(w, n)| format!("{w} {n}")).collect::<Vec<_>>().join(" · ")
    };
    let chars: usize = plan.entries.iter().map(|e| e.body.chars().filter(|c| !c.is_whitespace()).count()).sum();
    let mut out = vec![format!("글 {}개: {}", plan.entries.len(), count(&ROLES, &|r| plan.entries.iter().filter(|e| e.role == r).count()))];
    out.push(format!("본문 {chars}자{}", plan.draft_target.map(|t| format!(" · 초고 목표 {t}단어")).unwrap_or_default()));
    if !frame.is_empty() {
        out.push(format!("틀 「{}」에 더하는 것: {}", engram::FRAME, frame.join(" · ")));
    }
    let mut tags: Vec<&str> = plan.entries.iter().flat_map(|e| e.tags.iter().map(String::as_str)).collect();
    tags.sort_unstable();
    tags.dedup();
    if !tags.is_empty() {
        out.push(format!("태그: {}", tags.join(", ")));
    }
    if !plan.links.is_empty() || !plan.spots.is_empty() {
        out.push(format!(
            "연결 {}개({}) · 자유 배치 자리 {}개",
            plan.links.len(),
            count(&LINKS, &|k| plan.links.iter().filter(|l| l.2 == k).count()),
            plan.spots.len()
        ));
    }
    let mut skipped = withheld(plan);
    skipped.extend(plan.skipped.iter().cloned());
    section(&mut out, "넣지 않는 것", &skipped);
    section(&mut out, "알아 둘 것", &plan.notes);
    section(&mut out, "적용을 막는 것", &plan.blockers);
    out
}

fn plan_json(plan: &Plan, frame: &[String]) -> Value {
    let entries: Vec<Value> = plan
        .entries
        .iter()
        .map(|e| {
            json!({"key": e.key, "parent": e.parent, "title": e.title, "role": e.role, "chars": e.body.chars().count(), "tags": e.tags,
                   "props": e.props, "withheld": e.withheld.iter().map(|(k, rule)| json!({"field": k, "rule": rule})).collect::<Vec<_>>()})
        })
        .collect();
    json!({"title": plan.title, "source": plan.source, "format": plan.format, "draft_target": plan.draft_target, "entries": entries,
           "frame_adds": frame, "links": plan.links.iter().map(|(f, t, k)| json!({"from": f, "to": t, "kind": k})).collect::<Vec<_>>(),
           "spots": plan.spots.iter().map(|(h, c, x, y)| json!({"holder": h, "item": c, "x": x, "y": y})).collect::<Vec<_>>(),
           "skipped": plan.skipped, "notes": plan.notes, "blockers": plan.blockers})
}

fn import(a: &Ns, api: &Api) -> Result<String, Fail> {
    let path = PathBuf::from(str_of(a.get("path")));
    let actor = a.str("actor").filter(|s| !s.is_empty());
    if a.on("apply") && actor.is_none() {
        return Err(Fail::Say("--apply 에는 --actor 가 있어야 해요".to_owned()));
    }
    let project = pack::read(&path).map_err(Fail::Say)?;
    let opts = Opts { title: a.str("title").map(str::to_owned), characters: list(a, "characters"), places: list(a, "places") };
    let mut plan = plan::plan(&project, &opts);
    engram::check(api, &mut plan)?;
    let Some(actor) = actor.filter(|_| a.on("apply")) else {
        let (mut current, _) = engram::frame(api)?;
        if current.is_empty() {
            // 틀이 아직 없으면 적용이 먼저 만든다(/ms/init). 그때 더할 선택지를 미리 보이려고 빈 칸으로 둔다
            current = ["label", "scene_status", "role"].iter().map(|n| serde_json::json!({"name": n})).collect();
        }
        let (_, adds) = engram::frame_plan(&current, &plan);
        if a.on("json") {
            return Ok(plan_json(&plan, &adds).to_string());
        }
        let mut out = vec![format!("## 미리 보기: {} → 원고 「{}」 (스크리브너 {} 형식)", path.display(), plan.title, plan.format)];
        out.extend(summary(&plan, &adds));
        out.push(String::new());
        out.push(if plan.blockers.is_empty() {
            "아직 아무것도 만들지 않았어요. 만들려면 같은 명령에 --apply --actor <이름표> 를 붙여요".to_owned()
        } else {
            "이대로는 적용하지 못해요".to_owned()
        });
        return Ok(out.join("\n"));
    };
    let done = engram::apply(api, actor, &plan)?;
    if a.on("json") {
        let mut out = plan_json(&plan, &done.frame);
        out["project"] = json!(done.project);
        out["made"] = json!(done.made);
        out["replayed"] = json!(done.replayed);
        return Ok(out.to_string());
    }
    let again = if done.replayed > 0 { format!(" (새로 {} · 이미 있던 {})", done.made, done.replayed) } else { String::new() };
    let mut out =
        vec![format!("## 가져왔어요: 원고 #{} 「{}」{again}", done.project, plan.title), format!("화면: /write/{}", done.project)];
    out.extend(summary(&plan, &done.frame));
    Ok(out.join("\n"))
}

/// 폴더를 zip 하나로 묶고 폴더는 지운다. macOS 에 든 zip 을 쓴다.
fn zip(dir: &Path, out: &Path) -> Result<(), String> {
    let (parent, name) = (dir.parent().unwrap_or(Path::new(".")), dir.file_name().unwrap_or_default());
    let done = Command::new("/usr/bin/zip").args(["-r", "-q", "-X"]).arg(out).arg(name).current_dir(parent).status();
    if !done.is_ok_and(|s| s.success()) {
        return Err(format!("zip 으로 묶지 못했어요. 파일 나무는 {} 에 그대로 있어요", dir.display()));
    }
    std::fs::remove_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))
}

fn export(a: &Ns, api: &Api) -> Result<String, Fail> {
    let id: i64 = str_of(a.get("id")).parse().map_err(|_| Fail::Say("id 는 숫자예요".to_owned()))?;
    let scriv = a.str("format") == Some("scriv");
    let out = std::path::absolute(str_of(a.get("out"))).map_err(|e| Fail::Say(e.to_string()))?;
    let want = if scriv { "scriv" } else { "zip" };
    if out.extension().is_none_or(|e| e != want) {
        return Err(Fail::Say(format!("--out 은 .{want} 로 끝나야 해요")));
    }
    // 있는 자리에는 쓰지 않는다. 있는 .scriv 는 공식 앱이 열고 있을 수 있다
    if out.exists() {
        return Err(Fail::Say(format!("{} 가 이미 있어요. 있는 파일과 패키지는 고치지 않아요. 새 이름을 주세요", out.display())));
    }
    let got = engram::pull(api, id)?;
    let how = if scriv {
        pack::write(&got.project, &out).map_err(Fail::Say)?;
        "닫힌 .scriv 패키지. 공식 맥 앱에서 바로 열어요. 열리지 않으면 --format rtf 로 내보내세요"
    } else {
        let dir = out.with_extension("");
        pack::write_tree(&got.project, &dir).and_then(|_| zip(&dir, &out)).map_err(Fail::Say)?;
        "RTF 파일 나무 zip. 공식 앱에서는 zip 을 풀고 File ▸ Import ▸ Files… 로 그 폴더를 가져와요. \
         이름 앞 번호가 바인더 차례이고, 줄거리와 라벨 같은 정보는 실려 있지 않아요"
    };
    if a.on("json") {
        return Ok(
            json!({"project": id, "out": out, "format": if scriv { "scriv" } else { "rtf" }, "texts": got.texts, "left_out": got.left_out})
                .to_string(),
        );
    }
    Ok([
        format!("## 내보냈어요: 원고 #{id} 「{}」 → {}", got.project.name, out.display()),
        format!("글 {}개 · 제외했거나 취소해서 뺀 글 {}개(그 아래 글 포함)", got.texts, got.left_out),
        how.to_owned(),
    ]
    .join("\n"))
}

fn run(argv: &[String]) -> i32 {
    let Some(ap) = argv.first().and_then(|c| parser(c)) else {
        eprintln!(
            "쓰는 법: engram-cli ms import <패키지.scriv> [--apply --actor 이름표] | engram-cli ms export <원고 id> --out <자리> [--format rtf|scriv]"
        );
        return 2;
    };
    let a = match ap.parse(&argv[1..]) {
        Ok(a) => a,
        Err(halt @ (Halt::Help(_) | Halt::Usage(_))) => return parse_failed(halt),
    };
    let config = a
        .str("config")
        .filter(|c| !c.is_empty())
        .map(str::to_owned)
        .or(std::env::var("ENGRAM_CONFIG").ok().filter(|c| !c.is_empty()))
        .unwrap_or(DEFAULT_CONFIG.to_owned());
    let url = load_config(&config)
        .map_err(|e| e.to_string())
        .and_then(|c| c.get("engram_url").and_then(|u| u.as_str()).map(str::to_owned).ok_or("'engram_url'".to_owned()));
    let api = match url {
        Ok(url) => Api { url, wait: Duration::from_secs(30) },
        Err(e) => {
            eprintln!("engram-scriv: error: 설정을 읽지 못했어요: {e}");
            return 2;
        }
    };
    match if argv[0] == "import" { import(&a, &api) } else { export(&a, &api) } {
        Ok(text) => {
            println!("{text}");
            0
        }
        Err(Fail::Say(why)) => {
            eprintln!("engram-scriv: {why}");
            2
        }
        Err(Fail::Api(doing, status, body)) => {
            let (code, text) = status.exit();
            let why =
                if status.unanswered() { api.url.clone() } else { format!("{} {}", str_json(&body["error"]), str_json(&body["detail"])) };
            eprintln!("engram-scriv: {doing}: {text} ({})", why.trim());
            code
        }
    }
}

fn str_json(v: &Value) -> String {
    match v {
        Value::Null => String::new(),
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

fn main() {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    std::process::exit(run(&argv));
}
