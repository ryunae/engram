//! 화면 시험 묶음. 시험 DB 에 API 하나와 상태 화면 손잡이 둘을 띄우고,
//! 사람이 화면을 보고 속도를 잴 수 있게 자료를 넣는다. 멈출 때(Ctrl-C, SIGTERM)까지 떠 있고, 멈추면 DB 와 폴더를 치운다.
//!
//! 사용: cargo run -p engram-sim --example board_lane_stack -- --config config/engram.toml --db rt_lane --ports 18800,18801,18802
//!
//! 알아 둘 점:
//! - `--db` 는 testkit 의 시험 DB 이름(`rt_` 로 시작)이어야 한다. `engram_*` 는 받지 않아 `engram_restore_check` 를 지울 수 없다.
//! - 손잡이는 `engram-statuspage`(testing 빌드)를 띄운다. 둘째 손잡이는 루프백 시험 포트다.
//!   `--tailnet-ip` 면 화면이 `[status] tailnet = true` 로 tailscale 주소를 듣는데, 그 포트는 둘째 포트가 아니라 첫째 손잡이 포트다.
//! - `--opens` 는 상태 폴더의 `opens.tsv` 를 그 파일로 잇는 심볼릭 링크다(화면은 그 자리에 덧붙여 쓴다).
//! - 무작위 낱말은 시드가 같으면 같다.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use engram_sim::rng::Rng;
use engram_testkit::db::{TestDb, base, guard};
use engram_testkit::fake::{Fake, Reply};
use engram_testkit::proc::{Proc, assert_not_live, cargo_bin, cargo_bin_with, wait_port};
use engram_testkit::time::Dt;
use engram_testkit::{Tmp, Value, http, json};
use unicode_normalization::UnicodeNormalization;

const STUB_PORT: u16 = 18799;
const PHONE: &str = "nFAKEPHONE0CNTRL";

const HELP: &str = "usage: board_lane_stack [-h] --config CONFIG --db DB --ports PORTS [--tailnet-ip] [--opens OPENS] [--notes NOTES]
                        [--note-body CHARS:COUNT[,CHARS:COUNT…]] [--changes CHANGES] [--docs DOCS] [--history HISTORY]
                        [--inbox-closed INBOX_CLOSED] [--daily DAILY] [--routines ROUTINES] [--md-fixtures] [--module-stub]
                        [--module-sleep MODULE_SLEEP] [--tile SLUG,TITLE,URL] [--fake-whois]

options:
  --config CONFIG
  --db DB               rt_ 로 시작하는 시험 DB 이름. 있으면 지우고 새로 만든다
  --ports PORTS         API,127.0.0.1 손잡이,둘째 손잡이
  --tailnet-ip          둘째 손잡이를 이 기기의 tailscale 주소에 묶는다(포트는 첫째 손잡이 포트)
  --opens OPENS         연 기록 파일. 주면 멈춰도 남아서 다시 띄울 때 이어 쓴다
  --notes NOTES         속도를 재려고 더 넣는 메모 노트 수. 오늘 화면이 trunk 와 같도록 지난 날에 넣는다
  --note-body CHARS:COUNT[,CHARS:COUNT…]
                        속도를 재려고 지난 날에 넣는 긴 노트. 노트마다 원문 하나다. 본문은 CHARS 자이고 낱말{i % 100}을 품는다
  --changes CHANGES     속도를 재려고 가계 부 프로젝트의 할 일 하나에 더하는 변경 기록 수
  --docs DOCS           속도를 재려고 이름표 22개가 돌아가며 남기는 원문 수. 받은 시각은 띄운 때라 모두 최근 7일에 들고, 일어난 시각은 지난 6일에 나눈다
  --history HISTORY     속도를 재려고 반년에 걸쳐 더하는 자료 수. 날짜를 세 번 민 뒤 끝낸 할 일 N개, 일정 N/2개, 메모 노트 N개다
  --inbox-closed INBOX_CLOSED
                        속도를 재려고 지난 반년에 걸쳐 더하는 프로젝트 없는 끝낸 할 일 수. 인박스의 닫힌 묶음에 든다
  --daily DAILY         틀 날씨(칸 오전, 오후, 밤)를 두고 오늘부터 지난 날로 N일 그날 틀 노트를 채운다. 오늘은 오전 맑음과 오후 비, 어제는 밤 흐림,
                        그 앞날은 세 칸 모두 맑음이다. /daily 가 없는 API 면 한 줄 남기고 건너뛴다
  --routines ROUTINES   틀 루틴을 칸 r1 피아노, r2 산책, r3 줄넘기와 날짜 붙은 일정으로 올리고 지난 N일에 체크를 넣는다. 피아노는 N일 전부터 월·수·금,
                        14일 전부터 월·금이고 월요일마다 체크한다. 산책은 매일이고 어제부터 거꾸로 셋째 날마다 빼고 체크한다. 줄넘기는 화요일이고
                        7일 전부터 쉬며 10일 전 하루만 체크한다. 오늘은 체크하지 않는다. /routines 가 없는 API 면 한 줄 남기고 건너뛴다
  --md-fixtures         crates/engram-statuspage/tests/md 의 견본 다섯을 프로젝트 md 견본의 오늘 노트로 넣는다. sensitive 는 태그 민감, showcase 제목은
                        **굵게** 견본이다. 위키 A 와 그것이 가리키는 위키 B, 8,000자 경계가 코드 울타리 가운데에 16,000자 경계가 표 가운데에 오는
                        잘린 울타리도 넣는다
  --module-stub         18799에 가짜 모듈을 띄우고 칸 digest(모듈 칸)를 더한다. 답에는 화면에 나오면 안 되는 글 `모듈 본문`과 `모듈 방`이 있다
  --module-sleep MODULE_SLEEP
                        가짜 모듈이 이만큼(초) 자고 답한다
  --tile SLUG,TITLE,URL
                        모듈 칸을 하나 더한다. 실제 설정의 칸은 쓰지 않는다. 멈춘 모듈과 틀린 설정은 --module-stub 없이 이것만 준다
  --fake-whois          둘째 손잡이의 기기 검사를 가짜 tailscale 로 한다. 고칠 기기는 nFAKEPHONE0CNTRL 하나다. 상태 폴더 whois-as 에 phone, botbox,
                        down 중 하나를 쓰면 그 기기로 답한다. 처음은 phone 이다. 없으면 edit_devices 가 비어 둘째 손잡이는 보기만 하고 whois 를 부르지 않는다";

