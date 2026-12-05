//! 개발 조망 화면이 저장소에서 읽는 것: 커밋과 로드맵 파일. API 와 DB 는 저장소를 모른다.
//!
//! 이 맥의 저장소만 본다. git fetch 를 부르지 않으므로 받아 오지 않은 커밋은 빠진다.
//! 자료는 `Value` 사전이다. `assemble` 의 결과를 `dev_page` 가 그대로 읽는다.

use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::path::{Component, Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{LazyLock, Mutex};
use std::time::Duration;

use engram_cli::ids::repo_name;
use engram_cli::repodocs::{self, Tree};
use engram_core::json::Value;
use engram_core::{proc, py};
use indexmap::IndexMap;

use crate::date::{Date, Stamp};
use crate::v::{R, at, get, is, items, s_of, truthy};

const KEEP_SECONDS: f64 = 300.0;
const GIT_SECONDS: u64 = 10;
const WORKERS: usize = 6;
const ROADMAP_ROWS: usize = 3;
const ROAD_PAST: usize = 6;
const ROAD_LOG: &str = "300";
const MONTHS: i64 = 3;
/// 줄마다 그리는 일별 막대의 날 수. 오늘이 마지막 칸이다.
const DAYS: i64 = 14;

/// 경로에서 읽은 줄. 저장소 경로가 없는 프로젝트는 키가 `None` 이다.
pub type Scans = IndexMap<Option<String>, Value>;

struct Kept {
    scan: Value,
    at: f64,
    day: Date,
}

static CACHE: LazyLock<Mutex<HashMap<Option<String>, Kept>>> = LazyLock::new(Default::default);
/// (경로, 원격 기본 브랜치 커밋) → 문서 검사. 커밋은 받아 올 때만 바뀌어 5분보다 오래 둔다.
static CHECKED: LazyLock<Mutex<HashMap<(String, String), Value>>> = LazyLock::new(Default::default);

fn git(path: &str, args: &[&str]) -> Option<String> {
    let p = proc::run(Command::new("git").arg("-C").arg(path).args(args), Duration::from_secs(GIT_SECONDS)).ok()?;
    p.status.success().then(|| String::from_utf8_lossy(&p.stdout).replace("\r\n", "\n").replace('\r', "\n"))
}

/// `Path.resolve()`. `canonicalize` 는 없는 경로에서 실패하고 macOS 에서 글자 크기까지 디스크대로 바꾼다.
fn resolve(p: &Path) -> PathBuf {
    let parts = |p: &Path| -> Vec<OsString> { p.components().map(|c| c.as_os_str().to_owned()).rev().collect() };
    let (mut out, mut rest, mut links) = (PathBuf::from("/"), parts(p), 0);
    while let Some(part) = rest.pop() {
        match Path::new(&part).components().next() {
            Some(Component::RootDir) => out = PathBuf::from("/"),
            Some(Component::ParentDir) => {
                out.pop();
            }
            Some(Component::Normal(_)) => {
                let next = out.join(&part);
                match std::fs::read_link(&next) {
                    Ok(aim) if links < 40 => {
                        links += 1;
                        rest.extend(parts(&aim));
                    }
                    _ => out = next,
                }
            }
            _ => {}
        }
    }
    out
}

/// 개발 화면 줄의 「지나온 길」 글 칸. road_past 에서 읽어 가장 새로운 ROADMAP_ROWS 개를 오래된 것부터 준다.
fn recent_past(dir: &str, today: Date) -> Vec<Value> {
    let (past, _) = road_past(dir, today);
    let mut rows = Vec::new();
    for p in &past[past.len().saturating_sub(ROADMAP_ROWS)..] {
        if let (Ok(title), Ok(day)) = (get(p, "title"), get(p, "day")) {
            rows.push(Value::dict([("text", title.clone()), ("day", day.clone())]));
        }
    }
    rows
}

/// 개발 화면 줄의 「지나온 길」 재료. 기본 가지의 첫 부모 줄을 따라 머지된 PR 의 제목(PR 없이 넣은 커밋은 그 제목)을 오래된 것부터 준다.
/// 날짜와 상관없이 가장 새로운 ROAD_PAST 개다. 한동안 쉰 저장소도 마지막으로 한 일이 보인다. 둘째 값은 최근 DAYS 일 안에 그보다 더 있는 수다.
/// 로드맵 파일은 읽지 않는다. 어느 저장소든 재료가 같아야 하고, 파일은 밀리지만 git 은 밀리지 않는다.
pub fn road_past(dir: &str, today: Date) -> (Vec<Value>, usize) {
    let read = |r: &&str| git(dir, &["log", "--first-parent", "-n", ROAD_LOG, "--format=%ct%x00%s%x00%b%x1e", r, "--", "."]);
    let Some(log) = ["origin/main", "origin/master", "HEAD"].iter().find_map(read) else { return (Vec::new(), 0) };
    let mut rows = Vec::new();
    for rec in log.split('\x1e') {
        let mut f = rec.trim_matches('\n').splitn(3, '\0');
        let (Some(stamp), Some(subject)) = (f.next(), f.next()) else { continue };
        let Some((at, day)) = kst_day(stamp) else { continue };
        // 뒤의 꼴은 bin/engram-merge 가 쓴다
        let title = if subject.starts_with("Merge pull request ") || (subject.starts_with("PR #") && subject.ends_with(" 머지")) {
            f.next().unwrap_or("").lines().map(py::strip).find(|l| !l.is_empty()).unwrap_or(subject)
        } else if subject.starts_with("Merge ") {
            continue; // 가지를 합친 흔적일 뿐 한 일이 아니다
        } else {
            subject
        };
        rows.push((day, at, py::strip(title).to_owned()));
    }
    let recent = rows.iter().filter(|r| today.since(r.0) < DAYS).count();
    let shown = rows.len().min(ROAD_PAST);
    // t: 머지 시각(초). 개발 보드가 「새로」를 그날 0시가 아니라 이 시각으로 가린다
    let past = rows[..shown].iter().rev().map(|(day, at, title)| {
        Value::dict([("title", Value::str(title.as_str())), ("day", Value::Str(day.iso())), ("t", Value::Int(at.to_string()))])
    });
    (past.collect(), recent.saturating_sub(shown))
}

fn last_months(today: Date) -> Vec<String> {
    let now = i64::from(today.y) * 12 + i64::from(today.m) - 1;
    (now - MONTHS + 1..=now).map(|m| format!("{}-{:02}", m / 12, m % 12 + 1)).collect()
}

fn gone(path: Option<&str>, state: &str) -> Value {
    Value::dict([("path", path.map_or(Value::Null, Value::str)), ("state", Value::str(state))])
}

/// `int(stamp)` 와 `datetime.fromtimestamp(stamp, KST).date()`.
fn kst_day(stamp: &str) -> Option<(i64, Date)> {
    let n: i64 = py::parse_int(stamp)?.parse().ok()?;
    let date = Stamp { micros: n.checked_mul(1_000_000)? }.kst().date;
    (1..=9999).contains(&date.y).then_some((n, date))
}

pub fn scan(path: Option<&str>, today: Date) -> Value {
    let Some(dir) = path.filter(|p| p.starts_with('/') && Path::new(p).is_dir()) else { return gone(path, "gone") };
    let failed = || gone(path, "failed");
    let got = (
        git(dir, &["rev-parse", "--show-toplevel", "--git-common-dir"]),
        git(dir, &["log", "--exclude=refs/stash", "--all", "--no-merges", "--format=%ct%x00%s", "--", "."]),
    ); // stash 는 커밋이 아니다
    let (Some(place), Some(log)) = got else { return failed() };
    let mut lines = place.split('\n');
    let (Some(top), Some(common)) = (lines.next(), lines.next()) else { return failed() };
    let mut rows = Vec::new();
    for line in log.split('\n').filter(|l| !l.is_empty()) {
        let (stamp, subject) = line.split_once('\0').unwrap_or((line, ""));
        // 저장소 하나가 이상해도 그 줄만 숫자 없이 그린다
        let Some((n, day)) = kst_day(stamp) else { return failed() };
        rows.push((n, subject, day));
    }
    let mut days: Vec<Date> = rows.iter().map(|r| r.2).collect();
    days.sort();
    let url = git(dir, &["remote", "get-url", "origin"]).filter(|u| !u.is_empty());
    let repo = url.as_deref().and_then(repo_name);
    let since = today.plus(-1);
    // max 는 같은 값이면 처음 것을 준다. Rust max_by_key 는 마지막 것이라 직접 돈다
    let newest =
        rows.iter().fold(None, |best: Option<&(i64, &str, Date)>, r| if best.is_some_and(|b| b.0 >= r.0) { best } else { Some(r) });
    let months = last_months(today).into_iter().map(|m| {
        let n = days.iter().filter(|d| d.iso().starts_with(&m)).count();
        Value::List(vec![Value::Str(m), Value::int(n as i128)])
    });
    // 최근 DAYS 일의 날마다 커밋 수. 오늘이 마지막 칸이다
    let mut daily = vec![0i128; DAYS as usize];
    for d in &days {
        if let Some(n) = usize::try_from(DAYS - 1 - today.since(*d)).ok().and_then(|i| daily.get_mut(i)) {
            *n += 1;
        }
    }
    // 어제 0시부터 오늘 24시까지를 0..1000 으로 본 자리, 시각, 제목. 시간 띠가 그대로 찍는다
    let mut hits: Vec<(i64, Value)> = rows
        .iter()
        .filter(|r| r.2 == today || r.2 == since)
        .map(|r| {
            let secs = (r.0 + 9 * 3600).rem_euclid(86400) + if r.2 == today { 86400 } else { 0 };
            let hm = Stamp { micros: r.0 * 1_000_000 }.kst().hm();
            (r.0, Value::List(vec![Value::int((secs * 1000 / 172_800).into()), Value::Str(hm), Value::str(r.1)]))
        })
        .collect();
    hits.sort_by_key(|h| h.0);
    let day_or_none = |d: Option<&Date>| d.map_or(Value::Null, |d| Value::str(d.iso()));
    Value::dict([
        ("path", Value::str(dir)),
        ("state", Value::str("ok")),
        ("key", Value::Str(resolve(&Path::new(dir).join(common)).to_string_lossy().into_owned())),
        ("top", Value::str(top)),
        ("whole", Value::Bool(resolve(Path::new(dir)) == resolve(Path::new(top)))),
        ("repo", repo.map_or(Value::Null, Value::Str)),
        ("total", Value::int(rows.len() as i128)),
        ("first", day_or_none(days.first())),
        ("last", day_or_none(days.last())),
        ("recent", Value::int(days.iter().filter(|d| **d >= since).count() as i128)),
        ("subject", newest.map_or(Value::Null, |r| Value::str(r.1))),
        ("months", Value::List(months.collect())),
        ("daily", Value::List(daily.into_iter().map(Value::int).collect())),
        ("hits", Value::List(hits.into_iter().map(|h| h.1).collect())),
        ("roadmap", Value::List(recent_past(dir, today))),
        ("docs_behind", docs_behind(dir).map_or(Value::Null, |n| Value::int(n.into()))),
        ("docs_check", docs_check(dir, top)),
    ])
}

/// 원격 기본 브랜치(`origin/HEAD`)에서 이 폴더를 문서 규칙(`engram-cli repo-docs check`)으로 본 결과. 빈 목록이면 통과다.
/// 원격을 받지 않았거나 그 커밋의 이 폴더에 AGENTS.md 가 없으면 Null 이다.
fn docs_check(dir: &str, top: &str) -> Value {
    let Some(sha) = git(dir, &["rev-parse", "-q", "--verify", "origin/HEAD^{commit}"]) else { return Value::Null };
    let key = (dir.to_owned(), sha.trim().to_owned());
    if let Some(hit) = CHECKED.lock().unwrap_or_else(|e| e.into_inner()).get(&key) {
        return hit.clone();
    }
    let Some(prefix) = git(dir, &["rev-parse", "--show-prefix"]) else { return Value::Null };
    let Some(tree) = repodocs::Git::new(Path::new(top), &key.1, prefix.trim_end_matches('\n')) else { return Value::Null };
    let got = if tree.is_file("AGENTS.md") {
        Value::List(repodocs::check(&tree, false).into_iter().map(Value::Str).collect())
    } else {
        Value::Null
    };
    let mut kept = CHECKED.lock().unwrap_or_else(|e| e.into_inner());
    kept.retain(|(d, _), _| *d != key.0);
    kept.insert(key, got.clone());
    got
}

/// 이 경로의 `docs/architecture.md` 를 마지막으로 고친 뒤 HEAD 에 쌓인 커밋 수. 병합은 빼고 이 경로 아래만 센다.
/// 파일이 없거나 아직 커밋하지 않았으면 `None` 이다.
fn docs_behind(dir: &str) -> Option<i64> {
    if !Path::new(dir).join("docs/architecture.md").is_file() {
        return None;
    }
    let last = git(dir, &["log", "-1", "--format=%H", "--", "docs/architecture.md"])?;
    let last = last.trim();
    if last.is_empty() {
        return None;
    }
    git(dir, &["rev-list", "--count", "--no-merges", &format!("{last}..HEAD"), "--", "."])?.trim().parse().ok()
}

/// 시험에서는 `ENGRAM_TEST_CLOCK` 을 따른다. 5분이 지났는지 보려고 시계를 돌린다.
#[cfg(feature = "testing")]
fn clock() -> f64 {
    crate::date::now().micros as f64 / 1e6
}

#[cfg(not(feature = "testing"))]
fn clock() -> f64 {
    static START: LazyLock<std::time::Instant> = LazyLock::new(std::time::Instant::now);
    START.elapsed().as_secs_f64()
}

fn scan_many(paths: &[Option<String>], today: Date) -> Vec<Value> {
    let (next, out) = (AtomicUsize::new(0), Mutex::new(vec![Value::Null; paths.len()]));
    std::thread::scope(|s| {
        for _ in 0..WORKERS.min(paths.len()) {
            s.spawn(|| {
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    let Some(path) = paths.get(i) else { break };
                    let got = scan(path.as_deref(), today);
                    out.lock().unwrap_or_else(|e| e.into_inner())[i] = got;
                }
            });
        }
    });
    out.into_inner().unwrap_or_else(|e| e.into_inner())
}

