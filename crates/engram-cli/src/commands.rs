//! 명령표(`COMMANDS`)와 요청 만들기(`*_args`, `*_request`).

use std::io::Read;
use std::path::Path;

use engram_core::json::{self, LoadError, Value, dumps};
use engram_core::py::{self, mul_small, parse_int, str_of, strip, urlencode};
use engram_core::{CHECKED, nfc};
use indexmap::IndexMap;

use crate::Stop;
use crate::args::{Act, Arg, Halt, Nargs, Ns, Parser};
use crate::ids;
use crate::render::DAYS;

pub const DEFAULT_CONFIG: &str = "~/engram/config/engram.toml";
const SUBKINDS: [&str; 7] = ["project", "area", "client", "repo", "person", "place", "drawer"];
const SET_FIELDS: [&str; 12] =
    ["status", "title", "body", "day", "project", "assignee", "starts_at", "ends_at", "end_day", "repeat", "tz", "tags"];
const SET_EXTRAS: [&str; 3] = ["occurred_at", "source_key", "text"];
const PROJECT_FIELDS: [&str; 6] = ["name", "status", "due", "summary", "type", "props"];
pub const GROUPS: &[(&str, &str)] = &[
    ("tag", "태그 바꾸기, 합치기, 떼기, 더하기, 되돌리기"),
    ("project", "프로젝트 보기, 만들기, 바꾸기"),
    ("alias", "별칭 붙이기, 떼기"),
    ("link", "연결 잇기, 끊기"),
    ("type", "틀 올리기"),
    ("routine", "루틴 정의 바꾸기, 체크, 보기"),
    #[cfg(feature = "work")]
    ("work", "작업판: 일 잡기, 기록, 완료"),
    #[cfg(feature = "manuscript")]
    ("ms", "원고: 나무, 장면 문맥, 스냅샷, 제안, 지적. 스크리브너 패키지는 ms import, ms export (모듈)"),
    #[cfg(feature = "ledger")]
    ("ledger", "회계: 받은 내역에 거래 줄 넣기"),
];
const TOP: &[&str] = &[
    "today",
    "set",
    "capture",
    "remember",
    "day",
    "journal",
    "project",
    "projects",
    "resolve",
    "alias",
    "link",
    "links",
    "types",
    "type",
    "daily",
    "meal",
    "routine",
    "triage",
    "find",
    "find-eval",
    "search",
    "items",
    "get",
    "status",
    "brief",
    "doctor",
    "agenda",
    "todos",
    "purge",
    "purge-item",
    "clear-history",
    "drift",
    "tags",
    "tag",
    "purge-switch",
    "rejects",
    "find-times",
    #[cfg(feature = "work")]
    "work",
    #[cfg(feature = "manuscript")]
    "ms",
    #[cfg(feature = "ledger")]
    "ledger",
];

pub type Body = Option<Vec<u8>>;