#[derive(Default)]
struct Args {
    config: String,
    db: String,
    ports: String,
    tailnet_ip: bool,
    opens: Option<String>,
    notes: usize,
    note_body: String,
    changes: usize,
    docs: usize,
    history: usize,
    inbox_closed: usize,
    daily: usize,
    routines: usize,
    md_fixtures: bool,
    module_stub: bool,
    module_sleep: f64,
    tiles: Vec<String>,
    fake_whois: bool,
}

fn parse() -> Result<Args, String> {
    let mut a = Args::default();
    let mut it = std::env::args().skip(1);
    while let Some(arg) = it.next() {
        let (name, inline) = match arg.split_once('=') {
            Some((n, v)) => (n.to_owned(), Some(v.to_owned())),
            None => (arg, None),
        };
        let mut value = || inline.clone().or_else(|| it.next()).ok_or(format!("argument {name}: expected one argument"));
        let int = |v: String| v.parse::<usize>().map_err(|_| format!("argument {name}: invalid int value: '{v}'"));
        match name.as_str() {
            "-h" | "--help" => return Err(String::new()),
            "--config" => a.config = value()?,
            "--db" => a.db = value()?,
            "--ports" => a.ports = value()?,
            "--tailnet-ip" => a.tailnet_ip = true,
            "--opens" => a.opens = Some(value()?),
            "--notes" => a.notes = int(value()?)?,
            "--note-body" => a.note_body = value()?,
            "--changes" => a.changes = int(value()?)?,
            "--docs" => a.docs = int(value()?)?,
            "--history" => a.history = int(value()?)?,
            "--inbox-closed" => a.inbox_closed = int(value()?)?,
            "--daily" => a.daily = int(value()?)?,
            "--routines" => a.routines = int(value()?)?,
            "--md-fixtures" => a.md_fixtures = true,
            "--module-stub" => a.module_stub = true,
            "--module-sleep" => {
                let v = value()?;
                a.module_sleep = v.parse().map_err(|_| format!("argument --module-sleep: invalid float value: '{v}'"))?;
            }
            "--tile" => a.tiles.push(value()?),
            "--fake-whois" => a.fake_whois = true,
            other => return Err(format!("unrecognized arguments: {other}")),
        }
    }
    if a.config.is_empty() || a.db.is_empty() || a.ports.is_empty() {
        return Err("the following arguments are required: --config, --db, --ports".into());
    }
    Ok(a)
}

// ---- API 부르기 ----

/// 2xx 가 아니면 상태와 글, 닿지 않으면 이유.
#[derive(Debug)]
enum Fail {
    Http(u16, String),
    Net(String),
}

impl std::fmt::Display for Fail {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Fail::Http(code, text) => write!(f, "HTTP Error {code}: {text}"),
            Fail::Net(e) => write!(f, "<urlopen error {e}>"),
        }
    }
}

type R<T> = Result<T, Fail>;

fn call(api: u16, method: &str, path: &str, body: Value) -> R<Value> {
    let raw = body.to_string().into_bytes();
    let body = (!body.is_null()).then_some(raw.as_slice());
    let r = http::try_request(api, method, path, body, &[], Duration::from_secs(30)).map_err(|e| Fail::Net(e.to_string()))?;
    if !(200..300).contains(&r.status) {
        return Err(Fail::Http(r.status, r.text().chars().take(200).collect()));
    }
    Ok(r.json())
}

fn note(title: &str, tags: &[&str], body: &str) -> Value {
    json!({"kind": "note", "title": title, "tags": tags, "body": body})
}

fn capture(api: u16, key: &str, said_by: &str, text: &str, at: Option<&str>, items: Value) -> R<Vec<Value>> {
    let mut body = json!({"actor": "mybot", "source_key": key, "said_by": said_by, "text": text, "items": items});
    if let Some(at) = at {
        body["occurred_at"] = json!(at);
    }
    Ok(call(api, "POST", "/capture", body)?["items"].as_array().cloned().unwrap_or_default())
}

/// 날짜 셈. KST 벽시계.
fn today() -> Dt {
    let (y, m, d) = Dt::now_kst().ymd();
    Dt::date(y, m, d)
}

fn iso_day(d: Dt) -> String {
    d.fmt("%Y-%m-%d")
}

fn iso_at(t: Dt) -> String {
    t.fmt("%Y-%m-%dT%H:%M:%S+09:00")
}

fn noon(days_back: i64) -> String {
    iso_at(today().days(-days_back).hours(12))
}

/// 월요일 0.
fn weekday(d: Dt) -> i64 {
    (d.0.div_euclid(86400) + 3).rem_euclid(7)
}

const ACTORS: [&str; 4] = ["mybot", "user", "other", "module-bot"];

fn actors() -> Vec<String> {
    ACTORS.iter().map(|s| (*s).to_owned()).chain((1..19).map(|n| format!("bot-{n:02}"))).collect()
}

fn long_note() -> String {
    (1..500)
        .map(|n| format!("긴 글의 {n}번째 줄이에요. 한 쪽은 8,000자라서 이 노트는 세 쪽으로 나뉘어요.\n"))
        .collect::<String>()
        .chars()
        .take(20000)
        .collect()
}

fn notes() -> Value {
    json!([
        note("아침 회고", &["회고"], "일찍 일어났다.\n점심은 늦게 먹었다.\n저녁에는 모과차를 마셨다."),
        note("화면 회고", &["회고"], "칸 조망판을 처음 열어 봤다."),
        note("주간 회고", &["회고", "확인필요"], "다음 주 계획을 정할지 물어봐야 한다."),
        note("짧은 회고", &["회고"], "오늘은 조용했다."),
        note("화면 작업일지", &["작업일지"], "노트 페이지를 붙였다."),
        note("긴 글 정리", &["지식"], &long_note()),
        note(&"회의록 정리".nfd().collect::<String>(), &["메모"], "회의에서 정한 것을 적었다."),
    ])
}

// ---- 씨앗 ----

fn seed_bots(api: u16) -> R<()> {
    for actor in actors() {
        let body = json!({"actor": actor, "source_key": format!("lane:bot:{actor}"), "said_by": "bot", "text": format!("{actor} 가 남긴 말"),
                          "items": [note(&format!("{actor} 메모"), &["메모"], &format!("{actor} 가 남긴 메모다."))]});
        call(api, "POST", "/capture", body)?;
    }
    Ok(())
}