/// 뒤에서 다시 읽는 중인지. 끝나거나 죽으면 내려간다.
static REREADING: AtomicBool = AtomicBool::new(false);

struct Rereading;

impl Drop for Rereading {
    fn drop(&mut self) {
        REREADING.store(false, Ordering::SeqCst);
    }
}

/// 5분이 지난 것을 뒤에서 다시 읽어 넣는다. 이미 읽는 중이면 그냥 둔다(다음 요청이 남은 것을 맡긴다).
fn reread_behind(old: Vec<Option<String>>, today: Date, now: f64) {
    if old.is_empty() || REREADING.swap(true, Ordering::SeqCst) {
        return;
    }
    let started = std::thread::Builder::new().spawn(move || {
        let _held = Rereading;
        let scans = scan_many(&old, today);
        let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
        for (path, scan) in old.into_iter().zip(scans) {
            cache.insert(path, Kept { scan, at: now, day: today });
        }
    });
    if started.is_err() {
        REREADING.store(false, Ordering::SeqCst);
    }
}

/// 처음 보거나 날이 바뀐 것은 기다려 읽는다. 오늘 읽었지만 5분이 지난 것은 옛 결과를 바로 주고 뒤에서 다시 읽는다.
fn read_many(cache: &mut HashMap<Option<String>, Kept>, paths: &[Option<String>], today: Date) -> Scans {
    let now = clock();
    let unread: Vec<Option<String>> = paths.iter().filter(|p| !cache.get(*p).is_some_and(|k| k.day == today)).cloned().collect();
    for (path, scan) in unread.iter().zip(scan_many(&unread, today)) {
        cache.insert(path.clone(), Kept { scan, at: now, day: today });
    }
    let old = paths.iter().filter(|p| cache.get(*p).is_some_and(|k| now - k.at >= KEEP_SECONDS)).cloned().collect();
    reread_behind(old, today, now);
    paths.iter().filter_map(|p| cache.get(p).map(|k| (p.clone(), k.scan.clone()))).collect()
}