/// `request(a)` 가 돌려주는 것.
pub enum Steps {
    Call(&'static str, String, Body),
    Routine(&'static str),
    /// 찾기 품질 묶음 파일(`find-eval`).
    Eval(String),
    #[cfg(feature = "work")]
    Settle(Value, SettleFrom),
    /// 붙기 점검(`doctor`): `/health` 와 `/brief` 를 차례로 읽는다.
    Doctor,
    Nothing,
}

#[cfg(feature = "work")]
pub enum SettleFrom {
    All,
    Repo(String),
}

pub fn dict(pairs: impl IntoIterator<Item = (&'static str, Value)>) -> IndexMap<String, Value> {
    pairs.into_iter().map(|(k, v)| (k.to_owned(), v)).collect()
}

pub fn encode(m: IndexMap<String, Value>) -> Vec<u8> {
    dumps(&Value::Dict(m), false, false).into_bytes()
}

fn post(path: &str, m: IndexMap<String, Value>) -> Steps {
    Steps::Call("POST", path.to_owned(), Some(encode(m)))
}

fn get(path: impl Into<String>) -> Steps {
    Steps::Call("GET", path.into(), None)
}

/// `{n: a.n ...}` 에서 None 을 뺀다.
fn given(m: &mut IndexMap<String, Value>, a: &Ns, names: &[&str]) {
    for &n in names {
        if a.has(n) {
            m.insert(n.to_owned(), a.get(n).clone());
        }
    }
}

pub(crate) fn int(s: &str) -> Result<Value, String> {
    parse_int(s).map(Value::Int).ok_or_else(|| format!("invalid int value: {}", py::repr(&Value::str(s))))
}

fn from_json(s: &str) -> Result<Value, String> {
    json::loads(s).map_err(|_| format!("invalid loads value: {}", py::repr(&Value::str(s))))
}

fn routine_name(s: &str) -> Result<Value, String> {
    let name = nfc(s);
    let name = strip(&name);
    if name.is_empty() {
        return Err("루틴 이름이 비었어요".to_owned());
    }
    Ok(Value::str(name))
}

fn parse_days(s: &str) -> Result<Value, String> {
    let words: Vec<&str> = s.split([',', '\u{b7}']).map(strip).collect();
    let index = |w: &str| DAYS.iter().position(|d| *d == w);
    if s != "매일" && !words.iter().all(|w| index(w).is_some()) {
        return Err(format!("요일은 월부터 일까지를 쉼표로 잇거나 매일이에요: {s}"));
    }
    let mut days: Vec<usize> =
        if s == "매일" { (1..=7).collect() } else { words.iter().filter_map(|w| index(w)).map(|i| i + 1).collect() };
    days.sort();
    days.dedup();
    Ok(Value::List(days.into_iter().map(|d| Value::int(d as i128)).collect()))
}

/// 금액(원). 0 보다 큰 정수이고 천 단위 쉼표는 빼고 읽는다. 나가는지 들어오는지는 `--side` 가 정한다.
#[cfg(feature = "ledger")]
fn won(s: &str) -> Result<Value, String> {
    let digits = s.replace(',', "");
    match digits.parse::<i64>() {
        Ok(n) if n > 0 && digits.bytes().all(|b| b.is_ascii_digit()) => Ok(Value::int(n.into())),
        _ => Err(format!("금액은 0 보다 큰 원 단위 정수예요: {s}")),
    }
}

fn field_pair(s: &str) -> Result<Value, String> {
    match s.split_once('=') {
        Some((name, value)) if !name.is_empty() => Ok(Value::List(vec![Value::str(name), Value::str(value)])),
        _ => Err(format!("칸=값 모양이 아니에요: {s}")),
    }
}

/// `work_key` 앞의 `[int(x) for x in s.split(",") if x]`.
#[cfg(feature = "work")]
fn after_list(s: &str) -> Result<Value, String> {
    let items: Result<Vec<_>, _> = s.split(',').filter(|x| !x.is_empty()).map(int).collect();
    Ok(Value::List(items.map_err(|_| format!("invalid <lambda> value: {}", py::repr(&Value::str(s))))?))
}

pub fn parse_ttl(text: &str) -> Result<Value, String> {
    let bad = || format!("기한은 10m, 2h 모양이에요: {text}");
    let unit = match text.chars().last() {
        Some('s') => 1,
        Some('m') => 60,
        Some('h') => 3600,
        _ => return Err(bad()),
    };
    let digits = &text[..text.len() - 1];
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) || digits.len() > 4300 {
        return Err(bad());
    }
    Ok(Value::Int(mul_small(digits, unit)))
}

fn set_args(fields: &[&'static str]) -> Vec<Arg> {
    let mut out =
        vec![Arg::pos("id").conv(int), Arg::opt("--version").conv(int).req().help("지금 버전(today 줄의 v)"), Arg::opt("--actor").req()];
    for f in fields.iter().chain(&SET_EXTRAS) {
        out.push(Arg::opt(flag_of(f)));
    }
    out.push(Arg::flag("--whole-body").help("8000자 넘는 본문을 더 짧게 덮을 때: 모든 쪽(--part)을 읽고 고친 본문이면 붙인다"));
    out.push(Arg::opt("--said-by").choices(&["user", "bot"]).help("--text 가 사용자의 말이면 user(기본), 봇이 스스로 한 손질이면 bot"));
    out
}

fn flag_of(field: &str) -> &'static str {
    match field {
        "status" => "--status",
        "title" => "--title",
        "body" => "--body",
        "day" => "--day",
        "project" => "--project",
        "assignee" => "--assignee",
        "starts_at" => "--starts-at",
        "ends_at" => "--ends-at",
        "end_day" => "--end-day",
        "repeat" => "--repeat",
        "tz" => "--tz",
        "tags" => "--tags",
        "name" => "--name",
        "due" => "--due",
        "summary" => "--summary",
        "type" => "--type",
        "props" => "--props",
        "occurred_at" => "--occurred-at",
        "source_key" => "--source-key",
        "text" => "--text",
        _ => unreachable!("표에 없는 칸"),
    }
}

#[cfg(feature = "work")]
fn work_flags(mut rest: Vec<Arg>) -> Vec<Arg> {
    let mut out = vec![
        Arg::opt("--actor").help("없으면 ENGRAM_ACTOR, 그다음 도구에서 추론"),
        Arg::opt("--session").help("없으면 ENGRAM_SESSION, 그다음 도구의 세션 id"),
    ];
    out.append(&mut rest);
    out
}

#[cfg(feature = "work")]
fn work_id(mut rest: Vec<Arg>) -> Vec<Arg> {
    let mut args = vec![Arg::pos("id").conv(int)];
    args.append(&mut rest);
    work_flags(args)
}

fn tag_common() -> [Arg; 2] {
    [Arg::opt("--actor").req(), Arg::flag("--apply").exact().help("없으면 미리 보기")]
}

fn routine_edit(op: &str) -> Vec<Arg> {
    let mut out = vec![Arg::pos("name").conv(routine_name).help("루틴 이름"), Arg::opt("--actor").req()];
    if op == "add" || op == "set" {
        out.push(Arg::opt("--days").conv(parse_days).req_if(op == "add").help("월,수 처럼 쉼표로 잇거나 매일"));
    }
    if op == "set" {
        out.push(Arg::opt("--name").dest("new_name").conv(routine_name).help("새 이름. key 와 지난 체크는 그대로다"));
    }
    out
}

fn routine_check() -> Vec<Arg> {
    vec![
        Arg::pos("name").conv(routine_name).help("루틴 이름"),
        Arg::opt("--date").help("YYYY-MM-DD, 없으면 오늘"),
        Arg::opt("--actor").req(),
        Arg::opt("--source-key").req(),
        Arg::opt("--text").req(),
    ]
}

/// 명령 하나의 설명과 인자.
fn command(name: &str) -> Option<(&'static str, Vec<Arg>)> {
    let actor = || Arg::opt("--actor").req();
    let reason = || Arg::opt("--reason").req().help("지운 기록에 남는 이유");
    let apply = || Arg::flag("--apply").exact().help("없으면 미리 보기만 하고 아무것도 지우지 않는다");
    let id = || Arg::pos("id").conv(int);
    Some(match name {
        "today" => (
            "오늘 할 일과 일정",
            vec![Arg::opt("--only").help("JSON 으로 날짜와 고른 칸만 낸다. open,events,done,notes,tasks 가운데 쉼표로(예: open,events)")],
        ),
        "set" => ("항목 바꾸기", set_args(&SET_FIELDS)),
        "capture" => ("말 남기기(JSON 을 표준 입력이나 --file 로)", vec![Arg::opt("--file")]),
        "remember" => (
            "기억 남기기: 선호, 결정, 사실, 절차. 주인 토큰이 아니면 확인 전 제안이고, 비슷한 기억을 같이 보여 준다",
            vec![
                Arg::pos("title"),
                Arg::opt("--kind").choices(&["선호", "결정", "사실", "절차"]).req(),
                actor(),
                Arg::opt("--body").help("한 문장에서 서너 문장. 긴 글은 노트로 두고 그 번호를 적는다"),
                Arg::opt("--source").choices(&["사용자가 말함", "봇이 짐작함", "문서에서 옴"]).help("참고 칸. 확인 여부는 토큰이 정한다"),
                Arg::opt("--review-on").help("다시 볼 날 YYYY-MM-DD. 없으면 사실은 90일 뒤, 선호·결정은 180일 뒤, 절차는 없음"),
                Arg::opt("--supersedes").conv(int).help("대체할 옛 기억 번호. 새 기억이 확인되면 옛 기억이 시작 안내에서 빠진다"),
                Arg::opt("--area").append().dest("areas").help("영역 이름. 여러 번 써도 된다"),
                Arg::opt("--project"),
                Arg::flag("--only-project").help("--project 와 함께. 시작 안내가 그 프로젝트(저장소) 세션에만 싣는다"),
                Arg::opt("--source-key").help("같은 키로 다시 보내면 새로 만들지 않는다. 없으면 새 키"),
                Arg::opt("--occurred-at"),
            ],
        ),
        "day" => ("그날 기록 전체", vec![Arg::pos("date").help("YYYY-MM-DD")]),
        "journal" => ("저널: 한 일, 남긴 말, 안 끝난 일", vec![Arg::pos("date").nargs(Nargs::Optional).help("YYYY-MM-DD, 없으면 오늘")]),
        "project show" => ("프로젝트 머리, 연결, 할 일 전체(show 는 빼도 됨)", vec![Arg::pos("name").help("이름, 별칭 또는 id")]),
        "project new" => (
            "프로젝트 만들기",
            vec![
                Arg::pos("name"),
                Arg::opt("--kind").choices(&SUBKINDS).req(),
                actor(),
                Arg::opt("--type"),
                Arg::opt("--status"),
                Arg::opt("--due"),
                Arg::opt("--summary"),
                Arg::opt("--source-key"),
                Arg::opt("--occurred-at"),
                Arg::opt("--alias").append().dest("aliases").help("여러 번 줄 수 있음"),
                Arg::opt("--parent").conv(int).help("부모 프로젝트 id"),
                Arg::opt("--props").conv(from_json).help("JSON 객체"),
            ],
        ),
        "project set" => ("프로젝트 바꾸기", set_args(&PROJECT_FIELDS)),
        "projects" => (
            "프로젝트 목록과 개수, 기본은 계획중, 진행중",
            vec![Arg::opt("--kind").choices(&SUBKINDS).help("없으면 project"), Arg::flag("--all").help("완료, 보류, 보관도")],
        ),
        "resolve" => ("이름, 별칭으로 프로젝트 찾기", vec![Arg::pos("name")]),
        "alias add" => ("별칭 붙이기", vec![id(), Arg::pos("alias"), actor()]),
        "alias rm" => ("별칭 떼기", vec![id(), Arg::pos("alias"), actor()]),
        "link add" => (
            "연결 잇기",
            vec![
                Arg::pos("from_id").conv(int),
                Arg::pos("to_id").conv(int),
                Arg::opt("--kind")
                    .req()
                    .help("parent, related, source, depends_on, result_of, area, with, in, bookmark, cast, setting, supersedes"),
                actor(),
                Arg::opt("--props").conv(from_json).help("JSON 객체"),
                Arg::opt("--occurred-at"),
            ],
        ),
        "link rm" => ("연결 끊기", vec![id().help("연결 id"), actor(), Arg::opt("--occurred-at")]),
        "links" => ("한 행의 나가는, 들어오는 연결", vec![id()]),
        "types" => ("속성 틀 목록", vec![]),
        "type put" => (
            "틀 올리기. 같은 정의면 판이 그대로다",
            vec![
                Arg::pos("file").help("틀 JSON 파일. name, kind, props 와 있으면 subkinds, statuses 를 보낸다"),
                actor(),
                Arg::opt("--version").conv(int).help("지금 판(types 줄의 v). 새 틀이면 뺀다"),
            ],
        ),
        "type body" => (
            "틀의 본문 틀 정하기(글을 표준 입력이나 --file 로). 그 틀로 본문 없이 만든 항목에 채워진다",
            vec![
                Arg::pos("name").help("틀 이름"),
                actor(),
                Arg::opt("--file").help("본문 틀 글. {{date}} {{weekday}} {{time}} {{title}} 을 바꿔 채운다"),
                Arg::flag("--clear").help("본문 틀을 뗀다. 글은 읽지 않는다"),
            ],
        ),
        "daily" => (
            "그날 틀 노트 읽기, 칸 채우기",
            vec![
                Arg::pos("type").help("틀 이름"),
                Arg::pos("pairs").nargs(Nargs::ZeroOrMore).conv(field_pair).help("없으면 읽기만 한다. 값이 비면 그 칸을 지운다"),
                Arg::opt("--day").help("YYYY-MM-DD, 없으면 오늘"),
                Arg::flag("--only-empty").help("값이 있는 칸은 바꾸지 않는다"),
                Arg::opt("--actor").help("쓸 때 꼭 있다"),
                Arg::opt("--source-key").help("쓸 때 꼭 있다"),
                Arg::opt("--text").help("쓸 때 꼭 있다"),
            ],
        ),
        "meal" => (
            "식단 넣기: 그날 식단 노트의 끼니 칸에 먹은 것을 더한다. 이미 적힌 것은 두고, 지우거나 바꾸지 않는다",
            vec![
                Arg::pos("food").help("먹은 것. 여럿이면 쉼표로"),
                Arg::opt("--slot").req().help("끼니(식단 틀의 칸 이름: 아침, 점심, 저녁, 간식)"),
                Arg::opt("--day").help("YYYY-MM-DD, 없으면 오늘"),
                actor(),
                Arg::opt("--source-key").help("같은 키로 다시 보내면 한 번만 쓴다. 없으면 새 키"),
                Arg::opt("--text").help("남긴 말. 없으면 「끼니 먹은 것」"),
            ],
        ),
        #[cfg(feature = "ledger")]
        "ledger inbox" => (
            "받은 내역에 거래 줄 하나 넣기. 거래는 만들지 않고 주인이 확인한 뒤 장부에 든다. 답은 받은 수뿐이다",
            vec![
                Arg::pos("date").help("YYYY-MM-DD"),
                Arg::pos("instrument").help("결제수단 이름"),
                Arg::pos("amount").conv(won).help("금액(원), 0 보다 큰 수"),
                Arg::opt("--side").choices(&["out", "in"]).req().help("out 은 나간 돈(지출·저축), in 은 들어온 돈"),
                actor(),
                Arg::opt("--counterparty").help("거래처나 세부 내역"),
                Arg::opt("--memo"),
                Arg::opt("--category").help("분류 이름"),
                Arg::opt("--kind").help("거래 유형(예: 고정비)"),
                Arg::opt("--time").help("HH:MM"),
                Arg::opt("--ref").help("승인번호처럼 그 수단 안에서 거래 하나를 가리키는 값"),
                Arg::opt("--source").help("어디서 본 줄인지"),
            ],
        ),
        "routine add" => ("루틴 더하기", routine_edit("add")),
        "routine set" => ("루틴 요일이나 이름 바꾸기. 요일은 오늘부터 적용된다", routine_edit("set")),
        "routine pause" => ("루틴 쉬기", routine_edit("pause")),
        "routine resume" => ("쉬던 루틴을 가장 최근 요일로 다시 하기", routine_edit("resume")),
        "routine remove" => ("루틴 빼기. 지난 체크는 남는다", routine_edit("remove")),
        "routine check" => ("그날 루틴 체크", routine_check()),
        "routine uncheck" => ("그날 루틴 체크 풀기", routine_check()),
        "routine list" => (
            "그날 루틴 상태. --all 이면 정의와 일정",
            vec![
                Arg::opt("--date").mutex().help("YYYY-MM-DD, 없으면 오늘. 그날 할 루틴과 상태를 본다"),
                Arg::flag("--all").mutex().help("쉬는 루틴까지 정의와 일정을 key 와 함께 본다"),
            ],
        ),
        "triage" => ("확인필요 메모, 오래된 것부터", vec![Arg::opt("--limit").conv(int).help("기본 5, 많아야 200")]),
        "find" => ("원문 글에 맞는 항목", vec![Arg::pos("q"), area_only()]),
        "find-eval" => (
            "찾기 품질: 질의 묶음 파일로 Recall@5 와 걸린 시간을 잰다",
            vec![Arg::pos("file").help(r#"JSON 목록 [{"q": "질의", "want": [기대 항목 id, …]}, …]"#)],
        ),
        "search" => ("봇의 항목 검색. 경로는 돌려주지 않는다", vec![Arg::pos("q"), area_only()]),
        "items" => (
            "노트·작업일지 목록. 태그, 기간, 남긴 이름표로 거른다",
            vec![
                Arg::opt("--kind").choices(&["note", "log"]).help("없으면 note"),
                Arg::opt("--tag").append().default(Value::List(vec![])).help("이 태그를 모두 가진 것. 여러 번 써도 된다"),
                Arg::opt("--from").help("YYYY-MM-DD, 그날부터"),
                Arg::opt("--to").help("YYYY-MM-DD, 그날까지"),
                Arg::opt("--by").help("남긴 이름표(예: claude-code)"),
                Arg::opt("--limit").conv(int).help("기본 50, 많아야 200"),
            ],
        ),
        "get" => (
            "항목 하나의 지금 상태와 본문. 긴 본문은 쪽으로 나뉘고 --part 로 연다",
            vec![id(), Arg::opt("--part").conv(int).help("긴 본문의 쪽(1부터), 없으면 1")],
        ),
        "status" => ("API, DB, 검색 모델 상태", vec![]),
        "brief" => (
            "봇이 붙자마자 읽는 한 장: 영역, 규칙, 최근 결정, 확인된 기억, 내 이름표와 범위, 내 제안",
            vec![
                Arg::opt("--area").help("영역 이름이나 id. 기억은 그 영역(큰 영역은 작은 영역까지)과 영역 없는 것만"),
                Arg::opt("--project").help("이름, 별칭 또는 id. 이 프로젝트 전용 기억도 싣는다"),
                Arg::opt("--repo").help("owner/name. 작업판이 그 저장소에 쓰는 프로젝트로 본다. 둘 다 없으면 이 폴더의 git remote"),
                Arg::flag("--start").help("세션 시작 훅이 대화에 넣는 몫만: 첫 줄, 규칙(2,000자까지), 확인된 기억"),
                Arg::opt("--actor")
                    .help("이 이름표의 토큰(token_dir/<이름표>)을 실어 읽는다. 환경 변수 토큰이 먼저다. 토큰이 없으면 이름표 칸 없이 온다"),
            ],
        ),
        "doctor" => (
            "붙기 점검: 닿는지, 토큰, 이름표와 범위, 시작 안내(영역·규칙 노트)를 한 화면으로. 문제가 있으면 종료 1",
            vec![Arg::opt("--actor").help("이 이름표의 토큰(token_dir/<이름표>)으로 점검한다. 환경 변수 토큰이 먼저다")],
        ),
        "agenda" => (
            "날짜 범위의 일정과 그 사이가 날짜인 할 일",
            vec![Arg::pos("from").help("YYYY-MM-DD"), Arg::opt("--to").help("YYYY-MM-DD, 없으면 from 하루. 31일까지"), area_only()],
        ),
        "todos" => ("안 끝난 할 일 전부(작업판 일은 뺀다)", vec![area_only()]),
        "purge" => (
            "원문 하나와 거기서 태어난 것 지우기(소유자만). 기본은 미리 보기, --apply 를 붙여야 지운다",
            vec![Arg::pos("document_id").conv(int).help("원문 번호(검색 줄의 원문 #)"), actor(), reason(), apply()],
        ),
        "purge-item" => (
            "항목 하나를 완전히 지우기(소유자만). 기본은 미리 보기, --apply 를 붙여야 지운다",
            vec![
                id().help("항목 id"),
                actor(),
                reason(),
                Arg::flag("--with-contents").help("프로젝트 안의 항목까지 지운다. 없으면 안의 항목은 인박스로 옮긴다"),
                apply(),
            ],
        ),
        "clear-history" => (
            "옛 변경 기록 지우기(소유자만). 지금 값은 그대로다. 기본은 미리 보기, --apply 를 붙여야 지운다",
            vec![
                id().nargs(Nargs::Optional).help("항목 id. 없으면 모든 항목이고 --before 가 있어야 한다"),
                Arg::opt("--before").help("이 날짜(YYYY-MM-DD)보다 앞선 기록만 지운다"),
                actor(),
                reason(),
                apply(),
            ],
        ),
        "drift" => (
            "조용한 변경: 30일 넘게 안 고친 지식 노트 수, 칸 채우기가 본문을 바꾼 횟수(하루 한 줄)",
            vec![Arg::opt("--days").conv(int).help("며칠 치(기본 7, 1~30)")],
        ),
        "tags" => ("태그 목록과 수, 합친 이름", vec![Arg::opt("--max").conv(int).help("이 횟수 이하로 쓴 태그만")]),
        "rejects" => {
            ("거절 장부: 쓰기가 거절된 이유와 이름표별 수, 최근 20줄", vec![Arg::opt("--days").conv(int).help("며칠 치(기본 7, 1~90)")])
        }
        "find-times" => ("찾기(/find) 걸린 시간: 하루마다 수, p50, p95", vec![Arg::opt("--days").conv(int).help("며칠 치(기본 7, 1~30)")]),
        "tag rename" => ("태그 이름 바꾸기(소유자만)", {
            let mut v = vec![Arg::pos("old"), Arg::pos("new")];
            v.extend(tag_common());
            v
        }),
        "tag merge" => ("태그 합치기(소유자만)", {
            let mut v = vec![Arg::pos("names").nargs(Nargs::OneOrMore), Arg::opt("--into").req()];
            v.extend(tag_common());
            v
        }),
        "tag delete" => ("태그 떼기, 항목은 남는다(소유자만)", {
            let mut v = vec![Arg::pos("names").nargs(Nargs::OneOrMore)];
            v.extend(tag_common());
            v
        }),
        "tag add" => ("고른 항목에 태그 더하기(소유자만)", {
            let mut v = vec![
                Arg::pos("name"),
                Arg::opt("--scope").append().default(Value::List(vec![])).help("이 태그를 모두 가진 항목에 더한다. 여러 번 써도 된다"),
                Arg::opt("--q").help("그 안에서 이 말이 든 항목만"),
            ];
            v.extend(tag_common());
            v
        }),
        "tag undo" => ("태그 작업 되돌리기(소유자만)", vec![id(), actor()]),
        "purge-switch" => (
            "지우기 스위치 켜고 끄기(소유자만)",
            vec![Arg::pos("state").choices(&["on", "off"]).help("on 이면 지울 수 있고, off 면 지울 수 없다"), actor()],
        ),
        #[cfg(feature = "work")]
        _ if name.starts_with("work ") => return work_command(name),
        #[cfg(feature = "manuscript")]
        _ if name.starts_with("ms ") => return ms_command(name),
        _ => return None,
    })
}

/// 모듈 work 명령의 설명과 인자.
#[cfg(feature = "work")]
fn work_command(name: &str) -> Option<(&'static str, Vec<Arg>)> {
    Some(match name {
        "work start" => (
            "내 일, 지정된 일, 할 수 있는 일, 확인 대기. 없으면 아무것도 안 찍는다",
            work_flags(vec![
                Arg::opt("--repo").help("owner/name. 없으면 이 폴더의 git remote"),
                Arg::opt("--limit").conv(int).default(Value::int(50)),
            ]),
        ),
        "work list" => (
            "일과 계산한 단계, 선행, 담당",
            vec![
                Arg::opt("--project").help("이름, 별칭 또는 id"),
                Arg::opt("--repo").help("owner/name. 프로젝트도 없으면 이 폴더의 git remote"),
            ],
        ),
        "work add" => (
            "일 하나 만들기",
            work_flags(vec![
                Arg::opt("--title").req(),
                Arg::opt("--goal").help("목표. 본문 틀의 첫 줄"),
                Arg::opt("--done-when").dest("done_when").help("끝났다는 기준"),
                Arg::opt("--avoid").help("하지 말 것"),
                Arg::opt("--out").help("결과는 어디(파일·PR·노트)"),
                Arg::opt("--body").help("틀 아래에 잇는 나머지 글"),
                Arg::opt("--project").help("없으면 이 저장소의 일이 가장 최근에 쓴 프로젝트"),
                Arg::opt("--repo").help("owner/name. 없으면 이 폴더의 git remote"),
                Arg::opt("--for").dest("for_").help("맡길 봇의 이름표"),
                Arg::opt("--after").conv(after_list).help("선행 일 id, 쉼표로"),
                Arg::opt("--ref").help("D번호 같은 바깥 번호"),
            ]),
        ),
        "work plan" => ("여러 일과 선행을 파일로 한 번에. 전부 되거나 전부 안 된다", work_flags(vec![Arg::opt("--file").req()])),
        "work claim" => (
            "잡기. 선행이 끝났고 잡은 쪽이 없어야 된다",
            work_id(vec![
                Arg::opt("--ttl").conv(parse_ttl).help("10m, 2h, 24h. 없으면 2시간"),
                Arg::flag("--force").help("소유자만. 사용자가 시켰을 때만 쓴다"),
                Arg::opt("--text").help("작업일지"),
            ]),
        ),
        "work post" => (
            "작업일지와 칸, 상태를 한 번에",
            work_id(vec![
                Arg::opt("--text").req().help("작업일지"),
                Arg::opt("--branch"),
                Arg::opt("--pr").help("PR 주소나 번호. 번호면 이 폴더 저장소의 PR 주소로 바꾼다. 빈 글자면 칸을 비운다"),
                Arg::opt("--blocked").help("막힌 이유"),
                Arg::opt("--kind").choices(&["hold", "decision"]).help("막힌 종류. hold 는 보류, decision 은 결정 대기. 없으면 그냥 막힘"),
                Arg::flag("--unblock"),
            ]),
        ),
        "work done" => (
            "완료. 증거가 꼭 있어야 한다",
            work_id(vec![
                Arg::opt("--evidence").req().help("끝났다는 증거: 시험 결과, 머지 커밋, 결과물 경로"),
                Arg::opt("--text").help("작업일지"),
                Arg::opt("--report").help("본문 맨 위에 둘 보고: 결론 한 줄, 된 일, 사용자가 할 일"),
                Arg::opt("--result").help("PR 이 아닌 결과물 주소(문서, 시안). http(s) 주소"),
            ]),
        ),
        "work report" => (
            "사용자가 쓴 할 일 본문 맨 위에 보고만 넣기. 상태, 날, 담당은 그대로",
            work_id(vec![Arg::opt("--report").req().help("보고: 결론 한 줄, 된 일, 사용자가 할 일")]),
        ),
        "work release" => (
            "내려놓기와 인계",
            work_id(vec![Arg::opt("--text").help("다음 봇에게 가는 인계"), Arg::flag("--force").help("소유자만. 남의 잠금을 푼다")]),
        ),
        "work touch" => (
            "이 세션의 잡기 기한 연장. 기록을 남기지 않는다",
            work_flags(vec![Arg::opt("--ttl").conv(parse_ttl), Arg::flag("--end").help("세션 끝. 기한을 10분 안으로 당긴다")]),
        ),
        "work unsaid" => ("이 세션이 잡은 뒤 글을 남기지 않은 일", work_flags(vec![])),
        "work settle" => (
            "검토 일을 PR 상태와 맞춘다. gh 가 없거나 늦으면 건너뛴다",
            work_flags(vec![
                Arg::opt("--repo").help("owner/name. 없으면 이 폴더의 git remote"),
                Arg::flag("--all").help("모든 저장소. --repo 는 무시한다"),
            ]),
        ),
        _ => return None,
    })
}

/// 모듈 manuscript 명령의 설명과 인자.
#[cfg(feature = "manuscript")]
fn ms_command(name: &str) -> Option<(&'static str, Vec<Arg>)> {
    let actor = || Arg::opt("--actor").req();
    let id = || Arg::pos("id").conv(int);
    Some(match name {
        "ms init" => ("원고 틀 셋(원고, 원고 글, 자료집)을 올린다. 없는 틀만 만들고 있는 틀은 그대로 둔다", vec![actor()]),
        "ms children" => ("그릇 바로 아래 글, 차례대로", vec![id().help("그릇(원고, 장) id")]),
        "ms scene" => (
            "장면 하나와 봇 문맥: 본문, 줄거리, 칸, 글자 수와 목표, 앞뒤 장면 줄거리, 이은 인물, 장소 시트",
            vec![id(), Arg::opt("--part").conv(int).help("긴 본문의 쪽(1부터), 없으면 1")],
        ),
        "ms words" => ("글자 수: 이 글과 아래 전체, 목표", vec![id()]),
        "ms tree" => {
            ("원고 아래 전부를 바인더 순서로 한 번에: 진행, 글자 수와 목표, 시점, 장소, 발행일. 본문은 없다", vec![id().help("원고 id")])
        }
        "ms books" => ("원고마다 한 줄: 회차 수, 합계 글자, 진행 상태별 글 수, 마지막에 고친 글", vec![]),
        "ms library" => (
            "원고가 쓰는 자료: 이은 자료집과 그 안 시트(인물, 장소, 아이템, 설정), 원고 안에 남은 시트. 글 id 를 주면 그 글에 이은 시트를 표시한다",
            vec![id().help("원고 id 나 원고 글 id")],
        ),
        "ms shelve" => (
            "원고 안의 시트를 자료집으로 옮기고 원고에 자료집을 잇는다. --apply 가 없으면 옮길 시트만 보여 준다",
            vec![
                Arg::pos("book").conv(int).help("원고 id"),
                Arg::pos("library").conv(int).help("자료집(틀 '자료집'의 프로젝트) id"),
                Arg::flag("--apply").exact().help("실제로 옮긴다. 먼저 이 표시 없이 불러 옮길 시트와 지금 그릇을 적어 둔다"),
                actor(),
            ],
        ),
        "ms find" => (
            "원고 하나의 본문에서 찾기. 글마다 낱말 둘레 글과 나온 횟수",
            vec![id().help("원고 id"), Arg::pos("q").help("찾을 말"), Arg::opt("--limit").conv(int).help("글 수. 없으면 50, 많아야 200")],
        ),
        "ms replace" => (
            "원고 하나의 본문에서 글자 그대로 찾아 바꾸기. --rows 가 없으면 찾은 곳만 보여 준다(미리 보기). \
             미리 보기가 찍어 준 --rows 와 --with 를 붙여 다시 부르면 그 글들만 바꾼다. 글마다 바꾸기 전 스냅샷이 남고, 그 사이 고쳐진 글은 건너뛴다",
            vec![
                id().help("원고 id"),
                Arg::pos("find").help("찾을 말(글자 그대로)"),
                Arg::flag("--case").help("대소문자를 가린다"),
                Arg::opt("--with").help("바꿀 말. 빈 글이면 찾은 말을 지운다"),
                Arg::opt("--rows").conv(crate::ms::pair_list).help("바꿀 글과 읽은 버전, `글 id:버전` 을 쉼표로. 미리 보기 끝 줄에 나온다"),
                Arg::opt("--actor").help("바꿀 때(--rows)는 꼭 준다"),
            ],
        ),
        "ms replace-undo" => (
            "방금 찾아 바꾼 것을 되돌린다. 그 뒤에 다시 고친 글은 두고 알려 준다",
            vec![
                id().help("원고 id"),
                Arg::opt("--rows").conv(crate::ms::pair_list).req().help("`스냅샷 id:바꾼 뒤 버전` 을 쉼표로. ms replace 끝 줄에 나온다"),
                actor(),
            ],
        ),
        "ms daily" => (
            "하루 쓴 양(공백 포함 글자 수가 그날 늘어난 만큼). 원고 id 를 주면 그 원고의 목표와 날마다 값, 없으면 모든 원고",
            vec![id().nargs(Nargs::Optional).help("원고 id"), Arg::opt("--days").conv(int).help("오늘까지 볼 날 수(1~30). 없으면 30")],
        ),
        "ms context" => (
            "봇 맥락 묶음: 일에 맞는 구역(작품 고정부, 아크 요약, 시트, 직전 글, 관련 과거 대목, 이번 글)을 글자 예산 안에서. 고치기 전에 읽는다",
            vec![
                id(),
                Arg::opt("--job").choices(&["draft", "polish", "check", "digest"]).help("일. 없으면 draft"),
                Arg::opt("--budget").conv(int).help("글자 예산(1000~200000). 없으면 일마다 기본값"),
            ],
        ),
        "ms add" => (
            "그릇 아래 새 글(틀 '원고 글'). 맨 뒤에 붙는다",
            vec![
                Arg::pos("parent").conv(int).help("그릇 id"),
                Arg::opt("--title").req(),
                actor(),
                Arg::opt("--said-by").choices(&["user", "bot"]).req().help("사용자의 말이면 user, 봇 자신의 메모면 bot"),
                Arg::opt("--role").help("scene(기본), chapter, episode, 시트는 character, place, item, lore"),
                Arg::opt("--synopsis"),
                Arg::opt("--body"),
                Arg::opt("--tags").help("쉼표로"),
                Arg::opt("--before").conv(int).help("이 형제 앞에 둔다"),
                Arg::opt("--source-key"),
                Arg::opt("--text").help("원문. 없으면 제목"),
            ],
        ),
        "ms move" => (
            "그릇을 바꾸거나 형제 사이 자리를 옮긴다. 여러 글은 --ids 로 한 번에(하나라도 안 되면 전부 그대로)",
            vec![
                id().nargs(Nargs::Optional).help("옮길 글 id. 여러 글이면 비우고 --ids"),
                Arg::opt("--ids").conv(crate::ms::id_list).help("옮길 글 id 여럿, 쉼표로. 바인더 순서대로 들어간다"),
                Arg::opt("--parent").conv(int).req().help("옮겨 갈 그릇 id. 같은 그릇이면 자리만 바뀐다"),
                Arg::opt("--before").conv(int).help("이 형제 앞에 둔다. 없으면 맨 뒤"),
                actor(),
            ],
        ),
        "ms renumber" => (
            "형제 차례를 1, 2, 3 으로 다시 매긴다",
            vec![
                Arg::pos("parent").conv(int).help("그릇 id"),
                Arg::opt("--order").conv(crate::ms::id_list).help("자식 id 전부를 새 차례대로, 쉼표로"),
                actor(),
            ],
        ),
        "ms snap" => ("지금 본문을 스냅샷으로 남긴다", vec![id(), actor(), Arg::opt("--label"), Arg::opt("--memo")]),
        "ms snaps" => ("한 글의 스냅샷 목록", vec![id()]),
        "ms snapshot" => ("스냅샷 하나의 본문", vec![id().help("스냅샷 id"), Arg::opt("--part").conv(int)]),
        "ms diff" => (
            "스냅샷과 지금 글의 다른 줄",
            vec![id().help("스냅샷 id"), Arg::opt("--with").conv(int).help("지금 글 대신 견줄 다른 스냅샷 id")],
        ),
        "ms restore" => (
            "스냅샷의 본문으로 되돌린다. 되돌리기 전 글은 스냅샷으로 남는다",
            vec![id().help("스냅샷 id"), Arg::opt("--version").conv(int).req().help("글의 지금 버전"), actor()],
        ),
        "ms propose" => (
            "제안 남기기. 본문은 바뀌지 않는다",
            vec![
                id(),
                Arg::opt("--version").conv(int).req().help("읽은 버전(ms scene 의 v)"),
                actor(),
                Arg::opt("--text").mutex().help("제안하는 글 전체"),
                Arg::opt("--file").mutex().help("제안하는 글 전체가 든 파일"),
                Arg::opt("--field").choices(&["body", "synopsis"]).help("없으면 body"),
                Arg::opt("--note").help("무엇을 왜 고쳤는지"),
            ],
        ),
        "ms proposals" => ("한 글의 제안 목록", vec![id(), Arg::opt("--status").choices(&["open", "accepted", "rejected"])]),
        "ms proposal" => ("제안 하나와 조각", vec![id().help("제안 id"), Arg::flag("--full").help("제안 글 전체도")]),
        "ms accept" => (
            "제안 넣기. 스냅샷을 먼저 남기고 넣는다. 글이 그사이 바뀌었으면 넣지 않는다",
            vec![id().help("제안 id"), actor(), Arg::opt("--pieces").conv(crate::ms::id_list).help("넣을 조각 번호, 쉼표로. 없으면 전부")],
        ),
        "ms reject" => ("제안 거절. 본문은 그대로다", vec![id().help("제안 id"), actor(), Arg::opt("--note")]),
        "ms flag" => (
            "지적 올리기(일관성 검사). 본문은 바뀌지 않는다. 문장은 본문에 글자 그대로 있어야 한다",
            vec![
                id(),
                Arg::opt("--version").conv(int).req().help("읽은 버전(ms scene 의 v)"),
                actor(),
                Arg::opt("--items").mutex().help(
                    r#"지적 목록 JSON: [{"kind": "setting|time|voice|thread", "quote": "문제 문장", "against": 어긋난 글 id, "note": "까닭"}]"#,
                ),
                Arg::opt("--file").mutex().help("지적 목록 JSON 이 든 파일"),
            ],
        ),
        "ms findings" => ("한 글의 지적 목록", vec![id(), Arg::opt("--status").choices(&["open", "fixed", "skipped"])]),
        _ => return None,
    })
}

fn help_arg() -> Arg {
    Arg { flags: vec!["-h", "--help"], nargs: Nargs::Zero, act: Act::Help, ..Arg::pos("help").nargs(Nargs::Zero) }
        .help("도움말을 찍고 끝낸다")
}

fn leaves(group: &str) -> Vec<&'static str> {
    match group {
        "tag" => vec!["rename", "merge", "delete", "add", "undo"],
        "project" => vec!["show", "new", "set"],
        "alias" => vec!["add", "rm"],
        "link" => vec!["add", "rm"],
        "type" => vec!["put", "body"],
        "routine" => vec!["add", "set", "pause", "resume", "remove", "check", "uncheck", "list"],
        #[cfg(feature = "work")]
        "work" => vec!["start", "list", "add", "plan", "claim", "post", "done", "report", "release", "touch", "unsaid", "settle"],
        #[cfg(feature = "ledger")]
        "ledger" => vec!["inbox"],
        #[cfg(feature = "manuscript")]
        "ms" => vec![
            "init",
            "children",
            "scene",
            "words",
            "tree",
            "books",
            "library",
            "shelve",
            "find",
            "replace",
            "replace-undo",
            "daily",
            "context",
            "add",
            "move",
            "renumber",
            "snap",
            "snaps",
            "snapshot",
            "diff",
            "restore",
            "propose",
            "proposals",
            "proposal",
            "accept",
            "reject",
            "flag",
            "findings",
        ],
        _ => vec![],
    }
}

fn sub_arg(dest: &str, choices: Vec<&'static str>) -> Arg {
    Arg { act: Act::Sub, choices, ..Arg::pos(dest).nargs(Nargs::Parser) }.req()
}

fn leaf_parser(prog: &str, name: &str) -> Option<Parser> {
    let (about, rest) = command(name)?;
    let mut args = vec![
        help_arg(),
        Arg::opt("--config").help("없으면 ENGRAM_CONFIG, 그다음 ~/engram/config/engram.toml"),
        Arg::flag("--json").help("API 응답을 그대로 낸다"),
    ];
    args.extend(rest);
    Some(Parser { prog: prog.to_owned(), about, args, sub: None })
}

fn next_parser(prog: &str, name: &str) -> Option<Parser> {
    let child = format!("{prog} {name}");
    let path = child.strip_prefix("engram-cli ")?;
    if let Some((_, about)) = GROUPS.iter().find(|(g, _)| *g == path) {
        return Some(Parser { prog: child.clone(), about, args: vec![help_arg(), sub_arg("leaf", leaves(path))], sub: Some(next_parser) });
    }
    leaf_parser(&child, path)
}

pub fn parser() -> Parser {
    Parser {
        prog: "engram-cli".to_owned(),
        about: "Engram API 클라이언트",
        args: vec![help_arg(), sub_arg("cmd", TOP.to_vec())],
        sub: Some(next_parser),
    }
}

/// `project <이름>` 은 `project show <이름>` 이다.
pub fn with_show(argv: Vec<String>) -> Vec<String> {
    if argv.len() > 1 && argv[0] == "project" && !["show", "new", "set", "-h", "--help"].contains(&argv[1].as_str()) {
        let mut out = vec![argv[0].clone(), "show".to_owned()];
        out.extend_from_slice(&argv[1..]);
        return out;
    }
    argv
}

pub fn parse_failed(h: Halt) -> i32 {
    match h {
        Halt::Help(text) => {
            print!("{text}");
            0
        }
        Halt::Usage(text) => {
            eprintln!("{text}");
            2
        }
    }
}

fn is_id(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
}

/// 읽기를 영역 하나로 거르는 `--area`. 큰 영역은 자식 영역 것까지다.
fn area_only() -> Arg {
    Arg::opt("--area").help("영역 이름이나 id. 그 영역 것만 본다(큰 영역은 작은 영역 것까지)")
}

fn value_of(a: &Ns, key: &str) -> String {
    str_of(a.get(key))
}

fn or_null(a: &Ns, f: &str) -> Value {
    if a.str(f).is_some_and(|s| !s.is_empty()) { a.get(f).clone() } else { Value::Null }
}

fn tags_of(s: &str) -> Value {
    Value::List(s.split(',').map(strip).filter(|t| !t.is_empty()).map(Value::str).collect())
}

fn loaded(r: Result<Value, LoadError>, what: &str) -> Result<Value, Stop> {
    match r {
        Ok(v) => Ok(v),
        Err(LoadError::Invalid) => Err(Stop::Input(format!("{what}: JSON 이 아니에요"))),
        Err(LoadError::TooDeep) => Err(Stop::Crash("RecursionError".to_owned())),
    }
}

/// `Path(f).read_text()` 뒤 `json.loads`.
pub fn read_json(file: &str) -> Result<Value, Stop> {
    let bytes = std::fs::read(Path::new(file)).map_err(|e| Stop::Input(e.to_string()))?;
    let text = String::from_utf8(bytes).map_err(|e| Stop::Input(e.to_string()))?;
    loaded(json::loads(&text), file)
}

fn set_request(a: &Ns, project: bool) -> Result<Steps, Stop> {
    let mut changes = IndexMap::new();
    let fields: &[&str] = if project { &PROJECT_FIELDS } else { &SET_FIELDS };
    for &f in fields {
        if !a.has(f) {
            continue;
        }
        let text = a.str(f).unwrap_or_default();
        let (key, v) = match (project, f) {
            (_, "day" | "project" | "starts_at" | "ends_at" | "end_day" | "tz") | (true, "type") => (f, or_null(a, f)),
            (true, "due") => ("day", or_null(a, f)),
            (true, "name") => ("title", a.get(f).clone()),
            (true, "summary") => ("body", a.get(f).clone()),
            (true, "props") => ("props", loaded(json::loads(text), "--props")?),
            // 반복 규칙은 JSON 객체다(055). 빈 글이면 반복을 지운다. 뺀 날(skip)도 이 값에 들어 있어 통째로 갈아 끼운다.
            // 할 일에도 쓴다(끝내면 다음 회차가 생긴다). 할 일의 규칙에는 skip 을 못 쓴다
            (false, "repeat") if text.is_empty() => ("repeat", Value::Null),
            (false, "repeat") => ("repeat", loaded(json::loads(text), "--repeat")?),
            (false, "tags") => ("tags", tags_of(text)),
            _ => (f, a.get(f).clone()),
        };
        changes.insert(key.to_owned(), v);
    }
    let mut body = dict([
        ("actor", a.get("actor").clone()),
        ("id", a.get("id").clone()),
        ("expected_version", a.get("version").clone()),
        ("changes", Value::Dict(changes)),
    ]);
    given(&mut body, a, &SET_EXTRAS);
    given(&mut body, a, &["said_by"]);
    if a.on("whole_body") {
        body.insert("whole_body".to_owned(), Value::Bool(true));
    }
    Ok(Steps::Call("PUT", "/item".to_owned(), Some(encode(body))))
}

fn daily_request(a: &Ns) -> Result<Steps, Stop> {
    let Value::List(pairs) = a.get("pairs") else { return Err(Stop::Crash("pairs".to_owned())) };
    if pairs.is_empty() {
        let mut q = vec![("type".to_owned(), value_of(a, "type"))];
        if a.has("day") {
            q.push(("day".to_owned(), value_of(a, "day")));
        }
        return Ok(get(format!("/daily?{}", urlencode(&q))));
    }
    if !(a.has("actor") && a.has("source_key") && a.has("text")) {
        return Err(Stop::Input("쓸 때는 --actor, --source-key, --text 가 꼭 있어요".to_owned()));
    }
    let mut set = IndexMap::new();
    for p in pairs {
        if let Value::List(kv) = p {
            set.insert(str_of(&kv[0]), kv[1].clone());
        }
    }
    let mut body = dict([
        ("actor", a.get("actor").clone()),
        ("type", a.get("type").clone()),
        ("set", Value::Dict(set)),
        ("source_key", a.get("source_key").clone()),
        ("text", a.get("text").clone()),
    ]);
    given(&mut body, a, &["day"]);
    if a.on("only_empty") {
        body.insert("only_empty".to_owned(), Value::Bool(true));
    }
    Ok(post("/daily", body))
}

fn meal_request(a: &Ns) -> Steps {
    let mut body = dict([("actor", a.get("actor").clone()), ("slot", a.get("slot").clone()), ("food", a.get("food").clone())]);
    given(&mut body, a, &["day", "source_key", "text"]);
    post("/meal", body)
}

/// 줄 하나를 `{items: [줄]}` 로 보낸다. 금액은 `--side out` 이면 − 로 바꾼다(받은 내역은 통장·카드에서 본 부호로 둔다).
#[cfg(feature = "ledger")]
fn ledger_inbox_request(a: &Ns) -> Result<Steps, Stop> {
    let n: i128 = match a.get("amount") {
        Value::Int(n) => n.parse().map_err(|_| Stop::Crash("amount".to_owned()))?,
        _ => return Err(Stop::Crash("amount".to_owned())),
    };
    let amount = if a.str("side") == Some("out") { -n } else { n };
    let mut row = dict([("date", a.get("date").clone()), ("instrument", a.get("instrument").clone()), ("amount", Value::int(amount))]);
    given(&mut row, a, &["time", "counterparty", "memo", "category", "kind", "ref", "source"]);
    Ok(post("/ledger/inbox", dict([("actor", a.get("actor").clone()), ("items", Value::List(vec![Value::Dict(row)]))])))
}

fn type_put_request(a: &Ns) -> Result<Steps, Stop> {
    let spec = read_json(a.str("file").unwrap_or_default())?;
    let Value::Dict(spec) = spec else { return Err(no_props()) };
    if !spec.contains_key("props") {
        return Err(no_props());
    }
    let mut body = dict([("actor", a.get("actor").clone())]);
    for k in ["name", "kind", "props", "subkinds", "statuses"] {
        if let Some(v) = spec.get(k) {
            body.insert(k.to_owned(), v.clone());
        }
    }
    if a.has("version") {
        body.insert("expected_version".to_owned(), a.get("version").clone());
    }
    Ok(Steps::Call("PUT", "/type".to_owned(), Some(encode(body))))
}

fn no_props() -> Stop {
    Stop::Input("props 가 있는 JSON 객체가 아니에요. props 가 없으면 틀의 칸이 모두 지워져요".to_owned())
}

fn tag_request(a: &Ns, op: &str, tags: Value, target: Option<Value>) -> Steps {
    let mut body = dict([
        ("actor", a.get("actor").clone()),
        ("op", Value::str(op)),
        ("tags", tags),
        (
            "scope",
            match a.get("scope") {
                Value::Null => Value::List(vec![]),
                v => v.clone(),
            },
        ),
        ("apply", a.get("apply").clone()),
    ]);
    if let Some(t) = target {
        body.insert("target".to_owned(), t);
    }
    if a.on("q") {
        body.insert("q".to_owned(), a.get("q").clone());
    }
    post("/tags", body)
}

/// 접수 본문의 이름표만 고친다. 다른 글은 그대로 두고, 깨진 본문은 서버가 거절하게 넘긴다.
fn label_capture(raw: Vec<u8>) -> Vec<u8> {
    let Ok(Value::Dict(mut body)) = json::loads_bytes(&raw) else { return raw };
    let Some(Value::Str(actor)) = body.get("actor") else { return raw };
    if actor != "devbot" {
        return raw;
    }
    body.insert("actor".into(), Value::Str(ids::fresh_actor("devbot")));
    dumps(&Value::Dict(body), false, false).into_bytes()
}

pub fn request(name: &str, a: &Ns) -> Result<Steps, Stop> {
    let one = |key: &str, q: &str| urlencode(&[(key.to_owned(), value_of(a, q))]);
    Ok(match name {
        "today" => get(if a.on("only") { format!("/today?{}", one("only", "only")) } else { "/today".to_owned() }),
        "set" => set_request(a, false)?,
        "project set" => set_request(a, true)?,
        "capture" => {
            let raw = match a.str("file").filter(|f| !f.is_empty()) {
                Some(f) => std::fs::read(f).map_err(|e| Stop::Input(e.to_string()))?,
                None => {
                    let mut buf = Vec::new();
                    std::io::stdin().read_to_end(&mut buf).map_err(|e| Stop::Input(e.to_string()))?;
                    buf
                }
            };
            Steps::Call("POST", "/capture".to_owned(), Some(label_capture(raw)))
        }
        "remember" => {
            let key = a.str("source_key").filter(|k| !k.is_empty()).map_or_else(|| format!("cli:{}", ids::uuid4()), str::to_owned);
            let mut body = dict([
                ("actor", a.get("actor").clone()),
                ("kind", a.get("kind").clone()),
                ("title", a.get("title").clone()),
                ("source_key", Value::Str(key)),
            ]);
            given(&mut body, a, &["body", "source", "review_on", "supersedes", "areas", "project", "occurred_at"]);
            if a.on("only_project") {
                body.insert("only_project".to_owned(), Value::Bool(true));
            }
            post("/remember", body)
        }
        "day" => get(format!("/day?{}", one("date", "date"))),
        "journal" => get(if a.on("date") { format!("/day?{}", one("date", "date")) } else { "/today".to_owned() }),
        "project show" => get(format!("/project?{}", one(if is_id(a.str("name").unwrap_or_default()) { "id" } else { "name" }, "name"))),
        "project new" => {
            let key = a.str("source_key").filter(|k| !k.is_empty()).map_or_else(|| format!("cli:{}", ids::uuid4()), str::to_owned);
            let mut body = dict([
                ("actor", a.get("actor").clone()),
                ("name", a.get("name").clone()),
                ("subkind", a.get("kind").clone()),
                ("source_key", Value::Str(key)),
            ]);
            given(&mut body, a, &["type", "status", "due", "summary", "aliases", "parent", "props", "occurred_at"]);
            post("/project", body)
        }
        "projects" => {
            let mut q = Vec::new();
            if a.on("kind") {
                q.push(("subkind".to_owned(), value_of(a, "kind")));
            }
            if a.on("all") {
                q.push(("all".to_owned(), "1".to_owned()));
            }
            get(if q.is_empty() { "/projects".to_owned() } else { format!("/projects?{}", urlencode(&q)) })
        }
        "resolve" => get(format!("/resolve?{}", one("name", "name"))),
        "alias add" | "alias rm" => post(
            if name == "alias add" { "/alias" } else { "/alias/remove" },
            dict([("actor", a.get("actor").clone()), ("id", a.get("id").clone()), ("alias", a.get("alias").clone())]),
        ),
        "link add" => {
            let mut body = dict([
                ("actor", a.get("actor").clone()),
                ("from", a.get("from_id").clone()),
                ("to", a.get("to_id").clone()),
                ("kind", a.get("kind").clone()),
            ]);
            given(&mut body, a, &["props", "occurred_at"]);
            post("/link", body)
        }
        "link rm" => {
            let mut body = dict([("actor", a.get("actor").clone()), ("id", a.get("id").clone())]);
            given(&mut body, a, &["occurred_at"]);
            post("/link/remove", body)
        }
        "links" => get(format!("/links?id={}", value_of(a, "id"))),
        "types" => get("/types"),
        "type put" => type_put_request(a)?,
        "type body" => {
            let text = if a.on("clear") {
                String::new()
            } else {
                let raw = match a.str("file").filter(|f| !f.is_empty()) {
                    Some(f) => std::fs::read(f).map_err(|e| Stop::Input(e.to_string()))?,
                    None => {
                        let mut buf = Vec::new();
                        std::io::stdin().read_to_end(&mut buf).map_err(|e| Stop::Input(e.to_string()))?;
                        buf
                    }
                };
                let text = String::from_utf8(raw).map_err(|e| Stop::Input(e.to_string()))?;
                // 빈 글은 본문 틀을 떼는 것이라, 실수로 빈 입력을 보낸 것과 가린다
                if text.trim().is_empty() {
                    return Err(Stop::Input("본문 틀 글이 비었어요. 떼려면 --clear 를 써요".to_owned()));
                }
                text
            };
            post("/type/body", dict([("actor", a.get("actor").clone()), ("name", a.get("name").clone()), ("body", Value::Str(text))]))
        }
        "daily" => daily_request(a)?,
        "meal" => meal_request(a),
        #[cfg(feature = "ledger")]
        "ledger inbox" => ledger_inbox_request(a)?,
        "routine add" | "routine set" | "routine pause" | "routine resume" | "routine remove" => {
            let op = name.rsplit(' ').next().unwrap_or_default();
            let mut body = dict([("actor", a.get("actor").clone()), ("op", Value::str(op)), ("name", a.get("name").clone())]);
            given(&mut body, a, &["days", "new_name"]);
            post("/routine", body)
        }
        "routine check" => Steps::Routine(CHECKED),
        "routine uncheck" => Steps::Routine(""),
        "routine list" => get(if a.on("date") {
            format!("/routines?{}", urlencode(&[("from".to_owned(), value_of(a, "date")), ("to".to_owned(), value_of(a, "date"))]))
        } else {
            "/routines".to_owned()
        }),
        "triage" => get(if a.on("limit") { format!("/triage?limit={}", value_of(a, "limit")) } else { "/triage".to_owned() }),
        "find" | "search" => {
            let mut q = vec![("q".to_owned(), value_of(a, "q"))];
            if a.on("area") {
                q.push(("area".to_owned(), value_of(a, "area")));
            }
            get(format!("/find?{}", urlencode(&q)))
        }
        "items" => {
            let mut q = vec![("kind".to_owned(), if a.on("kind") { value_of(a, "kind") } else { "note".to_owned() })];
            if let Value::List(tags) = a.get("tag") {
                q.extend(tags.iter().map(|t| ("tag".to_owned(), str_of(t))));
            }
            for k in ["from", "to", "by", "limit"] {
                if a.on(k) {
                    q.push((k.to_owned(), value_of(a, k)));
                }
            }
            get(format!("/items?{}", urlencode(&q)))
        }
        "find-eval" => Steps::Eval(str_of(a.get("file"))),
        "get" => {
            let mut q = vec![("id".to_owned(), value_of(a, "id"))];
            if a.has("part") {
                q.push(("part".to_owned(), value_of(a, "part")));
            }
            get(format!("/item?{}", urlencode(&q)))
        }
        "status" => get("/health"),
        "brief" => {
            let mut q: Vec<(String, String)> =
                ["area", "project"].iter().filter(|k| a.on(k)).map(|k| ((*k).to_owned(), value_of(a, k))).collect();
            if !a.on("project") {
                // 프로젝트 전용 기억은 그 저장소 세션에만 실린다. 작업판(work start)처럼 이 폴더의 저장소를 본다
                #[cfg(feature = "work")]
                let here = || crate::work::current_repo();
                #[cfg(not(feature = "work"))]
                let here = || Ok::<_, Stop>(None);
                let repo = match a.str("repo").filter(|r| !r.is_empty()) {
                    Some(r) => Some(r.to_owned()),
                    None => here()?,
                };
                if let Some(r) = repo {
                    q.push(("repo".to_owned(), r));
                }
            }
            get(if q.is_empty() { "/brief".to_owned() } else { format!("/brief?{}", urlencode(&q)) })
        }
        "doctor" => Steps::Doctor,
        "agenda" => {
            let mut q = vec![("from".to_owned(), value_of(a, "from"))];
            if a.has("to") {
                q.push(("to".to_owned(), value_of(a, "to")));
            }
            if a.on("area") {
                q.push(("area".to_owned(), value_of(a, "area")));
            }
            get(format!("/agenda?{}", urlencode(&q)))
        }
        "todos" => get(if a.on("area") { format!("/todos?{}", one("area", "area")) } else { "/todos".to_owned() }),
        "purge" => post(
            "/purge",
            dict([
                ("actor", a.get("actor").clone()),
                ("document_id", a.get("document_id").clone()),
                ("reason", a.get("reason").clone()),
                ("apply", a.get("apply").clone()),
            ]),
        ),
        "purge-item" => post(
            "/purge-item",
            dict([
                ("actor", a.get("actor").clone()),
                ("id", a.get("id").clone()),
                ("reason", a.get("reason").clone()),
                ("contents", a.get("with_contents").clone()),
                ("apply", a.get("apply").clone()),
            ]),
        ),
        "clear-history" => {
            if !a.has("id") && !a.has("before") {
                return Err(Stop::Say("clear-history: 항목 id 나 --before 가 있어야 해요".to_owned()));
            }
            let mut body = dict([("actor", a.get("actor").clone())]);
            if a.on("id") {
                body.insert("id".to_owned(), a.get("id").clone());
            }
            if a.on("before") {
                body.insert("before".to_owned(), a.get("before").clone());
            }
            body.insert("reason".to_owned(), a.get("reason").clone());
            body.insert("apply".to_owned(), a.get("apply").clone());
            post("/clear-history", body)
        }
        "drift" => get(if a.on("days") { format!("/drift?days={}", value_of(a, "days")) } else { "/drift".to_owned() }),
        "tags" => get(if a.on("max") { format!("/tags?max={}", value_of(a, "max")) } else { "/tags".to_owned() }),
        "rejects" => get(if a.on("days") { format!("/rejects?days={}", value_of(a, "days")) } else { "/rejects".to_owned() }),
        "find-times" => get(if a.on("days") { format!("/timings?days={}", value_of(a, "days")) } else { "/timings".to_owned() }),
        "tag rename" => tag_request(a, "rename", Value::List(vec![a.get("old").clone()]), Some(a.get("new").clone())),
        "tag merge" => tag_request(a, "merge", a.get("names").clone(), Some(a.get("into").clone())),
        "tag delete" => tag_request(a, "delete", a.get("names").clone(), None),
        "tag add" => tag_request(a, "add", Value::List(vec![]), Some(a.get("name").clone())),
        "tag undo" => post("/tags/undo", dict([("actor", a.get("actor").clone()), ("op_id", a.get("id").clone())])),
        "purge-switch" => {
            post("/purge-switch", dict([("actor", a.get("actor").clone()), ("open", Value::Bool(a.str("state") == Some("on")))]))
        }
        #[cfg(feature = "manuscript")]
        _ if name.starts_with("ms ") => return crate::ms::request(name, a),
        #[cfg(feature = "work")]
        _ if name.starts_with("work ") => return crate::work::request(name, a),
        _ => return Err(Stop::Crash(format!("모르는 명령: {name}"))),
    })
}

/// 찾기 품질에서 보는 위 몇 개.
const EVAL_TOP: usize = 5;

/// `find-eval`: 질의마다 `/find?limit=5&eval=1` 을 부르고(eval=1 은 찾기 시간 기록에서 빠진다), 기대 항목 중 위 5개 안에 든 몫(Recall@5)을 평균한다.
/// 질의 글과 기대 id 는 파일에만 있다(개인 자료라 저장소에 두지 않는다).
pub fn find_eval(file: &str, api: &mut ids::Api) -> Result<Value, Stop> {
    let bad = |why: &str| Stop::Input(format!("{file}: {why}"));
    let Value::List(cases) = read_json(file)? else { return Err(bad("JSON 목록이 아니에요")) };
    if cases.is_empty() {
        return Err(bad("질의가 없어요"));
    }
    let (mut sum, mut ms, mut misses) = (0.0, Vec::new(), Vec::new());
    for c in &cases {
        let q = match c {
            Value::Dict(m) => m.get("q").and_then(|v| if let Value::Str(s) = v { Some(s.clone()) } else { None }),
            _ => None,
        };
        let want: Vec<String> = match c {
            Value::Dict(m) => match m.get("want") {
                Some(Value::List(l)) => l.iter().filter_map(|v| if let Value::Int(n) = v { Some(n.clone()) } else { None }).collect(),
                _ => Vec::new(),
            },
            _ => Vec::new(),
        };
        let Some(q) = q.filter(|q| !q.is_empty() && !want.is_empty()) else {
            return Err(bad("줄마다 q(글)와 want(id 목록)가 있어야 해요"));
        };
        let t0 = std::time::Instant::now();
        let got = api("GET", &format!("/find?{}", urlencode(&[("q", q.as_str()), ("limit", "5"), ("eval", "1")])), None)?;
        ms.push(t0.elapsed().as_millis());
        let mut top: Vec<String> = Vec::new();
        if let Value::Dict(m) = &got
            && let Some(Value::List(rows)) = m.get("rows")
        {
            for r in rows {
                if let Value::Dict(r) = r
                    && let Some(Value::Int(id)) = r.get("item_id")
                    && !top.contains(id)
                    && top.len() < EVAL_TOP
                {
                    top.push(id.clone());
                }
            }
        }
        let hit = want.iter().filter(|w| top.contains(w)).count();
        sum += hit as f64 / want.len() as f64;
        if hit < want.len() {
            let ids = |l: &[String]| Value::List(l.iter().map(|n| Value::Int(n.clone())).collect());
            misses.push(Value::dict([("q", Value::Str(q)), ("want", ids(&want)), ("got", ids(&top))]));
        }
    }
    ms.sort_unstable();
    let n = cases.len();
    let mean = ms.iter().sum::<u128>() / n as u128;
    let p95 = ms[(n * 95).div_ceil(100) - 1];
    Ok(Value::dict([
        ("n", Value::int(n as i128)),
        ("recall_at_5", Value::Float((sum / n as f64 * 1000.0).round() / 1000.0)),
        ("mean_ms", Value::int(mean as i128)),
        ("p95_ms", Value::int(p95 as i128)),
        ("misses", Value::List(misses)),
    ]))
}