fn seed_purge(api: u16) -> R<Value> {
    let made = call(
        api,
        "POST",
        "/project",
        json!({"actor": "mybot", "source_key": "lane:purge", "name": "잘못 만든 프로젝트", "subkind": "project", "status": "진행중"}),
    )?;
    call(api, "POST", "/purge", json!({"actor": "user", "document_id": made["document_id"], "reason": "잘못 넣음", "apply": true}))?;
    Ok(made["project"]["id"].clone())
}

fn seed_docs(api: u16, n: usize) -> R<()> {
    let names = actors();
    for i in 0..n {
        let actor = &names[i % names.len()];
        let body = json!({"actor": actor, "source_key": format!("lane:docs:{i}"), "said_by": "bot", "text": format!("원문 {i}"),
                          "occurred_at": noon(i as i64 % 6 + 1), "items": [note(&format!("원문 노트 {i}"), &["메모"], &format!("원문 {i} 의 노트"))]});
        call(api, "POST", "/capture", body)?;
    }
    Ok(())
}

fn seed_notes(api: u16, n: usize) -> R<()> {
    for start in (0..n).step_by(500) {
        let items: Vec<Value> = (start..n.min(start + 500))
            .map(|i| note(&format!("자동 노트 {i}"), &["메모"], &format!("첫 줄 {i}\n둘째 줄\n셋째 줄 낱말{}", i % 100)))
            .collect();
        capture(api, &format!("lane:notes:{start}"), "bot", "자동 노트", Some(&noon(start as i64 / 500 + 1)), json!(items))?;
    }
    Ok(())
}

/// 반복 글은 pglz 가 너무 잘 줄여서 본문 풀기 비용이 사라진다. 그래서 낱말을 무작위로 뽑는다.
struct Words {
    words: Vec<String>,
    cum: Vec<f64>,
}

impl Words {
    fn new() -> Words {
        let mut rng = Rng::new(0);
        let syllables: Vec<char> = (0xAC00..0xB014).step_by(7).filter_map(char::from_u32).collect();
        let fixed = [
            "engram",
            "api",
            "note",
            "todo",
            "done",
            "http",
            "md",
            "id",
            "db",
            "sql",
            "git",
            "pr",
            "test",
            "log",
            "[[link]]",
            "- [ ]",
            "##",
            "`code`",
            "2026-10-30",
            "v1",
            "the",
            "and",
            "to",
            "of",
        ];
        let mut words: Vec<String> = fixed.iter().map(|s| (*s).to_owned()).collect();
        for _ in 0..3000 {
            let k = rng.randint(1, 3);
            words.push((0..k).map(|_| rng.choice(&syllables)).collect());
        }
        let cum = (0..words.len())
            .scan(0.0, |acc, k| {
                *acc += 1.0 / (k as f64 + 1.0);
                Some(*acc)
            })
            .collect();
        Words { words, cum }
    }

    fn body_of(&self, i: usize, chars: usize) -> String {
        let mut r = Rng::new(i);
        let picked: Vec<&String> = (0..chars / 2).map(|_| r.weighted(&self.words, &self.cum)).collect();
        let text: String = picked.into_iter().map(|w| format!("{w}{}", if r.random() < 0.11 { "\n" } else { " " })).collect();
        format!("낱말{} 이 든 긴 노트 {i}\n{text}", i % 100).chars().take(chars).collect()
    }
}

fn seed_note_bodies(api: u16, spec: &str) -> R<()> {
    let mut sizes = Vec::new();
    for part in spec.split(',').filter(|p| !p.is_empty()) {
        let (chars, count) = part.split_once(':').unwrap_or_else(|| panic!("--note-body 는 CHARS:COUNT 다: {part}"));
        let (chars, count): (usize, usize) = (chars.parse().expect("CHARS"), count.parse().expect("COUNT"));
        sizes.extend(std::iter::repeat_n(chars, count));
    }
    let words = Words::new();
    for (i, chars) in sizes.into_iter().enumerate() {
        let items = json!([note(&format!("긴 노트 {i}"), &["메모"], &words.body_of(i, chars))]);
        capture(api, &format!("lane:note-body:{i}"), "user", &format!("긴 노트 {i}"), Some(&noon(1 + i as i64 % 180)), items)?;
    }
    Ok(())
}

fn seed(api: u16) -> R<Vec<Value>> {
    let (day, yesterday) = (iso_day(today()), iso_day(today().days(-1)));
    for (key, name, subkind) in [
        ("p1", "engram", "project"),
        ("p2", "가계 부", "project"),
        ("c1", "거래처 가", "client"),
        ("r1", "저장소 가", "repo"),
        ("r2", "저장소 나", "repo"),
    ] {
        call(
            api,
            "POST",
            "/project",
            json!({"actor": "user", "source_key": format!("lane:{key}"), "name": name, "subkind": subkind, "status": "진행중"}),
        )?;
    }
    let tasks: [(&str, Option<&str>, Option<&str>); 8] = [
        ("API 붙이기", Some("engram"), Some(&day)),
        ("화면 칸 그리기", Some("engram"), Some(&day)),
        ("영수증 모으기", Some("가계 부"), Some(&day)),
        ("밀린 정리", None, Some(&yesterday)),
        ("끝낼 일", Some("engram"), Some(&day)),
        ("날짜 없는 일 하나", Some("engram"), None),
        ("날짜 없는 일 둘", Some("가계 부"), None),
        ("날짜 없는 일 셋", None, None),
    ];
    let mut items: Vec<Value> = tasks.iter().map(|(t, p, d)| json!({"kind": "task", "title": t, "project": p, "day": d})).collect();
    items.push(json!({"kind": "event", "title": "치과", "day": day, "starts_at": "15:00"}));
    items.push(json!({"kind": "event", "title": "저녁", "day": day, "starts_at": "18:00"}));
    let made = capture(api, "lane:today", "user", "오늘 할 일과 일정", None, json!(items))?;
    let done = made.iter().find(|it| it["title"] == "끝낼 일").cloned().unwrap_or_default();
    call(
        api,
        "PUT",
        "/item",
        json!({"actor": "mybot", "id": done["id"], "expected_version": done["version"], "changes": {"status": "done"}}),
    )?;
    capture(api, "lane:notes", "user", "오늘 남긴 노트", None, notes())?;
    Ok(made)
}