/// 화면이 1분마다 저장소를 돌지 않게 5분 저장한다. 5분이 지나도 화면을 기다리게 하지 않는다(`read_many`). 하위 폴더 줄이 있으면 저장소 전체 수를 세려고 맨 위도 읽는다.
pub fn scan_all(paths: &[Option<String>], today: Date) -> Scans {
    let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    let mut seen = HashSet::new();
    let unique: Vec<Option<String>> = paths.iter().filter(|p| seen.insert(*p)).cloned().collect();
    let mut got = read_many(&mut cache, &unique, today);
    let mut tops: Vec<Option<String>> = Vec::new();
    for s in got.values() {
        if let Ok(Value::Str(top)) = get(s, "top") {
            let top = Some(top.clone());
            if !got.contains_key(&top) && !tops.contains(&top) {
                tops.push(top);
            }
        }
    }
    got.extend(read_many(&mut cache, &tops, today));
    got
}

#[cfg(feature = "testing")]
pub fn clear_cache() {
    CACHE.lock().unwrap_or_else(|e| e.into_inner()).clear();
    CHECKED.lock().unwrap_or_else(|e| e.into_inner()).clear();
}

/// 바로 아래의 저장소. worktree 는 .git 이 파일이라 빠진다. 세면 같은 저장소를 두 번 센다.
pub fn repos_under(root: &str) -> Vec<String> {
    let root: PathBuf = Path::new(root).components().collect();
    let Ok(dir) = std::fs::read_dir(&root) else { return Vec::new() };
    let mut out: Vec<String> = dir
        .flatten()
        .map(|f| root.join(f.file_name()))
        .filter(|p| p.join(".git").is_dir())
        .map(|p| p.to_string_lossy().into_owned())
        .collect();
    out.sort();
    out
}