fn by_title<'v>(made: &'v [Value], title: &str) -> &'v Value {
    made.iter().find(|it| it["title"] == title).unwrap_or_else(|| panic!("씨앗에 {title} 이 없다"))
}

/// 고칠 것과 그 시각. 시각이 없으면 지금이다.
type Steps = Vec<(Value, Option<String>)>;

/// 고치기를 차례로. 시각이 있으면 그 시각에 고친 것으로 남긴다.
fn moved(api: u16, it: &Value, steps: &[(Value, Option<String>)]) -> R<()> {
    let mut version = it["version"].clone();
    for (changes, at) in steps {
        let mut body = json!({"actor": "mybot", "id": it["id"], "expected_version": version, "changes": changes});
        if let Some(at) = at {
            body["occurred_at"] = json!(at);
        }
        version = call(api, "PUT", "/item", body)?["item"]["version"].clone();
    }
    Ok(())
}

fn task_at(api: u16, key: &str, title: &str, day: &str, at: &str, steps: &[(Value, Option<String>)]) -> R<()> {
    let it = capture(api, &format!("lane:{key}"), "user", title, Some(at), json!([{"kind": "task", "title": title, "day": day}]))?;
    moved(api, &it[0], steps)
}

fn outside_week(today: Dt) -> Vec<Dt> {
    let monday = today.days(-weekday(today));
    let (y, m, _) = today.ymd();
    let first = Dt::date(y, m, 1);
    (0..31).map(|n| first.days(n)).filter(|d| d.ymd().1 == m).filter(|d| !(monday <= *d && *d <= monday.days(6))).collect()
}

fn seed_views(api: u16) -> R<()> {
    let now = Dt::now_kst();
    let today = today();
    let ago = |days: i64, minutes: i64| iso_at(Dt(now.0 - days * 86400 - minutes * 60));
    let iso = |n: i64| iso_day(today.days(n));
    let (y, m, _) = today.ymd();
    let (ny, nm, _) = Dt::date(y, m, 28).days(4).ymd();
    let fifth = iso_day(Dt::date(ny, nm, 5));
    let day = |d: String| json!({"day": d});
    task_at(
        api,
        "view:a",
        "세 번 민 일",
        &iso(-3),
        &ago(3, 30),
        &[(day(iso(-2)), Some(ago(2, 0))), (day(iso(-1)), Some(ago(1, 0))), (day(iso(0)), None)],
    )?;
    task_at(api, "view:b", "두 번 민 일", &iso(-2), &ago(2, 30), &[(day(iso(-1)), Some(ago(1, 0))), (day(iso(0)), None)])?;
    task_at(api, "view:c", "어제 둔 일", &iso(-1), &ago(1, 30), &[])?;
    task_at(api, "view:d", "한 번 민 일", &iso(-1), &ago(1, 30), &[(day(iso(0)), None)])?;
    task_at(api, "view:e", "다음 달로 민 일", &iso(0), &ago(1, 0), &[(day(fifth), None)])?;
    task_at(api, "view:f", "앞당긴 일 찾기표지", &iso(3), &ago(1, 0), &[(day(iso(0)), None)])?;
    task_at(api, "view:g", "오늘 완료한 일", &iso(0), &ago(1, 0), &[(json!({"status": "done"}), None)])?;
    task_at(api, "view:h", "그제 완료한 일", &iso(-2), &ago(3, 0), &[(json!({"status": "done"}), Some(ago(2, 0)))])?;
    let monday = today.days(-weekday(today));
    let week: Vec<Dt> = (0..7).map(|n| monday.days(n)).filter(|d| *d != today).collect();
    let month = outside_week(today);
    let events = json!([
        {"kind": "event", "title": "주간 회의", "day": iso_day(week[0]), "starts_at": "10:00"},
        {"kind": "event", "title": "종일 나들이", "day": iso_day(week[week.len() - 1])},
        {"kind": "event", "title": "월초 점검", "day": iso_day(month[0]), "starts_at": "11:00"},
        {"kind": "event", "title": "찾기표지 일정", "day": iso_day(month[month.len() - 1]), "starts_at": "14:00"},
    ]);
    capture(api, "lane:view:events", "user", "이번 주와 이번 달 일정", None, events)?;
    let yesterday = json!([note("어제 회고", &["회고"], "어제를 돌아봤다."), note("어제 지식", &["지식"], "알게 된 것.")]);
    capture(api, "lane:view:notes:yesterday", "user", "노트", Some(&ago(1, 0)), yesterday)?;
    let todays =
        json!([note("찾기표지 메모", &["메모"], "찾기표지 가 든 메모다."), note("오늘 작업일지", &["작업일지"], "대시보드를 고쳤다.")]);
    capture(api, "lane:view:notes:today", "user", "노트", None, todays)?;
    Ok(())
}

/// 8 갈래로 나눠 고친다.
fn in_eight(api: u16, jobs: &[(Value, Steps)]) -> R<()> {
    let (next, failed) = (AtomicUsize::new(0), Mutex::new(None));
    std::thread::scope(|s| {
        for _ in 0..8 {
            s.spawn(|| {
                while let Some((it, steps)) = jobs.get(next.fetch_add(1, Ordering::SeqCst)) {
                    if let Err(e) = moved(api, it, steps) {
                        failed.lock().unwrap().get_or_insert(e);
                        return;
                    }
                }
            });
        }
    });
    failed.into_inner().unwrap().map_or(Ok(()), Err)
}

/// 날짜별로 모은다. 처음 나온 날의 차례를 지킨다.
fn by_day<T>(n: usize, day: impl Fn(usize) -> Dt, make: impl Fn(usize) -> T) -> Vec<(Dt, Vec<T>)> {
    let mut out: Vec<(Dt, Vec<T>)> = Vec::new();
    for i in 0..n {
        let d = day(i);
        match out.iter_mut().find(|x| x.0 == d) {
            Some(x) => x.1.push(make(i)),
            None => out.push((d, vec![make(i)])),
        }
    }
    out
}

fn seed_inbox(api: u16, closed: usize) -> R<()> {
    let today = today();
    let day = |n: i64| Value::String(iso_day(today.days(n)));
    let tasks = [
        ("인박스 오늘", day(0)),
        ("인박스 다음 주", day(7)),
        ("인박스 날짜 없음", Value::Null),
        ("인박스 완료", Value::Null),
        ("인박스 취소", Value::Null),
    ];
    let items: Vec<Value> = tasks.iter().map(|(t, d)| json!({"kind": "task", "title": t, "day": d})).collect();
    let made = capture(api, "lane:inbox", "user", "인박스 할 일", None, json!(items))?;
    moved(api, by_title(&made, "인박스 완료"), &[(json!({"status": "done"}), None)])?;
    moved(api, by_title(&made, "인박스 취소"), &[(json!({"status": "cancelled"}), None)])?;
    let mut jobs = Vec::new();
    for (d, picked) in by_day(closed, |i| today.days(-1 - (i as i64 % 180)), |i| i) {
        let ds = iso_day(d);
        let items: Vec<Value> =
            picked.iter().map(|i| json!({"kind": "task", "title": format!("지난 인박스 할 일 {i}"), "day": ds})).collect();
        let made = capture(
            api,
            &format!("lane:inbox:closed:{ds}"),
            "user",
            "지난 인박스 할 일",
            Some(&format!("{ds}T09:00:00+09:00")),
            json!(items),
        )?;
        jobs.extend(made.into_iter().map(|it| (it, vec![(json!({"status": "done"}), Some(format!("{ds}T18:00:00+09:00")))])));
    }
    in_eight(api, &jobs)
}

fn seed_history(api: u16, n: usize) -> R<()> {
    let today = today();
    let at = |d: Dt, hm: &str| format!("{}T{hm}:00+09:00", iso_day(d));
    let mut jobs = Vec::new();
    for (start, picked) in by_day(n, |i| today.days(-183 + (i as i64 % 180)), |i| i) {
        let items: Vec<Value> =
            picked.iter().map(|i| json!({"kind": "task", "title": format!("지난 할 일 {i}"), "day": iso_day(start)})).collect();
        let key = format!("lane:history:tasks:{}", iso_day(start));
        for it in capture(api, &key, "user", "지난 할 일", Some(&at(start, "09:00")), json!(items))? {
            let mut steps: Steps = (1..=3).map(|k| (json!({"day": iso_day(start.days(k))}), Some(at(start.days(k), "09:00")))).collect();
            steps.push((json!({"status": "done"}), Some(at(start.days(3), "18:00"))));
            jobs.push((it, steps));
        }
    }
    in_eight(api, &jobs)?;
    let events: Vec<Value> = (0..n / 2)
        .map(|i| json!({"kind": "event", "title": format!("지난 일정 {i}"), "day": iso_day(today.days(-1 - (i as i64 % 182))), "starts_at": "10:00"}))
        .collect();
    for (k, chunk) in events.chunks(500).enumerate() {
        capture(api, &format!("lane:history:events:{}", k * 500), "user", "지난 일정", None, json!(chunk))?;
    }
    for (d, items) in
        by_day(n, |i| today.days(-1 - (i as i64 % 182)), |i| note(&format!("지난 노트 {i}"), &["메모"], &format!("지난 노트 {i} 의 본문")))
    {
        capture(api, &format!("lane:history:notes:{}", iso_day(d)), "user", "지난 노트", Some(&at(d, "12:00")), json!(items))?;
    }
    Ok(())
}

fn seed_journal(api: u16, task_id: &Value) -> R<()> {
    let now = Dt::now_kst();
    let now = Dt(now.0 - now.0.rem_euclid(60));
    let rows = [
        (2, note("작업일지 앞", &["작업일지"], "API 경로를 먼저 정했다."), false),
        (1, note("작업일지 뒤", &["작업일지"], &format!("[[#{task_id}]] 응답 모양을 맞췄다.")), false),
        (0, note("API 참고 노트", &["메모"], "응답 예시를 모았다."), false),
        (0, note("취소한 작업일지", &["작업일지"], "잘못 남긴 작업일지다."), true),
    ];
    for (n, (hours, it, cancel)) in rows.into_iter().enumerate() {
        let body = json!({"actor": "mybot", "source_key": format!("lane:journal:{n}"), "said_by": "bot", "text": "작업일지",
                          "occurred_at": iso_at(now.hours(-hours)), "items": [it.clone()]});
        let made = call(api, "POST", "/capture", body)?["items"][0].clone();
        if !it["body"].as_str().unwrap_or("").contains(&format!("[[#{task_id}]]")) {
            call(api, "POST", "/link", json!({"actor": "mybot", "from": made["id"], "to": task_id, "kind": "related"}))?;
        }
        if cancel {
            call(
                api,
                "PUT",
                "/item",
                json!({"actor": "mybot", "id": made["id"], "expected_version": made["version"], "changes": {"status": "cancelled"}}),
            )?;
        }
    }
    Ok(())
}

struct Said {
    told: Value,
    done: Value,
    owner: Value,
    notes: Vec<Value>,
    project: Value,
}

fn seed_said(api: u16) -> R<Said> {
    let (day, tomorrow) = (iso_day(today()), iso_day(today().days(1)));
    let told = capture(
        api,
        "lane:said:told",
        "user",
        "할 일 셋 넣어 줘. 셋째는 이미 끝냈어",
        None,
        json!([{"kind": "task", "title": "시킨 할 일 하나", "project": "engram", "day": day},
               {"kind": "task", "title": "시킨 할 일 둘", "project": "engram", "day": day},
               {"kind": "task", "title": "시킨 완료한 일", "project": "engram", "day": day, "status": "done"}]),
    )?;
    let own = capture(
        api,
        "lane:said:own",
        "bot",
        "봇이 스스로 정리함",
        None,
        json!([
            note("봇 스스로 노트 하나", &["메모"], "봇이 스스로 남긴 메모다."),
            note("봇 스스로 노트 둘", &["지식"], "봇이 알게 된 것.")
        ]),
    )?;
    let moved_ = &told[1];
    call(
        api,
        "PUT",
        "/item",
        json!({"actor": "user", "id": moved_["id"], "expected_version": moved_["version"], "changes": {"day": tomorrow}}),
    )?;
    let log = note("시킨 일 작업일지", &["작업일지"], &format!("[[#{}]] 시킨 일을 시작했다.", told[0]["id"]));
    capture(api, "lane:said:log", "bot", "작업일지", None, json!([log]))?;
    Ok(Said {
        told: told[0]["id"].clone(),
        done: told[2]["id"].clone(),
        owner: moved_["id"].clone(),
        notes: own.iter().map(|n| n["id"].clone()).collect(),
        project: told[0]["project_id"].clone(),
    })
}