/// 저장소 하나의 재료: 작업판 일 수, 손볼 것(막힘·검토·만료), 마지막 변경, 이 맥의 폴더 검사.
struct Repo<'a> {
    open: i64,
    attn: i64,
    last: String,
    dir: Option<&'a Value>,
}

/// 저장소 목록은 작업판 일의 `props.repo` 와 이 맥에서 찾은 저장소 폴더(원격이 owner/name)를 합친 것이다.
fn repos<'a>(overview: &Value, scans: &'a Scans) -> R<IndexMap<String, Repo<'a>>> {
    let mut out: IndexMap<String, Repo<'a>> = IndexMap::new();
    let blank = || Repo { open: 0, attn: 0, last: String::new(), dir: None };
    if truthy(overview) {
        for t in items(at(overview, "tasks")?)? {
            if let Value::Str(r) = get(at(t, "props")?, "repo")?
                && !r.is_empty()
            {
                let e = out.entry(r.to_lowercase()).or_insert_with(blank);
                e.open += 1;
                if ["blocked", "review", "expired"].iter().any(|k| is(get(t, "stage").unwrap_or(&Value::Null), k)) {
                    e.attn += 1;
                }
            }
        }
        for l in items(get(overview, "logs")?).unwrap_or(&[]) {
            if let (Value::Str(r), Value::Str(at_)) = (get(l, "repo")?, get(l, "at")?)
                && let Some(e) = out.get_mut(&r.to_lowercase())
                && at_.as_str() > e.last.as_str()
            {
                e.last = at_.clone();
            }
        }
    }
    for s in scans.values() {
        if is(at(s, "state")?, "ok")
            && truthy(get(s, "whole")?)
            && let Value::Str(r) = get(s, "repo")?
        {
            let e = out.entry(r.to_lowercase()).or_insert_with(blank);
            if e.dir.is_none() {
                e.dir = Some(s);
                if let Value::Str(day) = get(s, "last")?
                    && day.as_str() > e.last.as_str()
                {
                    e.last = day.clone();
                }
            }
        }
    }
    Ok(out)
}