fn seed_changes(api: u16, it: &Value, n: usize) -> R<()> {
    let mut version = it["version"].clone();
    for i in 0..n {
        let body = json!({"actor": "mybot", "id": it["id"], "expected_version": version, "changes": {"body": format!("변경 기록 {i}")}});
        version = call(api, "PUT", "/item", body)?["item"]["version"].clone();
    }
    Ok(())
}

fn seed_daily(api: u16, n: usize) -> R<()> {
    if n == 0 {
        return Ok(());
    }
    let props: Vec<Value> = ["오전", "오후", "밤"].iter().map(|f| json!({"name": f, "format": "text"})).collect();
    call(api, "PUT", "/type", json!({"actor": "user", "name": "날씨", "kind": "note", "props": props}))?;
    for i in 0..n {
        let d = iso_day(today().days(-(i as i64)));
        let want = match i {
            0 => json!({"오전": "맑음", "오후": "비"}),
            1 => json!({"밤": "흐림"}),
            _ => json!({"오전": "맑음", "오후": "맑음", "밤": "맑음"}),
        };
        let body = json!({"actor": "mybot", "type": "날씨", "day": d, "set": want, "source_key": format!("lane:daily:{d}"), "text": format!("{d} 날씨")});
        match call(api, "POST", "/daily", body) {
            Err(Fail::Http(404, _)) => {
                println!("건너뜀: 이 API 에 /daily 가 없어 그날 틀 노트를 넣지 않았어요");
                return Ok(());
            }
            other => drop(other?),
        }
    }
    Ok(())
}

fn seed_routines(api: u16, n: usize) -> R<()> {
    if n == 0 {
        return Ok(());
    }
    match call(api, "GET", "/routines", Value::Null) {
        Err(Fail::Http(404, _)) => {
            println!("건너뜀: 이 API 에 /routines 가 없어 루틴을 넣지 않았어요");
            return Ok(());
        }
        other => drop(other?),
    }
    let today = today();
    let ago = |k: usize| iso_day(today.days(-(k as i64)));
    let later = |k: usize, line: Value| -> Vec<Value> {
        if k >= n {
            return Vec::new();
        }
        let mut l = json!({"from": ago(k)});
        l.as_object_mut().unwrap().extend(line.as_object().unwrap().clone());
        vec![l]
    };
    let plans: [(&str, Vec<Value>); 3] = [
        ("피아노", [vec![json!({"from": ago(n), "days": [1, 3, 5]})], later(14, json!({"days": [1, 5]}))].concat()),
        ("산책", vec![json!({"from": ago(n), "days": [1, 2, 3, 4, 5, 6, 7]})]),
        ("줄넘기", [vec![json!({"from": ago(n), "days": [2]})], later(7, json!({"state": "paused"}))].concat()),
    ];
    let props: Vec<Value> = plans
        .iter()
        .enumerate()
        .map(|(i, (label, plan))| json!({"name": format!("r{}", i + 1), "label": label, "format": "select", "options": ["했음"], "plan": plan}))
        .collect();
    call(api, "PUT", "/type", json!({"actor": "user", "name": "루틴", "kind": "note", "props": props}))?;
    for k in 1..=n {
        let d = today.days(-(k as i64));
        let mut set = serde_json::Map::new();
        if weekday(d) == 0 {
            set.insert("r1".into(), json!("했음"));
        }
        if (k - 1) % 3 != 0 {
            set.insert("r2".into(), json!("했음"));
        }
        if k == 10 {
            set.insert("r3".into(), json!("했음"));
        }
        if !set.is_empty() {
            let ds = iso_day(d);
            let body = json!({"actor": "mybot", "type": "루틴", "day": ds, "set": set, "source_key": format!("lane:routine:{ds}"), "text": format!("{ds} 루틴")});
            call(api, "POST", "/daily", body)?;
        }
    }
    Ok(())
}

const MD_NOTES: [(&str, &str, &str); 5] = [
    ("showcase", "**굵게** 견본", "메모"),
    ("xss", "xss 견본", "메모"),
    ("obsidian", "옵시디언 견본", "메모"),
    ("wide-table", "넓은 표 견본", "메모"),
    ("sensitive", "민감 견본", "민감"),
];
const WIKI_A: &str = "위키 A 는 [[위키 B]] 를 가리켜요.\n별칭으로는 [[위키 B|별칭]] 이에요.\n없는 노트 [[없는 노트]] 는 글자예요.\n![[위키 B]] 는 그림 넣기라 글자 그대로예요.";

fn filled(mut text: String, until: usize, line: impl Fn(usize) -> String) -> String {
    let mut n = 0;
    while text.chars().count() < until {
        text += &line(n);
        n += 1;
    }
    text
}

/// 첫 쪽 끝에서 울타리가 잘리고 둘째 쪽 끝에서 표가 잘리는 글.
fn cut_fence() -> String {
    let text = filled(String::new(), 7700, |n| format!("쪽을 채우는 글 {n}번째 줄이에요.\n")) + "```python\n";
    let text = filled(text, 8300, |n| format!("코드 {n} = {n} * 2\n")) + "```\n울타리 뒤 문단이에요.\n\n";
    let text = filled(text, 15700, |n| format!("둘째 쪽 글 {n}번째 줄이에요.\n")) + "\n| 칸 가 | 칸 나 |\n|---|---|\n";
    filled(text, 16300, |n| format!("| 줄 {n} | 값 {n} |\n")) + "\n표 뒤 문단이에요.\n"
}

fn seed_md(api: u16) -> R<Vec<(String, Value)>> {
    let project = call(
        api,
        "POST",
        "/project",
        json!({"actor": "user", "source_key": "lane:md:project", "name": "md 견본", "subkind": "project", "status": "진행중"}),
    )?["project"]["id"]
        .clone();
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../engram-statuspage/tests/md");
    let mut notes: Vec<(String, Value)> = MD_NOTES
        .iter()
        .map(|(name, title, tag)| {
            ((*name).to_owned(), note(title, &[tag], &std::fs::read_to_string(dir.join(format!("{name}.md"))).unwrap()))
        })
        .collect();
    notes.push(("위키 A".into(), note("위키 A", &["메모"], WIKI_A)));
    notes.push(("위키 B".into(), note("위키 B", &["메모"], "위키 A 가 가리키는 노트예요.")));
    notes.push(("잘린 울타리".into(), note("잘린 울타리", &["메모"], &cut_fence())));
    let items: Vec<Value> = notes
        .iter()
        .map(|(_, n)| {
            let mut n = n.clone();
            n["project"] = json!("md 견본");
            n
        })
        .collect();
    let made = capture(api, "lane:md", "user", "마크다운 견본", None, json!(items))?;
    let ids: Vec<(String, Value)> =
        notes.iter().map(|(name, n)| (name.clone(), by_title(&made, n["title"].as_str().unwrap())["id"].clone())).collect();
    let id = |name: &str| ids.iter().find(|x| x.0 == name).unwrap().1.clone();
    call(api, "POST", "/link", json!({"actor": "mybot", "from": id("위키 A"), "to": id("위키 B"), "kind": "related"}))?;
    Ok(ids.into_iter().chain([("프로젝트".to_owned(), project)]).collect())
}

fn stub_answer() -> Value {
    let day = today();
    let run = |d: Dt, n: i64| json!({"at": format!("{}T03:02:11+09:00", iso_day(d)), "actor": "module-bot", "label": "방", "n": n, "room": "모듈 방"});
    json!({"as_of": iso_day(day), "counts": [{"label": "방", "n": 41}, {"label": "미결", "n": 28}], "runs": [run(day, 41), run(day.days(-1), 39)], "text": "모듈 본문"})
}

fn stub_module(sleep: f64) -> Fake {
    Fake::on_port(STUB_PORT, move |_| {
        std::thread::sleep(Duration::from_secs_f64(sleep));
        Some(Reply::bytes(200, "application/json; charset=utf-8", stub_answer().to_string()))
    })
}

fn pretend_fresh_backup(state: &Path, db: &str) {
    let at = iso_at(Dt::now_kst());
    std::fs::write(state.join(format!("last-dump-{db}.json")), json!({"created_at_kst": at}).to_string()).unwrap();
}

fn busy(host: &str, port: u16) -> bool {
    format!("{host}:{port}").parse().is_ok_and(|a| std::net::TcpStream::connect_timeout(&a, Duration::from_millis(300)).is_ok())
}

/// `statuspage.tailscale_ip(cfg)`. 화면 실행 파일의 `--calls` 로 묻는다.
fn tailscale_ip(screen: &Path, raw: &toml::Table) -> Option<String> {
    let status = raw.get("status").map_or(json!({}), |s| serde_json::to_value(s.clone()).unwrap_or(json!({})));
    let line = json!({"fn": "statuspage.tailscale_ip", "args": [{"status": status}]}).to_string() + "\n";
    let mut child = Command::new(screen).arg("--calls").stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().ok()?;
    std::io::Write::write_all(child.stdin.as_mut()?, line.as_bytes()).ok()?;
    drop(child.stdin.take());
    let out = child.wait_with_output().ok()?;
    let got: Value = serde_json::from_slice(&out.stdout).ok()?;
    got["ok"].as_str().map(str::to_owned)
}

fn tile(spec: &str) -> toml::Value {
    let mut t = toml::Table::new();
    for (k, v) in ["slug", "title", "url"].iter().zip(spec.splitn(3, ',')) {
        t.insert((*k).into(), toml::Value::String(v.into()));
    }
    toml::Value::Table(t)
}

fn s(v: &str) -> toml::Value {
    toml::Value::String(v.into())
}