/// 개발 화면의 저장소 고르기 카드. 마지막 변경이 늦은 저장소부터(같으면 남은 일이 많은 쪽, 그다음 이름).
pub fn repo_cards(overview: &Value, scans: &Scans) -> R<Vec<Value>> {
    let mut list: Vec<(String, Repo)> = repos(overview, scans)?.into_iter().collect();
    list.sort_by(|a, b| b.1.last.cmp(&a.1.last).then_with(|| b.1.open.cmp(&a.1.open)).then_with(|| a.0.cmp(&b.0)));
    list.into_iter()
        .map(|(r, x)| {
            let name = r.rsplit('/').next().unwrap_or(&r).to_owned();
            Ok(Value::dict([
                ("repo", Value::Str(r.clone())),
                ("name", Value::Str(name)),
                ("open", Value::int(x.open.into())),
                ("attn", Value::int(x.attn.into())),
                ("last", if x.last.is_empty() { Value::Null } else { Value::Str(x.last) }),
                ("total", x.dir.map_or(Ok(Value::Null), |s| get(s, "total").cloned())?),
            ]))
        })
        .collect()
}

/// 개발 보드(/dev?repo=)의 자료. `pick` 이 목록에 없으면(모양이 틀렸거나 모르는 저장소) 고르기 화면 주소를 `Err` 로 준다.
/// 보드 재료(`board`)는 부르는 쪽이 API 에서 읽어 넣는다.
pub fn board_data(overview: &Value, scans: &Scans, work: &Value, pick: &str, today: Date) -> R<Result<Value, String>> {
    let all = repos(overview, scans)?;
    let repo = pick.to_lowercase();
    let Some(me) = all.get(&repo) else { return Ok(Err("/dev".to_owned())) };
    let mut git = Value::Null;
    let mut merged = Vec::new();
    if let Some(s) = me.dir {
        git = Value::dict([
            ("total", get(s, "total")?.clone()),
            ("docs_behind", get(s, "docs_behind")?.clone()),
            ("docs_check", get(s, "docs_check")?.clone()),
        ]);
        // 커밋 제목은 남이 쓴 글이라 글자 방향을 뒤집는 표시를 지운다
        merged = road_past(s_of(at(s, "path")?)?, today)
            .0
            .into_iter()
            .map(|p| {
                Ok(Value::dict([
                    ("title", Value::Str(crate::v::no_bidi(s_of(at(&p, "title")?)?))),
                    ("day", at(&p, "day")?.clone()),
                    ("t", at(&p, "t")?.clone()),
                ]))
            })
            .collect::<R<Vec<_>>>()?;
    }
    let mut elsewhere: IndexMap<String, i64> = IndexMap::new();
    if truthy(work) {
        for t in items(at(work, "check")?)? {
            let r = match get(t, "props")? {
                Value::Dict(_) => get(at(t, "props")?, "repo")?.clone(),
                _ => Value::Null,
            };
            if let Value::Str(r) = r
                && !r.is_empty()
                && r.to_lowercase() != repo
            {
                *elsewhere.entry(r.to_lowercase()).or_insert(0) += 1;
            }
        }
    }
    let mut elsewhere: Vec<(String, i64)> = elsewhere.into_iter().collect();
    elsewhere.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    Ok(Ok(Value::dict([
        ("repo", Value::Str(repo)),
        ("git", git),
        ("merged", Value::List(merged)),
        (
            "check_elsewhere",
            Value::List(elsewhere.into_iter().map(|(r, n)| Value::dict([("repo", Value::Str(r)), ("n", Value::int(n.into()))])).collect()),
        ),
        ("board", Value::Null),
    ])))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn months() {
        assert_eq!(last_months(Date::of("2027-01-05").unwrap()), ["2026-11", "2026-12", "2027-01"]);
    }

    #[test]
    fn resolve_keeps_missing_tail() {
        assert_eq!(resolve(Path::new("/없는/곳/../둘")), PathBuf::from("/없는/둘"));
    }
}