fn main() {
    let a = match parse() {
        Ok(a) => a,
        Err(e) if e.is_empty() => {
            println!("{HELP}");
            return;
        }
        Err(e) => {
            eprintln!("{}\nboard_lane_stack: error: {e}", HELP.lines().take(4).collect::<Vec<_>>().join("\n"));
            std::process::exit(2);
        }
    };
    // SAFETY: 아직 스레드가 하나다. testkit 의 바탕 설정이 이 값을 읽는다
    unsafe { std::env::set_var("ENGRAM_TEST_CONFIG", &a.config) };
    let cfg = base();
    let live = cfg.db().get("name").and_then(toml::Value::as_str).unwrap_or("");
    if std::panic::catch_unwind(|| guard(&a.db)).is_err() || a.db == live {
        println!("멈춤: --db 는 rt_ 로 시작하는 시험 DB 이름이어야 해요");
        std::process::exit(2);
    }
    let ports: Vec<u16> = a.ports.split(',').filter_map(|p| p.trim().parse().ok()).collect();
    let [api_port, local_port, second_port] = ports[..] else {
        eprintln!("board_lane_stack: error: --ports 는 API,손잡이,둘째 손잡이 세 포트다");
        std::process::exit(2);
    };
    let screen = cargo_bin_with("engram-statuspage", "engram-statuspage", &["testing"]);
    let (second_ip, second_port) = if a.tailnet_ip {
        match tailscale_ip(&screen, &cfg.raw) {
            Some(ip) => (ip, local_port),
            None => {
                println!("멈춤: tailscale 주소를 못 얻었어요");
                std::process::exit(2);
            }
        }
    } else {
        ("127.0.0.1".to_owned(), second_port)
    };
    let mut tiles: Vec<toml::Value> =
        if a.module_stub { vec![tile(&format!("digest,모듈 칸,http://127.0.0.1:{STUB_PORT}/tile"))] } else { Vec::new() };
    tiles.extend(a.tiles.iter().map(|t| tile(t)));
    let mut wanted = vec![("127.0.0.1".to_owned(), api_port), ("127.0.0.1".to_owned(), local_port), (second_ip.clone(), second_port)];
    if a.module_stub {
        wanted.push(("127.0.0.1".into(), STUB_PORT));
    }
    wanted.iter().for_each(|(_, p)| assert_not_live(*p));
    let taken: Vec<u16> = wanted.iter().filter(|(h, p)| busy(h, *p)).map(|w| w.1).collect();
    if !taken.is_empty() {
        println!("멈춤: 이미 쓰는 포트 {taken:?}");
        std::process::exit(2);
    }

    let signals = engram_sim::stop_signals();
    let work = Tmp::new("board-lane");
    let state = work.join("state");
    std::fs::create_dir(&state).unwrap();
    let db = TestDb::named(&a.db);
    let mut raw = cfg.raw.clone();
    raw.remove("mirror");
    raw.insert("engram_url".into(), s(&format!("http://127.0.0.1:{api_port}")));
    raw.insert("status_url".into(), s(&format!("http://127.0.0.1:{local_port}")));
    raw.insert("engram_actors".into(), toml::Value::Array(actors().iter().map(|x| s(x)).collect()));
    raw.insert("owner_actor".into(), s("user"));
    let table = |raw: &mut toml::Table, k: &str| -> toml::Table { raw.get(k).and_then(toml::Value::as_table).cloned().unwrap_or_default() };
    let mut dbt = table(&mut raw, "db");
    dbt.insert("name".into(), s(&a.db));
    raw.insert("db".into(), toml::Value::Table(dbt));
    let mut paths = table(&mut raw, "paths");
    paths.insert("state_dir".into(), s(&state.to_string_lossy()));
    for k in ["backup_dir", "tmp_dir", "log_dir"] {
        paths.insert(k.into(), s(&work.path().to_string_lossy()));
    }
    raw.insert("paths".into(), toml::Value::Table(paths));
    let mut status = table(&mut raw, "status");
    status.insert("tiles".into(), toml::Value::Array(tiles));
    status.insert("edit_devices".into(), toml::Value::Array(if a.fake_whois { vec![s(PHONE)] } else { Vec::new() }));
    // 손잡이는 실행 파일이라 tailnet 을 끄고 켜는 것도 설정이다
    status.insert("tailnet".into(), toml::Value::Boolean(a.tailnet_ip));
    let whois = state.join("whois-as");
    if a.fake_whois {
        status.insert("tailscale_bin".into(), s(&engram_testkit::fake::tailscale(work.path()).to_string_lossy()));
        std::fs::write(&whois, "phone").unwrap();
    }
    raw.insert("status".into(), toml::Value::Table(status));
    let conf = work.join("engram.toml");
    std::fs::write(&conf, raw.to_string()).unwrap();
    let out = db.migrate(&conf);
    assert!(out.status.success(), "마이그레이션 실패: {}", String::from_utf8_lossy(&out.stdout));
    let mut cmd = Command::new(cargo_bin("engram-api", "engram"));
    cmd.args(["--config", &conf.to_string_lossy(), "--db", &a.db, "--port", &api_port.to_string()])
        .env("ENGRAM_SELF_HOST", cfg.primary_host())
        .stdout(Stdio::null())
        .stderr(std::fs::File::create(state.join("api-paths.log")).unwrap());
    let mut api = Proc::spawn(&mut cmd);
    wait_port(&mut api, api_port, Duration::from_secs(10));

    let seeded = (|| -> R<_> {
        let tasks = seed(api_port)?;
        seed_views(api_port)?;
        seed_inbox(api_port, a.inbox_closed)?;
        seed_history(api_port, a.history)?;
        seed_journal(api_port, &by_title(&tasks, "API 붙이기")["id"])?;
        seed_bots(api_port)?;
        let gone = seed_purge(api_port)?;
        seed_notes(api_port, a.notes)?;
        seed_note_bodies(api_port, &a.note_body)?;
        seed_changes(api_port, by_title(&tasks, "영수증 모으기"), a.changes)?;
        seed_docs(api_port, a.docs)?;
        let said = seed_said(api_port)?;
        seed_daily(api_port, a.daily)?;
        seed_routines(api_port, a.routines)?;
        let md = if a.md_fixtures { seed_md(api_port)? } else { Vec::new() };
        Ok((gone, said, md))
    })();
    let (gone, said, md) = match seeded {
        Ok(x) => x,
        Err(e) => {
            println!("멈춤: 시험 묶음을 못 띄웠어요 ({e})");
            engram_sim::world::terminate(api);
            drop(db);
            drop(work);
            std::process::exit(1);
        }
    };
    pretend_fresh_backup(&state, &a.db);
    let _stub = a.module_stub.then(|| {
        let f = stub_module(a.module_sleep);
        println!("가짜 모듈 http://127.0.0.1:{STUB_PORT}/tile");
        f
    });
    let opens: PathBuf = match &a.opens {
        Some(p) => {
            let p = std::path::absolute(p).unwrap();
            let p = p.parent().and_then(|d| d.canonicalize().ok()).map_or(p.clone(), |d| d.join(p.file_name().unwrap()));
            std::os::unix::fs::symlink(&p, state.join("opens.tsv")).unwrap();
            p
        }
        None => state.join("opens.tsv"),
    };
    let log = std::fs::File::create(state.join("statuspage.log")).unwrap();
    let mut cmd = Command::new(&screen);
    cmd.arg("--config").arg(&conf).stdout(log.try_clone().unwrap()).stderr(log);
    if a.fake_whois {
        cmd.env("ENGRAM_FAKE_WHOIS", &whois);
    }
    if !a.tailnet_ip {
        cmd.env("ENGRAM_TEST_TAILNET_PORT", second_port.to_string());
    }
    let mut screen_proc = Proc::spawn(&mut cmd);
    wait_port(&mut screen_proc, local_port, Duration::from_secs(10));
    if !a.tailnet_ip {
        wait_port(&mut screen_proc, second_port, Duration::from_secs(10));
    }
    println!("상태 폴더 {}", state.display());
    println!("손잡이 로그 {}", state.join("statuspage.log").display());
    if a.fake_whois {
        println!("whois-as {}", whois.display());
    }
    println!("연 기록 {}", opens.display());
    println!("지운 프로젝트 {gone}");
    let notes: Vec<String> = said.notes.iter().map(ToString::to_string).collect();
    println!(
        "누가 했는지 자료 시킨 할 일 {} · 끝낸 할 일 {} · 주인이 바꾼 할 일 {} · 봇 노트 {} · 프로젝트 {}",
        said.told,
        said.done,
        said.owner,
        notes.join(" "),
        said.project
    );
    if !md.is_empty() {
        println!("md 견본 {}", md.iter().map(|(name, made)| format!("{name} {made}")).collect::<Vec<_>>().join(" · "));
    }
    println!("준비됨 http://127.0.0.1:{local_port} http://{second_ip}:{second_port}");
    // 1분마다 백업이 막 끝난 것처럼 적는다. 멈춤 신호가 오면 빠져나와 값들이 사라지며 치운다
    while let Err(std::sync::mpsc::RecvTimeoutError::Timeout) = signals.recv_timeout(Duration::from_secs(60)) {
        pretend_fresh_backup(&state, &a.db);
    }
    drop(screen_proc);
    drop(_stub);
    engram_sim::world::terminate(api);
    drop(db);
    drop(work);
}
