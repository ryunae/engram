//! `bin/engram-prune`. 암호화 백업 보관 정리. 기본은 dry-run 이고 `--apply` 일 때만 지운다.
//! 보관 규칙은 아래 `KEEP_*` 상수다. 로그 줄, 상태 파일, 종료 코드의 모양은 바꾸지 않는다.

use std::cmp::Ordering;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};

use engram_cli::args::{Arg, Ns, Parser};
use engram_core::json::{self, Value};
use engram_core::py;
use engram_ops::{PyErr, Wall, days_from_civil, int_value, is_digit, now_micros, out, pure_path, realpath, strptime};
use indexmap::IndexMap;
use sha2::{Digest, Sha256};

const KEEP_HOURLY: usize = 48;
const KEEP_DAILY: usize = 14;
const LIMIT_PAIRS: usize = 6;
const RESTORE_MAX_HOURS: f64 = 36.0;
const LOG_KEEP_SECS: u64 = 14 * 86400;
const LOG_TOP: u64 = 8 * 1024 * 1024;
const AGE_HEADER: &[u8] = b"age-encryption.org/v1\n";
const RECENT_DAYS: i64 = 60;
const SANITY_DAYS: i64 = 14;
const SANITY_MIN: usize = 7;
const NEXT_MONTH_FIRST_DAYS: i64 = 3;
/// 이 차례로 바꾸고 지운다. dump 가 맨 끝이라 끊겨도 dump 없는 세트가 안 생긴다.
const KINDS: [(&str, &str, &str); 5] = [
    ("manifest.json", "knowledge", "manifest.json"),
    ("conf", "conf", "tar"),
    ("globals", "globals", "sql"),
    ("docs", "docs", "tar"),
    ("dump", "knowledge", "dump"),
];

/// 큰 정수도 값 순서로 비교한다. 앞의 0 이 없는 ASCII 십진 글자다.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct Num(String);

impl Ord for Num {
    fn cmp(&self, o: &Num) -> Ordering {
        self.0.len().cmp(&o.0.len()).then_with(|| self.0.cmp(&o.0))
    }
}

impl PartialOrd for Num {
    fn partial_cmp(&self, o: &Num) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}

/// `(날짜, 시각, n)`. 글자는 이름에 적힌 그대로다.
type Key = (String, String, Num);
type Kinds = IndexMap<String, String>;

enum Fail {
    Guard(String),
    Refuse(String),
    Unhealthy(&'static str, String),
    Py(PyErr),
}

impl From<PyErr> for Fail {
    fn from(e: PyErr) -> Fail {
        Fail::Py(e)
    }
}

type R<T> = Result<T, Fail>;

fn os(path: &Path) -> impl Fn(io::Error) -> Fail + '_ {
    move |e| Fail::Py(PyErr::os(&e, path))
}

fn chars(s: &str) -> Vec<char> {
    s.chars().collect()
}

/// `s[a:b]` 를 코드포인트로.
fn cut(s: &str, a: usize, b: usize) -> String {
    s.chars().skip(a).take(b.saturating_sub(a)).collect()
}

/// 정규식 `^…$` 의 끝. `$` 는 끝의 줄바꿈 하나 앞에서도 맞는다.
fn body(name: &str) -> &str {
    name.strip_suffix('\n').unwrap_or(name)
}

/// `\d{n}` 다음 글자 자리. 맞지 않으면 None.
fn digits_at(c: &[char], at: usize, n: usize) -> Option<usize> {
    (c.get(at..at + n)?.iter().all(|x| is_digit(*x))).then_some(at + n)
}

/// `NAME`: `^knowledge-(\d{8})-(\d{4})(?:-([2-9]|[1-9]\d+))?\.(dump|manifest\.json)\.age$`.
fn name_match(name: &str) -> Option<(String, String, Option<String>, &'static str)> {
    let c = chars(body(name).strip_prefix("knowledge-")?);
    let a = digits_at(&c, 0, 8)?;
    (c.get(a) == Some(&'-')).then_some(())?;
    let b = digits_at(&c, a + 1, 4)?;
    let d: String = c[..a].iter().collect();
    let hm: String = c[a + 1..b].iter().collect();
    let tail: String = c[b..].iter().collect();
    let mut n = None;
    let mut rest = tail.as_str();
    if let Some(after) = tail.strip_prefix('-') {
        let run: String = after.chars().take_while(|x| is_digit(*x)).collect();
        let first = run.chars().next();
        let ok = match run.chars().count() {
            1 => first.is_some_and(|x| ('2'..='9').contains(&x)),
            0 => false,
            _ => first.is_some_and(|x| ('1'..='9').contains(&x)),
        };
        if ok {
            rest = &after[run.len()..];
            n = Some(run);
        }
    }
    let kind = match rest {
        ".dump.age" => "dump",
        ".manifest.json.age" => "manifest.json",
        _ => return None,
    };
    Some((d, hm, n, kind))
}

fn parse_name(name: &str) -> Option<(Key, &'static str)> {
    let (d, hm, n, kind) = name_match(name)?;
    strptime(&format!("{d}{hm}"), "%Y%m%d%H%M")?;
    let n = match n {
        Some(s) => Num(int_value(&s)
            .map_or_else(|| s.chars().map(|c| char::from(b'0' + engram_core::decimal(c).unwrap_or(0) as u8)).collect(), |v| v.to_string())),
        None => Num("1".to_owned()),
    };
    Some(((d, hm, n), kind))
}

fn stem(k: &Key) -> String {
    let (d, hm, n) = k;
    format!("knowledge-{d}-{hm}") + &if n.0 != "1" { format!("-{}", n.0) } else { String::new() }
}

/// `p` 가 `folder` 바로 아래 일반 파일(링크 아님)인지. 아니면 Guard.
fn inside(folder: &Path, p: &Path) -> R<PathBuf> {
    let st = fs::symlink_metadata(p).map_err(os(p))?;
    if st.file_type().is_symlink() || !st.file_type().is_file() {
        return Err(Fail::Guard(format!("일반 파일 아님 {}", name_of(p))));
    }
    let rp = realpath(&p.to_string_lossy())?;
    if rp.parent() != Some(folder) {
        return Err(Fail::Guard(format!("{} 밖 경로 {}", name_of(folder), p.display())));
    }
    Ok(rp)
}

fn name_of(p: &Path) -> String {
    p.file_name().map_or(String::new(), |n| n.to_string_lossy().into_owned())
}

/// `sorted(os.scandir(dir), key=name)`. `(이름, 링크 아닌 일반 파일인지)`.
fn entries(dir: &Path) -> R<Vec<(String, bool)>> {
    let mut out = Vec::new();
    for e in fs::read_dir(dir).map_err(os(dir))? {
        let e = e.map_err(os(dir))?;
        let file = e.file_type().is_ok_and(|t| t.is_file());
        out.push((e.file_name().to_string_lossy().into_owned(), file));
    }
    out.sort();
    Ok(out)
}

struct Scan {
    full: IndexMap<Key, IndexMap<&'static str, PathBuf>>,
    orphans: Vec<(Key, &'static str)>,
    untouched: Vec<String>,
    /// 최신 `KEEP_DAILY` 개 밖의 하루치 `conf-*`·`globals-*`·`docs-*` 암호화 파일. `(이름, 경로)`, 오래된 순.
    old_daily: Vec<(String, PathBuf)>,
}

fn scan(backups: &Path) -> R<Scan> {
    let mut pairs: IndexMap<Key, IndexMap<&'static str, PathBuf>> = IndexMap::new();
    let mut untouched = Vec::new();
    // 하루 한 번 만드는 conf·globals·docs 는 쌍이 아니라서 따로 센다. 파일 수로 세므로 백업이 멈춰도 지우지 않는다.
    let mut daily: IndexMap<&'static str, Vec<(String, String)>> = IndexMap::new();
    for (name, file) in entries(backups)? {
        let parsed = parse_name(&name);
        let Some((key, kind)) = parsed.filter(|_| file) else {
            match daily_match(&name).filter(|(_, d, _)| file && strptime(d, "%Y%m%d").is_some()) {
                Some((prefix, d, _)) => daily.entry(prefix).or_default().push((d, name)),
                None => untouched.push(name),
            }
            continue;
        };
        pairs.entry(key).or_default().insert(kind, backups.join(&name));
    }
    let mut old_daily = Vec::new();
    for (_, mut v) in daily {
        v.sort();
        let cut_at = v.len().saturating_sub(KEEP_DAILY);
        for (i, (_, name)) in v.into_iter().enumerate() {
            if i < cut_at {
                old_daily.push((name.clone(), backups.join(&name)));
            } else {
                untouched.push(name);
            }
        }
    }
    old_daily.sort();
    let (mut full, mut orphans) = (IndexMap::new(), Vec::new());
    for (key, kinds) in pairs {
        if kinds.len() == 2 {
            full.insert(key, kinds);
        } else {
            orphans.push((key, if kinds.contains_key("dump") { "dump만" } else { "manifest만" }));
        }
    }
    Ok(Scan { full, orphans, untouched, old_daily })
}

/// `(시간별, 하루 대표, 지울 것)`. 하루 대표는 그날 첫 쌍이다. 그날 첫 덤프는 그림까지 다 뜨고(engram-dump.sh a0) Drive 사본과 같다.
fn plan(full: &IndexMap<Key, IndexMap<&'static str, PathBuf>>) -> (Vec<Key>, Vec<Key>, Vec<Key>) {
    let mut keys: Vec<Key> = full.keys().cloned().collect();
    keys.sort_by(|a, b| b.cmp(a));
    let hourly: Vec<Key> = keys.iter().take(KEEP_HOURLY).cloned().collect();
    let older: Vec<Key> = keys.iter().skip(KEEP_HOURLY).cloned().collect();
    let mut reps: IndexMap<String, Key> = IndexMap::new();
    for k in older.iter().rev() {
        reps.entry(k.0.clone()).or_insert_with(|| k.clone());
    }
    let mut days: Vec<&String> = reps.keys().collect();
    days.sort_by(|a, b| b.cmp(a));
    let mut daily: Vec<Key> = days.into_iter().take(KEEP_DAILY).filter_map(|d| reps.get(d).cloned()).collect();
    let mut delete: Vec<Key> = older.into_iter().filter(|k| !daily.contains(k)).collect();
    delete.sort();
    daily.sort_by(|a, b| b.cmp(a));
    (hourly, daily, delete)
}

fn sha256(p: &Path) -> R<String> {
    let mut f = File::open(p).map_err(os(p))?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = f.read(&mut buf).map_err(os(p))?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// `json.loads(path.read_text())`. 못 읽거나 JSON 이 아니면 None.
fn read_json(p: &Path) -> Option<Value> {
    let text = String::from_utf8(fs::read(p).ok()?).ok()?;
    json::loads(&text).ok()
}

fn type_name(v: &Value) -> &'static str {
    match v {
        Value::Null => "NoneType",
        Value::Bool(_) => "bool",
        Value::Int(_) => "int",
        Value::Float(_) => "float",
        Value::Str(_) => "str",
        Value::List(_) => "list",
        Value::Dict(_) => "dict",
    }
}

/// `d.get(k)`. 사전이 아니면 AttributeError.
fn get<'a>(d: &'a Value, k: &str) -> R<Option<&'a Value>> {
    match d {
        Value::Dict(m) => Ok(m.get(k)),
        v => Err(Fail::Py(PyErr::new("AttributeError", format!("'{}' object has no attribute 'get'", type_name(v))))),
    }
}

/// `v == n` (정수). `1.0 == 1`, `True == 1` 이다.
fn equals_int(v: Option<&Value>, n: u64) -> bool {
    match v {
        Some(Value::Int(s)) => *s == n.to_string(),
        Some(Value::Float(f)) => *f == n as f64,
        Some(Value::Bool(b)) => u64::from(*b) == n,
        _ => false,
    }
}

fn is_str(v: Option<&Value>, s: &str) -> bool {
    matches!(v, Some(Value::Str(x)) if x == s)
}

fn digits2(s: &str, at: usize) -> Option<u32> {
    let t = s.get(at..at + 2)?;
    t.bytes().all(|b| b.is_ascii_digit()).then(|| t.parse().ok())?
}

/// `datetime.fromisoformat` 의 좁은 판. `YYYY-MM-DD[?HH:MM:SS[.f]][Z|±HH:MM[:SS]]`.
/// 이보다 넓은 글은 못 읽음으로 본다. 그러면 지우지 않는 쪽으로 간다.
/// `(UTC 마이크로초, 시간대 있음)`.
fn fromisoformat(s: &str) -> Option<(i64, bool)> {
    let c = chars(s);
    let date: String = c.get(..10)?.iter().collect();
    if !date.is_ascii() || date.as_bytes()[4] != b'-' || date.as_bytes()[7] != b'-' {
        return None;
    }
    let y: i64 = date.get(..4)?.parse().ok().filter(|_| date[..4].bytes().all(|b| b.is_ascii_digit()))?;
    let (mo, d) = (digits2(&date, 5)?, digits2(&date, 8)?);
    if !(1..=9999).contains(&y) || !(1..=12).contains(&mo) || d < 1 || d > engram_ops::month_days(y, mo) {
        return None;
    }
    let mut micros = days_from_civil(y, i64::from(mo), i64::from(d)) * 86_400_000_000;
    if c.len() == 10 {
        return Some((micros, false));
    }
    let rest: String = c[11..].iter().collect();
    let (h, mi, sec) = (digits2(&rest, 0)?, digits2(&rest, 3)?, digits2(&rest, 6)?);
    if rest.as_bytes().get(2) != Some(&b':') || rest.as_bytes().get(5) != Some(&b':') || h > 23 || mi > 59 || sec > 59 {
        return None;
    }
    micros += i64::from(h * 3600 + mi * 60 + sec) * 1_000_000;
    let mut tail = &rest[8..];
    if let Some(f) = tail.strip_prefix(['.', ',']) {
        let n = f.bytes().take_while(u8::is_ascii_digit).count();
        if !(1..=6).contains(&n) {
            return None;
        }
        micros += format!("{:0<6}", &f[..n]).parse::<i64>().ok()?;
        tail = &f[n..];
    }
    if tail.is_empty() {
        return Some((micros, false));
    }
    if tail == "Z" {
        return Some((micros, true));
    }
    let sign = match tail.as_bytes()[0] {
        b'+' => 1,
        b'-' => -1,
        _ => return None,
    };
    let z = &tail[1..];
    let (oh, om) = (digits2(z, 0)?, digits2(z, 3)?);
    let os = match z.len() {
        5 => 0,
        8 if z.as_bytes()[5] == b':' => digits2(z, 6)?,
        _ => return None,
    };
    if z.as_bytes()[2] != b':' || oh > 23 || om > 59 || os > 59 {
        return None;
    }
    Some((micros - sign * i64::from(oh * 3600 + om * 60 + os) * 1_000_000, true))
}

/// `l.split(" key=", 1)[1].split()[0]`. 빈 칸이면 IndexError.
fn alert_key(line: &str) -> R<String> {
    let tail = line.split_once(" key=").map_or("", |x| x.1);
    py::split(tail).first().map(|s| (*s).to_owned()).ok_or_else(|| Fail::Py(PyErr::new("IndexError", "list index out of range")))
}

/// 마지막 기록 줄들. `\n` 으로만 나누고 끝 `\r` 하나를 뗀다.
fn key_lines(raw: &[u8]) -> Vec<String> {
    String::from_utf8_lossy(raw).split('\n').map(|l| l.strip_suffix('\r').unwrap_or(l).to_owned()).filter(|l| l.contains(" key=")).collect()
}

fn health(backups: &Path, state_dir: &str, dump_log: &str, full: &IndexMap<Key, IndexMap<&'static str, PathBuf>>) -> R<Key> {
    let bad = |item: &'static str, msg: &str| Err(Fail::Unhealthy(item, msg.to_owned()));
    if backups.join(".engram-dump.lock").exists() {
        return bad("lock", "engram-dump 가 도는 중(.engram-dump.lock 있음)");
    }
    let Some(newest) = full.keys().max().cloned() else { return bad("pairs", "knowledge 쌍이 하나도 없음") };
    let (dump, man) = (&full[&newest]["dump"], &full[&newest]["manifest.json"]);
    let dump_name = name_of(dump);
    // a
    let Ok(raw) = fs::read(Path::new(dump_log)) else { return bad("a", "a) engram-dump.log 를 못 읽음") };
    let lines: Vec<String> = String::from_utf8_lossy(&raw)
        .split('\n')
        .map(|l| l.strip_suffix('\r').unwrap_or(l).to_owned())
        .filter(|l| l.contains(" db=knowledge "))
        .collect();
    let Some(start) = lines.iter().rposition(|l| py::strip_end(l).ends_with(" START")) else {
        return bad("a", "a) engram-dump.log 에 START 가 없음");
    };
    let block = &lines[start..];
    if block.iter().any(|l| l.contains("FAIL") && !l.contains(" DRIVE PRUNE ")) {
        return bad("a", "a) engram-dump 마지막 실행에 FAIL 있음");
    }
    let ok = format!(" OK dump={dump_name} ");
    if !block.iter().any(|l| format!("{l} ").contains(&ok)) {
        return bad("a", "a) engram-dump 마지막 실행 결과가 최신 쌍 OK 가 아님");
    }
    // b
    let Some(st) = read_json(&Path::new(state_dir).join("last-dump-knowledge.json")) else {
        return bad("b", "b) last-dump-knowledge.json 을 못 읽음");
    };
    if !is_str(get(&st, "dump_file")?, &dump_name) {
        return bad("b", "b) last-dump 의 dump_file 이 최신 쌍과 다름");
    }
    let size = fs::metadata(dump).map_err(os(dump))?.len();
    if !equals_int(get(&st, "dump_age_bytes")?, size) {
        return bad("b", "b) 최신 쌍 크기가 last-dump 와 다름");
    }
    if !is_str(get(&st, "dump_age_sha256")?, &sha256(dump)?) {
        return bad("b", "b) 최신 쌍 SHA256 이 last-dump 와 다름");
    }
    // c
    for p in [dump, man] {
        let mut head = Vec::new();
        File::open(p).map_err(os(p))?.take(AGE_HEADER.len() as u64).read_to_end(&mut head).map_err(os(p))?;
        if head != AGE_HEADER {
            return bad("c", &format!("c) age 머리글 이상 {}", name_of(p)));
        }
    }
    // d
    let Some(rc) = read_json(&Path::new(state_dir).join("last-restore-check.json")) else {
        return bad("d", "d) last-restore-check.json 을 못 읽음");
    };
    if get(&rc, "ok")? != Some(&Value::Bool(true)) {
        return bad("d", "d) 마지막 복원 점검이 ok 아님");
    }
    let Some((at, aware)) = (match get(&rc, "finished_at_kst")? {
        Some(Value::Str(s)) => fromisoformat(s),
        _ => None,
    }) else {
        return bad("d", "d) 복원 점검 시각을 못 읽음");
    };
    if !aware {
        return Err(Fail::Py(PyErr::new("TypeError", "can't subtract offset-naive and offset-aware datetimes")));
    }
    let age_h = (now_micros() - at) as f64 / 1e6 / 3600.0;
    if !(-0.1..=RESTORE_MAX_HOURS).contains(&age_h) {
        return bad("d", &format!("d) 복원 점검이 {}시간보다 오래됨({age_h:.0}시간)", RESTORE_MAX_HOURS as i64));
    }
    Ok(newest)
}

fn append_600(path: &Path, text: &str) -> R<()> {
    let mut f = OpenOptions::new().append(true).create(true).mode(0o600).open(path).map_err(os(path))?;
    f.write_all(text.as_bytes()).map_err(os(path))
}

/// PRUNE-ALERT 에 한 줄. 마지막 기록과 같은 사유(key)면 다시 안 쓴다.
fn write_alert(state: &Path, ts: &str, key: &str, item: &str, msg: &str) -> R<bool> {
    let p = state.join("PRUNE-ALERT");
    if p.exists() {
        let raw = fs::read(&p).map_err(os(&p))?;
        if let Some(last) = key_lines(&raw).last()
            && alert_key(last)? == key
        {
            return Ok(false);
        }
    }
    append_600(&p, &format!("{ts} KST key={key} 항목={item} 사유={msg}\n"))?;
    Ok(true)
}

fn lexists(p: &Path) -> bool {
    fs::symlink_metadata(p).is_ok()
}

/// 잡으면 참, 다른 실행이 잡고 있으면 거짓.
fn try_lock(f: &File) -> R<bool> {
    // SAFETY: f 가 살아 있는 동안의 파일 번호다
    if unsafe { libc::flock(f.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } == 0 {
        return Ok(true);
    }
    let e = io::Error::last_os_error();
    if e.kind() == io::ErrorKind::WouldBlock { Ok(false) } else { Err(Fail::Py(PyErr::os_paths(&e, None, None))) }
}

// ---- Drive ----

fn kind_order(kind: &str) -> usize {
    KINDS.iter().position(|k| k.0 == kind).unwrap_or(KINDS.len())
}

fn monthend_name(ym: &str, kind: &str) -> String {
    let (_, prefix, ext) = KINDS[kind_order(kind).min(KINDS.len() - 1)];
    format!("{prefix}-{ym}-monthend.{ext}.age")
}

/// `KIND_OF[(앞, 확장자)]`.
fn kind_of(prefix: &str, ext: &str) -> Option<&'static str> {
    KINDS.iter().find(|k| k.1 == prefix && k.2 == ext).map(|k| k.0)
}

/// `(today - strptime(d, "%Y%m%d").date()).days`.
fn days_old(d: &str, today: i64) -> i64 {
    strptime(d, "%Y%m%d").map_or(0, |(y, m, dd, ..)| today - days_from_civil(y, i64::from(m), i64::from(dd)))
}

fn month_of(ym: &str) -> (i64, i64) {
    (int_value(&cut(ym, 0, 4)).unwrap_or(0), int_value(&cut(ym, 4, usize::MAX)).unwrap_or(0))
}

fn next_month(ym: &str) -> String {
    let (y, m) = month_of(ym);
    format!("{}{:02}", y + m.div_euclid(12), m.rem_euclid(12) + 1)
}

fn prev_month(ym: &str) -> String {
    let (y, m) = month_of(ym);
    format!("{}{:02}", y - i64::from(m == 1), (m - 2).rem_euclid(12) + 1)
}

fn day_of(d: &str) -> i64 {
    int_value(&cut(d, 6, usize::MAX)).unwrap_or(0)
}

#[derive(Default)]
struct Set {
    stems: IndexMap<Key, Kinds>,
    daily: IndexMap<&'static str, String>,
}

struct DriveScan {
    sets: IndexMap<String, Set>,
    monthend: IndexMap<String, IndexMap<&'static str, String>>,
    untouched: Vec<String>,
    bad: Vec<String>,
}

/// `^(conf|globals|docs)-(\d{8})\.(tar|sql)\.age$` → `(앞, 날짜, 확장자)`.
fn daily_match(name: &str) -> Option<(&'static str, String, &'static str)> {
    let s = body(name);
    let (prefix, rest) = match s.split_once('-')? {
        ("conf", r) => ("conf", r),
        ("globals", r) => ("globals", r),
        ("docs", r) => ("docs", r),
        _ => return None,
    };
    let c = chars(rest);
    let end = digits_at(&c, 0, 8)?;
    let ext = match c[end..].iter().collect::<String>().as_str() {
        ".tar.age" => "tar",
        ".sql.age" => "sql",
        _ => return None,
    };
    Some((prefix, c[..end].iter().collect(), ext))
}

/// `^(knowledge|conf|globals|docs)-(\d{6})-monthend\.(dump|manifest\.json|tar|sql)\.age$`.
fn monthend_match(name: &str) -> Option<(&'static str, String, &'static str)> {
    let s = body(name);
    let (prefix, rest) = match s.split_once('-')? {
        ("knowledge", r) => ("knowledge", r),
        ("conf", r) => ("conf", r),
        ("globals", r) => ("globals", r),
        ("docs", r) => ("docs", r),
        _ => return None,
    };
    let c = chars(rest);
    let end = digits_at(&c, 0, 6)?;
    let ext = match c[end..].iter().collect::<String>().as_str() {
        "-monthend.dump.age" => "dump",
        "-monthend.manifest.json.age" => "manifest.json",
        "-monthend.tar.age" => "tar",
        "-monthend.sql.age" => "sql",
        _ => return None,
    };
    Some((prefix, c[..end].iter().collect(), ext))
}

fn drive_scan(drive: &Path) -> R<DriveScan> {
    let mut sc = DriveScan { sets: IndexMap::new(), monthend: IndexMap::new(), untouched: Vec::new(), bad: Vec::new() };
    for (n, file) in entries(drive)? {
        if !file {
            sc.untouched.push(n);
        } else if name_match(&n).is_some() {
            match parse_name(&n) {
                None => sc.bad.push(n),
                Some((key, kind)) => {
                    sc.sets.entry(key.0.clone()).or_default().stems.entry(key).or_default().insert(kind.to_owned(), n);
                }
            }
        } else if let Some((prefix, d, _)) = daily_match(&n).filter(|m| kind_of(m.0, m.2).is_some()) {
            if strptime(&d, "%Y%m%d").is_some() {
                sc.sets.entry(d).or_default().daily.insert(prefix, n);
            } else {
                sc.bad.push(n);
            }
        } else if let Some((prefix, ym, ext)) = monthend_match(&n).filter(|m| kind_of(m.0, m.2).is_some()) {
            if strptime(&ym, "%Y%m").is_some() {
                let kind = kind_of(prefix, ext).unwrap_or("dump");
                sc.monthend.entry(ym).or_default().insert(kind, n);
            } else {
                sc.bad.push(n);
            }
        } else {
            sc.untouched.push(n);
        }
    }
    Ok(sc)
}

struct DrivePlan {
    renames: Vec<(String, String, String)>,
    deletes: Vec<(String, String)>,
    new: IndexMap<String, (String, Key)>,
}

fn drive_plan(sc: &DriveScan, today: i64) -> R<DrivePlan> {
    let sets = &sc.sets;
    for (d, s) in sets {
        for (key, kinds) in &s.stems {
            if !kinds.contains_key("dump") {
                return Err(Fail::Refuse(format!("knowledge dump 없는 쌍 {}", stem(key))));
            }
        }
        if s.stems.is_empty() {
            return Err(Fail::Refuse(format!("knowledge dump 없는 세트 {d}")));
        }
    }
    let recent = sets.keys().filter(|d| (0..SANITY_DAYS).contains(&days_old(d, today))).count();
    if recent < SANITY_MIN {
        return Err(Fail::Refuse(format!("최근 {SANITY_DAYS}일 안 세트가 {recent}개(최소 {SANITY_MIN}개)")));
    }
    let mut claims: IndexMap<String, (String, Key)> = IndexMap::new();
    let mut months: Vec<String> = sets.keys().map(|d| cut(d, 0, 6)).collect();
    months.extend(sets.keys().filter(|d| day_of(d) <= NEXT_MONTH_FIRST_DAYS).map(|d| prev_month(&cut(d, 0, 6))));
    months.sort();
    months.dedup();
    for ym in &months {
        if sc.monthend.get(ym).is_some_and(|k| k.contains_key("dump")) {
            continue;
        }
        let next = next_month(ym);
        let mut first: Vec<&String> = sets.keys().filter(|d| cut(d, 0, 6) == next && day_of(d) <= NEXT_MONTH_FIRST_DAYS).collect();
        first.sort();
        if let Some(d) = first.first() {
            if let Some(key) = sets[*d].stems.keys().min() {
                claims.insert((*d).clone(), (ym.clone(), key.clone()));
            }
            continue;
        }
        let mut within: Vec<&String> = sets.keys().filter(|d| cut(d, 0, 6) == *ym && !claims.contains_key(*d)).collect();
        within.sort();
        if let Some(d) = within.last()
            && let Some(key) = sets[*d].stems.keys().max()
        {
            claims.insert((*d).clone(), (ym.clone(), key.clone()));
        }
    }
    let new: IndexMap<String, (String, Key)> = claims
        .iter()
        .filter(|(d, _)| days_old(d, today) >= RECENT_DAYS)
        .map(|(d, (ym, key))| (ym.clone(), (d.clone(), key.clone())))
        .collect();
    for (ym, kinds) in &sc.monthend {
        if !kinds.contains_key("dump") && !new.contains_key(ym) {
            return Err(Fail::Refuse(format!("dump 없이 일부만 있는 월말본 {ym}, 이어서 바꿀 세트 없음")));
        }
    }
    let (mut renames, mut deletes) = (Vec::new(), Vec::new());
    let mut days: Vec<&String> = sets.keys().collect();
    days.sort();
    for d in days {
        if days_old(d, today) < RECENT_DAYS {
            continue;
        }
        let s = &sets[d];
        let mut daily: Vec<(String, String)> =
            ["conf", "globals", "docs"].iter().filter_map(|k| s.daily.get(k).map(|n| ((*k).to_owned(), n.clone()))).collect();
        let keep = claims.get(d);
        if let Some((ym, key)) = keep {
            let mut moved: IndexMap<String, String> = daily.drain(..).collect();
            for (k, n) in &s.stems[key] {
                moved.insert(k.clone(), n.clone());
            }
            let mut moved: Vec<(String, String)> = moved.into_iter().collect();
            moved.sort_by_key(|(k, _)| kind_order(k));
            for (kind, n) in moved {
                let dst = monthend_name(ym, &kind);
                if sc.monthend.get(ym).is_some_and(|m| m.contains_key(kind.as_str())) {
                    return Err(Fail::Refuse(format!("{dst} 가 이미 있어 {n} 을 못 옮김")));
                }
                renames.push((d.clone(), n, dst));
            }
        }
        let mut rest: Vec<(String, String)> = Vec::new();
        for (key, kinds) in &s.stems {
            if keep.is_some_and(|(_, k)| k == key) {
                continue;
            }
            rest.extend(kinds.iter().map(|(k, n)| (k.clone(), n.clone())));
        }
        rest.extend(daily);
        rest.sort_by_key(|(k, _)| kind_order(k));
        deletes.extend(rest.into_iter().map(|(_, n)| (d.clone(), n)));
    }
    Ok(DrivePlan { renames, deletes, new })
}

fn drive_main(a: &Ns) -> i32 {
    let say = |msg: &str| out(&format!("DRIVE PRUNE {msg}"));
    let run = || -> R<()> {
        let real = Wall::now();
        let today_arg = a.str("today");
        let (today, today_text) = match today_arg {
            None => (real.day_number(), real.ymd()),
            Some(t) => match strptime(t, "%Y%m%d") {
                Some((y, m, d, ..)) => (days_from_civil(y, i64::from(m), i64::from(d)), format!("{y:04}{m:02}{d:02}")),
                None => return Err(Fail::Refuse(format!("--today {t} 를 못 읽음"))),
            },
        };
        if today > real.day_number() {
            return Err(Fail::Refuse(format!("--today {} 가 오늘(KST {})보다 뒤", today_arg.unwrap_or(""), real.ymd())));
        }
        let given = a.str("drive").unwrap_or("");
        let drive = realpath(&pure_path(given))?;
        if !drive.is_dir() {
            return Err(Fail::Guard(format!("폴더 아님 {given}")));
        }
        let sc = drive_scan(&drive)?;
        for n in &sc.untouched {
            say(&format!("UNTOUCHED {n}"));
        }
        if !sc.bad.is_empty() {
            return Err(Fail::Refuse(format!("날짜를 못 읽는 이름 {}", sc.bad.join(" "))));
        }
        let p = drive_plan(&sc, today)?;
        let newest = sc.sets.keys().max().cloned().unwrap_or_default();
        for d in p.renames.iter().map(|r| &r.0).chain(p.deletes.iter().map(|r| &r.0)) {
            if *d == newest || days_old(d, today) < RECENT_DAYS {
                return Err(Fail::Guard(format!("{RECENT_DAYS}일 안 또는 최신 세트를 건드리려 함 {d}")));
            }
        }
        let taken: Vec<&str> = p.renames.iter().map(|r| r.2.as_str()).filter(|dst| lexists(&drive.join(dst))).collect();
        if !taken.is_empty() {
            return Err(Fail::Refuse(format!("월말본 새 이름 자리에 이미 있음 {}", taken.join(" "))));
        }
        let kept = sc.sets.keys().filter(|d| days_old(d, today) < RECENT_DAYS).count();
        let mut ends: Vec<&String> =
            sc.monthend.iter().filter(|(_, k)| k.contains_key("dump")).map(|(ym, _)| ym).chain(p.new.keys()).collect();
        ends.sort();
        ends.dedup();
        let mut delete_sets: Vec<&String> = p.deletes.iter().map(|r| &r.0).collect();
        delete_sets.sort();
        delete_sets.dedup();
        say(&format!(
            "PLAN mode={} today={today_text} sets={} keep_recent={kept} monthend={} rename_files={} delete_sets={} delete_files={} untouched={}",
            if a.on("apply") { "apply" } else { "dry-run" },
            sc.sets.len(),
            ends.len(),
            p.renames.len(),
            delete_sets.len(),
            p.deletes.len(),
            sc.untouched.len()
        ));
        let mut new: Vec<(&String, &(String, Key))> = p.new.iter().collect();
        new.sort();
        for (ym, (_, key)) in new {
            say(&format!("MONTHEND {ym} <- {}", stem(key)));
        }
        for (_, src, dst) in &p.renames {
            say(&format!("RENAME {src} -> {dst}"));
        }
        for (_, n) in &p.deletes {
            say(&format!("DELETE {n}"));
        }
        if !a.on("apply") {
            say(&format!("DRY-RUN rename_files={} delete_files={} — 바꾼 것 없음(--apply 일 때만 바꿈)", p.renames.len(), p.deletes.len()));
            return Ok(());
        }
        for (_, src, dst) in &p.renames {
            let from = inside(&drive, &drive.join(src))?;
            let to = drive.join(dst);
            if lexists(&to) {
                return Err(Fail::Guard(format!("{dst} 가 이미 있음")));
            }
            fs::rename(&from, &to).map_err(|e| Fail::Py(PyErr::os2(&e, &from, &to)))?;
        }
        for (_, n) in &p.deletes {
            let f = inside(&drive, &drive.join(n))?;
            fs::remove_file(&f).map_err(os(&f))?;
        }
        say(&format!("OK renamed={} deleted={}", p.renames.len(), p.deletes.len()));
        Ok(())
    };
    match run() {
        Ok(()) => 0,
        Err(Fail::Refuse(e)) => {
            say(&format!("REFUSE {e} — 아무것도 안 바꿈"));
            2
        }
        Err(Fail::Guard(e)) => {
            say(&format!("GUARD {e} — 즉시 멈춤"));
            3
        }
        Err(Fail::Py(e)) => {
            say(&format!("ERROR {e}"));
            1
        }
        Err(Fail::Unhealthy(_, e)) => {
            say(&format!("ERROR Unhealthy: {e}"));
            1
        }
    }
}

// ---- 로컬 ----

struct Run<'a> {
    a: &'a Ns,
    t0: Wall,
    ts: String,
    log_dir: PathBuf,
    state: PathBuf,
    buf: Vec<String>,
    tag: &'static str,
    quiet: bool,
}

impl Run<'_> {
    fn log(&mut self, msg: &str) {
        let line = format!("{} KST {}{msg}", Wall::now().second(), self.tag);
        out(&line);
        self.buf.push(line);
    }

    fn finish(&mut self, rc: i32, msg: &str) -> R<i32> {
        self.log(&format!("끝 rc={rc} {msg}"));
        if self.a.on("apply") {
            mark(&self.state, LAST_END, &format!("rc={rc}"));
        }
        if self.quiet {
            let last = self.buf.last().cloned().unwrap_or_default();
            append_600(&self.log_dir.join(format!("prune-{}.log", self.t0.ymd())), &format!("{last}\n"))?;
        } else {
            let all: String = self.buf.iter().map(|l| format!("{l}\n")).collect();
            append_600(&self.log_dir.join(format!("prune-{}-{}.log", self.t0.ymd(), self.t0.hm())), &all)?;
        }
        Ok(rc)
    }

    fn alert(&mut self, key: &str, item: &str, msg: &str) -> R<()> {
        if self.a.on("apply") && write_alert(&self.state, &self.ts, key, item, msg)? {
            self.log(&format!("알림 PRUNE-ALERT 기록 key={key}"));
        }
        Ok(())
    }

    /// 최근 `KEEP_DAILY` 개 밖의 하루치 conf·globals·docs 를 지운다. 첫 삭제 승인(prune-first-approved) 전에는 안 지우고 예정만 적는다.
    /// 한 번에 `LIMIT_PAIRS * 2` 개까지, 나머지는 다음 실행에서 이어서 지운다.
    fn prune_daily(&mut self, backups: &Path, old: &[(String, PathBuf)], approved: bool, state: &Path) -> R<()> {
        let real = self.a.on("apply") && approved;
        let (now_list, later) = old.split_at(old.len().min(LIMIT_PAIRS * 2));
        let mut done = Vec::new();
        for (name, path) in now_list {
            let f = inside(backups, path)?;
            if real {
                fs::remove_file(&f).map_err(os(&f))?;
                done.push(name.clone());
            }
            if self.a.on("apply") && !approved {
                self.log(&format!("[승인 대기] 삭제 예정 {name} 사유=하루치 최근 {KEEP_DAILY}개 밖"));
            } else {
                self.log(&format!("삭제 {name} 사유=하루치 최근 {KEEP_DAILY}개 밖"));
            }
        }
        for (name, _) in later {
            self.log(&format!("다음 실행으로 남김(한도) {name}"));
        }
        if !done.is_empty() {
            let mut text = format!("{} KST 지움 하루치 {}파일\n", self.ts, done.len());
            for n in &done {
                text += &format!("  {n}\n");
            }
            append_600(&state.join("PRUNE-NOTICE"), &text)?;
            self.log("PRUNE-NOTICE 기록");
        }
        Ok(())
    }

    /// `try:` 안쪽. 열린 잠금 파일은 끝날 때까지 쥔다.
    fn body(&mut self, lock: &mut Option<File>) -> R<i32> {
        let a = self.a;
        let raw = PathBuf::from(pure_path(a.str("backups_dir").unwrap_or("")));
        let link = fs::symlink_metadata(&raw).is_ok_and(|m| m.file_type().is_symlink());
        if link || !raw.is_dir() || raw.file_name().is_none_or(|n| n != "backups") {
            return Err(Fail::Guard("backups 디렉터리가 아님(이름이 backups 인 진짜 폴더만)".to_owned()));
        }
        let backups = realpath(&raw.to_string_lossy())?;
        let lock_path = self.log_dir.join(".engram-prune.lock");
        let f = File::create(&lock_path).map_err(os(&lock_path))?;
        if !try_lock(&f)? {
            return self.finish(1, "다른 engram-prune 가 도는 중");
        }
        *lock = Some(f);
        let state = self.state.clone();
        let approved = state.join("prune-first-approved").exists();
        let pending = state.join("PRUNE-PENDING");
        if a.on("apply") && approved && pending.exists() {
            let hd = state.join("handled");
            match fs::DirBuilder::new().mode(0o700).create(&hd) {
                Err(e) if !hd.is_dir() => return Err(Fail::Py(PyErr::os(&e, &hd))),
                _ => {}
            }
            let dst = hd.join(format!("PRUNE-PENDING-{}-{}", self.t0.ymd(), self.t0.hm()));
            fs::rename(&pending, &dst).map_err(|e| Fail::Py(PyErr::os2(&e, &pending, &dst)))?;
            self.log(&format!("승인 표식 있음 → PRUNE-PENDING 을 handled/{} 로 옮김", name_of(&dst)));
        }
        let sc = scan(&backups)?;
        for (key, side) in &sc.orphans {
            self.log(&format!("짝 없음 {} ({side}) — 안 지움", stem(key)));
        }
        for n in &sc.untouched {
            self.log(&format!("건드리지 않음 {n}"));
        }
        let full = &sc.full;
        let (hourly, daily, delete) = plan(full);
        self.log(&format!(
            "쌍 {}개: 시간별 남김 {} · 하루 대표 남김 {} · 삭제 대상 {} · 짝 없음 {}",
            full.len(),
            hourly.len(),
            daily.len(),
            delete.len(),
            sc.orphans.len()
        ));
        let newest = match health(&backups, a.str("state_dir").unwrap_or(""), a.str("dump_log").unwrap_or(""), full) {
            Ok(k) => k,
            Err(Fail::Unhealthy(item, e)) => {
                self.alert(&format!("health-{item}"), item, &format!("정상 확인 실패: {e}"))?;
                return self.finish(2, &format!("정상 확인 실패: {e} — 아무것도 안 지움"));
            }
            Err(e) => return Err(e),
        };
        self.log(&format!("정상 확인 a~d 통과(최신 쌍 {}; 복호화 대신 로그·크기·SHA·머리글·복원 점검)", stem(&newest)));
        if delete.contains(&newest) {
            return Err(Fail::Guard("최신 쌍이 삭제 대상에 들어감".to_owned()));
        }
        self.prune_daily(&backups, &sc.old_daily, approved, &state)?;
        if delete.is_empty() {
            self.quiet = a.on("apply");
            return self.finish(0, &format!("지울 것 없음(쌍 {}개)", full.len()));
        }
        let why = |k: &Key| format!("시간별 {KEEP_HOURLY}쌍 밖이고 {} 하루 대표(최근 {KEEP_DAILY}일) 아님", k.0);
        let size = |k: &Key| -> R<u64> {
            let mut n = 0;
            for kind in ["dump", "manifest.json"] {
                let p = &full[k][kind];
                n += fs::metadata(p).map_err(os(p))?.len();
            }
            Ok(n)
        };
        if a.on("apply") && !approved {
            if pending.exists() {
                self.quiet = true;
                return self.finish(0, &format!("[dry-run] 첫 삭제 승인 대기(PRUNE-PENDING 있음) 대상 {}쌍 — 안 지움", delete.len()));
            }
            self.tag = "[dry-run] ";
            for k in delete.iter().take(LIMIT_PAIRS) {
                let line = format!("삭제 {} bytes={} 사유={}", stem(k), size(k)?, why(k));
                self.log(&line);
            }
            for k in delete.iter().skip(LIMIT_PAIRS) {
                self.log(&format!("다음 실행으로 남김(한도) {}", stem(k)));
            }
            let mut text = format!(
                "작성 {} KST\n이유: engram-prune 에 처음으로 실제 삭제 대상이 생김 — 사람이 확인하기 전엔 안 지움\n\
                 승인하려면: touch ~/engram/state/prune-first-approved (그다음 매시 :17 실행부터 한 번에 최대 {LIMIT_PAIRS}쌍씩 지움)\n\
                 지울 쌍 {}개(오래된 순):\n",
                self.ts,
                delete.len()
            );
            for k in &delete {
                text += &format!("{} bytes={} 사유={}\n", stem(k), size(k)?, why(k));
            }
            let mut f = OpenOptions::new().write(true).create_new(true).mode(0o600).open(&pending).map_err(os(&pending))?;
            f.write_all(text.as_bytes()).map_err(os(&pending))?;
            self.log("PRUNE-PENDING 기록(승인 표식 prune-first-approved 없음)");
            return self.finish(0, &format!("첫 삭제 대상 {}쌍 — 승인 대기, 안 지움", delete.len()));
        }
        let (now_list, later) = delete.split_at(delete.len().min(LIMIT_PAIRS));
        let mut done = Vec::new();
        for k in now_list {
            let mut files = Vec::new();
            for kind in ["dump", "manifest.json"] {
                files.push(inside(&backups, &full[k][kind])?);
            }
            let line = format!("{} bytes={} 사유={}", stem(k), size(k)?, why(k));
            if a.on("apply") {
                for f in &files {
                    fs::remove_file(f).map_err(os(f))?;
                }
                done.push(line.clone());
            }
            self.log(&format!("삭제 {line}"));
        }
        for k in later {
            self.log(&format!("다음 실행으로 남김(한도) {}", stem(k)));
        }
        if !done.is_empty() {
            let mut text = format!("{} KST 지움 {}쌍({}파일)\n", self.ts, done.len(), done.len() * 2);
            for l in &done {
                text += &format!("  {l}\n");
            }
            append_600(&state.join("PRUNE-NOTICE"), &text)?;
            self.log("PRUNE-NOTICE 기록");
        }
        if !later.is_empty() {
            self.alert(
                "limit",
                "limit",
                &format!("한도 초과: 한 번에 {LIMIT_PAIRS}쌍만 지우고 {}쌍 남김(다음 실행에서 이어서)", later.len()),
            )?;
        }
        let verb = if a.on("apply") { "지움" } else { "지울 예정" };
        self.finish(0, &format!("{verb} {}쌍({}파일), 한도로 남김 {}쌍", now_list.len(), now_list.len() * 2, later.len()))
    }
}

/// `--apply` 실행의 시작·끝 표식. 첫 낱말이 KST ISO 시각이다. 상태 화면(`engram-statuspage`)이 읽는다.
const LAST_START: &str = "prune-last-start";
const LAST_END: &str = "prune-last-end";

/// 표식 한 줄을 통째로 바꿔 쓴다. 실패해도 정리는 계속한다(표식은 감시용이다).
fn mark(state: &Path, name: &str, rest: &str) {
    let w = Wall::now();
    let line = format!("{}T{:02}:{:02}:{:02}+09:00 {rest}\n", w.date(), w.h, w.mi, w.s);
    let tmp = state.join(format!(".{name}.tmp"));
    let wrote = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(&tmp)
        .and_then(|mut f| f.write_all(line.as_bytes()))
        .and_then(|()| fs::rename(&tmp, state.join(name)));
    if let Err(e) = wrote {
        engram_ops::err(&format!("engram-prune: {name} 표식 실패: {e}"));
    }
}

/// 로그 폴더를 줄인다. 실패해도 백업 정리 결과는 그대로다.
/// 매시 실행 기록은 14일 지나면 지우고, launchd 가 받는 서비스 로그와 스크립트가 붙여 쓰는 `.log`(감시·내보내기 등)는 8MB 를 넘으면 `.1` 하나로 넘기고 비운다(`roll`).
/// 읽는 쪽이 있는 로그는 건드리지 않는다: engram-dump.log(정상 확인 a 가 START 를 본다), restore-drill.log(상태 화면이 마지막 통과를 본다).
fn tidy_logs(dir: &Path) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    for e in entries.flatten() {
        let (path, name) = (e.path(), e.file_name().to_string_lossy().into_owned());
        let Ok(meta) = e.metadata() else { continue };
        if !meta.is_file() {
            continue;
        }
        let old = meta.modified().ok().and_then(|t| t.elapsed().ok()).is_some_and(|d| d.as_secs() > LOG_KEEP_SECS);
        if name.starts_with("prune-") && name.ends_with(".log") && old {
            let _ = fs::remove_file(&path);
        } else if rolls(&name) && meta.len() > LOG_TOP {
            roll(&path);
        }
    }
}

/// `.1` 하나로 넘기고 비운다. 쓰는 쪽(launchd, 스크립트, pgroonga)이 붙여 쓰기로 연 파일이라 비워도 다음 줄이 맨 앞부터 이어진다.
fn roll(path: &Path) {
    let mut to = path.as_os_str().to_owned();
    to.push(".1");
    if fs::copy(path, &to).is_ok() {
        let _ = File::options().write(true).open(path).and_then(|f| f.set_len(0));
    }
}

/// Postgres 데이터 폴더의 pgroonga 로그 자리. 설정의 `pg_bin`·`port` 로 psql 에 묻는다(로컬 소켓, engram-dump.sh 와 같은 접속).
/// 이름은 `pgroonga.log_path` 를 postgresql.conf 에 적었으면 그 값, 아니면 기본값 `pgroonga.log` 다.
fn pgroonga_log(config: &str) -> Result<PathBuf, String> {
    let raw = engram_core::pyos::load_config(config).map_err(|e| e.to_string())?;
    let db = |k: &str| match raw.get("db").and_then(|d| d.get(k)) {
        Some(toml::Value::String(s)) => Some(s.clone()),
        Some(toml::Value::Integer(n)) => Some(n.to_string()),
        _ => None,
    };
    let psql = engram_core::expand(&db("pg_bin").ok_or("설정에 db.pg_bin 이 없음")?).join("psql");
    let mut cmd = Command::new(&psql);
    cmd.args(["-X", "-At", "-d", "postgres", "-c", "show data_directory"])
        .args(["-c", "select coalesce(nullif(current_setting('pgroonga.log_path', true), ''), 'pgroonga.log')"])
        .env("PGCONNECT_TIMEOUT", "3")
        .stdin(Stdio::null());
    if let Some(port) = db("port") {
        cmd.env("PGPORT", port);
    }
    let o = cmd.output().map_err(|e| format!("{}: {e}", psql.display()))?;
    let text = String::from_utf8_lossy(&o.stdout);
    match (o.status.success(), text.lines().collect::<Vec<_>>().as_slice()) {
        (true, [data, log]) if !data.is_empty() => Ok(Path::new(data).join(log)),
        _ => Err(format!("psql 답을 못 읽음: {}", String::from_utf8_lossy(&o.stderr).lines().next().unwrap_or(""))),
    }
}

/// pgroonga 로그도 같은 규칙(8MB 넘으면 `.1` 하나)으로 넘긴다. Postgres 설정과 재시작은 건드리지 않는다.
/// pgroonga 는 접속마다 이 파일을 붙여 쓰기(`fopen "a"`)로 열어 끝까지 쥔다(groonga `lib/logger.c`). 이름을 바꾸면 옛 파일에 계속 쓰므로 복사하고 비운다.
/// 복사와 비우기 사이에 찍힌 줄은 사라질 수 있다(다른 로그도 같다). 못 찾으면 표준 오류에 한 줄만 남긴다.
fn tidy_pgroonga(config: &str) {
    match pgroonga_log(config) {
        Ok(log) => {
            if fs::symlink_metadata(&log).is_ok_and(|m| m.is_file() && m.len() > LOG_TOP) {
                roll(&log);
            }
        }
        Err(e) => engram_ops::err(&format!("engram-prune: pgroonga 로그 자리를 못 찾음: {e}")),
    }
}

/// 크기로 넘길 로그 이름인가. `.1` 은 이미 넘긴 것이다.
fn rolls(name: &str) -> bool {
    if name.ends_with(".1") {
        return false;
    }
    name.contains(".launchd.")
        || (name.ends_with(".log") && !name.starts_with("prune-") && !matches!(name, "engram-dump.log" | "restore-drill.log"))
}

fn local_main(a: &Ns) -> Result<i32, PyErr> {
    let t0 = Wall::now();
    let log_dir = PathBuf::from(pure_path(a.str("log_dir").unwrap_or("")));
    fs::create_dir_all(&log_dir).map_err(|e| PyErr::os(&e, &log_dir))?;
    let mut run = Run {
        a,
        t0,
        ts: t0.minute(),
        state: PathBuf::from(pure_path(a.str("state_dir").unwrap_or(""))),
        log_dir,
        buf: Vec::new(),
        tag: if a.on("apply") { "" } else { "[dry-run] " },
        quiet: false,
    };
    run.log(&format!(
        "시작 mode={} keep_hourly={KEEP_HOURLY} keep_daily={KEEP_DAILY} limit={LIMIT_PAIRS}쌍({}파일) restore_max={}h",
        if a.on("apply") { "apply" } else { "dry-run" },
        LIMIT_PAIRS * 2,
        RESTORE_MAX_HOURS as i64
    ));
    // 실행 기록은 끝에 한꺼번에 쓰므로, 도중에 죽으면 아무 흔적이 없다. 그래서 시작 표식만 먼저 남긴다.
    // 상태 화면이 이 표식으로 "정리가 오래 안 돎"·"끝나지 않음"을 띠에 올린다
    if a.on("apply") {
        mark(&run.state, LAST_START, &format!("pid={}", std::process::id()));
    }
    let mut lock = None;
    let got = run.body(&mut lock);
    if a.on("apply") {
        tidy_logs(&run.log_dir);
        if let Some(config) = a.str("config").filter(|c| !c.is_empty()) {
            tidy_pgroonga(config);
        }
    }
    let handled = match got {
        Ok(rc) => return Ok(rc),
        Err(Fail::Guard(e)) => {
            run.alert("guard", "guard", &format!("경로 가드: {e}")).and_then(|()| run.finish(3, &format!("경로 가드: {e} — 즉시 멈춤")))
        }
        Err(Fail::Py(e)) => run.alert("error", "error", &e.to_string()).and_then(|()| run.finish(1, &format!("오류 {e}"))),
        Err(Fail::Refuse(e) | Fail::Unhealthy(_, e)) => run.finish(1, &format!("오류 {e}")),
    };
    drop(lock);
    handled.map_err(|f| match f {
        Fail::Py(e) => e,
        Fail::Guard(e) | Fail::Refuse(e) | Fail::Unhealthy(_, e) => PyErr::new("Exception", e),
    })
}

fn parser() -> Parser {
    let home = engram_core::home().map_or(String::new(), |h| h.to_string_lossy().into_owned());
    let under = |rest: &str| Value::str(format!("{home}/{rest}"));
    Parser {
        prog: "engram-prune".to_owned(),
        about: "",
        args: vec![
            engram_ops::help_arg(),
            Arg::flag("--apply").help("실제로 지움(없으면 dry-run). 첫 삭제는 prune-first-approved 표식이 있어야 함"),
            Arg::opt("--drive").help("Drive 사본 보관 정리(60일 + 달마다 월말본 하나). 로컬 옵션은 안 씀"),
            Arg::opt("--today").help("--drive 시험용 오늘(KST). 오늘보다 뒤면 거부"),
            Arg::opt("--backups-dir").default(under("engram/backups")),
            Arg::opt("--state-dir").default(under("engram/state")),
            Arg::opt("--dump-log").default(under("engram/logs/engram-dump.log")),
            Arg::opt("--log-dir").default(under("engram/logs")),
            Arg::opt("--config").help("engram.toml. 주면 --apply 때 그 Postgres 데이터 폴더의 pgroonga 로그도 8MB 를 넘으면 .1 로 넘김"),
        ],
        sub: None,
    }
}

fn main() -> ExitCode {
    let p = parser();
    let a = match engram_ops::parse(&p, &engram_ops::args()) {
        Ok(a) => a,
        Err(code) => return ExitCode::from(code as u8),
    };
    if a.str("drive").is_some_and(|d| !d.is_empty()) {
        return ExitCode::from(drive_main(&a) as u8);
    }
    if a.str("today").is_some_and(|t| !t.is_empty()) {
        return ExitCode::from(engram_ops::halt(engram_cli::args::Halt::Usage("usage: engram-prune [-h] [--apply] [--drive DRIVE] [--today TODAY] [--backups-dir BACKUPS_DIR] [--state-dir STATE_DIR] [--dump-log DUMP_LOG] [--log-dir LOG_DIR] [--config CONFIG]\nengram-prune: error: --today 는 --drive 와 함께만".to_string())) as u8);
    }
    match local_main(&a) {
        Ok(rc) => ExitCode::from(rc as u8),
        Err(e) => {
            engram_ops::err(&format!("engram-prune: {e}"));
            ExitCode::from(1)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_like_the_regex() {
        let k = |name: &str| parse_name(name).map(|(k, kind)| (stem(&k), kind));
        assert_eq!(k("knowledge-20261026-2307.dump.age"), Some(("knowledge-20261026-2307".into(), "dump")));
        assert_eq!(k("knowledge-20261026-2307-2.manifest.json.age"), Some(("knowledge-20261026-2307-2".into(), "manifest.json")));
        assert_eq!(k("knowledge-20261026-2307-23.dump.age"), Some(("knowledge-20261026-2307-23".into(), "dump")));
        assert_eq!(k("knowledge-20261026-2307.dump.age\n"), Some(("knowledge-20261026-2307".into(), "dump")));
        for bad in [
            "knowledge-20261026-2307-1.dump.age",
            "knowledge-20261026-2307-01.dump.age",
            "knowledge-20261399-0000.dump.age",
            "knowledge-2026102-1829.dump.age",
            "knowledge-20261001-0107.dump.age.bak",
            "Knowledge-20261003-0107.dump.age",
            "knowledge-20261026-2307.dump.age\n\n",
        ] {
            assert_eq!(k(bad), None, "{bad}");
        }
        assert_eq!(parse_name("knowledge-20261026-2307-٢٣.dump.age").map(|x| x.0.2), None);
        assert_eq!(parse_name("knowledge-20261026-2307-2٣.dump.age").map(|x| x.0.2), Some(Num("23".into())));
    }

    #[test]
    fn keys_order_numbers_by_value() {
        assert!(Num("10".into()) > Num("9".into()));
        assert_eq!(prev_month("202601"), "202512");
        assert_eq!(next_month("202512"), "202601");
    }

    #[test]
    fn isoformat_subset() {
        assert_eq!(fromisoformat("1970-01-01T09:00:00+09:00"), Some((0, true)));
        assert_eq!(fromisoformat("1970-01-01T00:00:00.5Z"), Some((500_000, true)));
        assert_eq!(fromisoformat("1970-01-01T00:00:00").map(|x| x.1), Some(false));
        for bad in
            ["", "2026-13-01T00:00:00+09:00", "2026-11-07T24:00:00+09:00", "2026-11-07T20:00:00+24:00", "2026-11-07T20:00:00.+09:00", "x"]
        {
            assert_eq!(fromisoformat(bad), None, "{bad}");
        }
    }
}

#[cfg(test)]
mod tidy_tests {
    use super::*;

    #[test]
    fn tidy_logs_drops_old_runs_and_rolls_big_service_logs() {
        let dir = std::env::temp_dir().join(format!("engram-tidy-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let make = |name: &str, len: u64, age: u64| {
            let f = File::create(dir.join(name)).unwrap();
            f.set_len(len).unwrap();
            f.set_modified(std::time::SystemTime::now() - std::time::Duration::from_secs(age)).unwrap();
        };
        make("prune-20200101-0017.log", 10, LOG_KEEP_SECS + 60);
        make("prune-20200102-0017.log", 10, 60);
        make("engram-dump.log", 10, LOG_KEEP_SECS + 60);
        make("a.launchd.err", LOG_TOP + 1, 0);
        make("b.launchd.err", LOG_TOP, 0);
        make("pg-watchdog.log", LOG_TOP + 1, 0);
        make("restore-drill.log", LOG_TOP + 1, 0);
        make("engram-export.log", LOG_TOP, 0);
        tidy_logs(&dir);
        let len = |name: &str| fs::metadata(dir.join(name)).map(|m| m.len()).ok();
        let got = [
            "prune-20200101-0017.log",
            "prune-20200102-0017.log",
            "engram-dump.log",
            "a.launchd.err",
            "a.launchd.err.1",
            "b.launchd.err",
            "b.launchd.err.1",
            "pg-watchdog.log",
            "pg-watchdog.log.1",
            "restore-drill.log",
            "restore-drill.log.1",
            "engram-export.log.1",
        ]
        .map(len);
        fs::remove_dir_all(&dir).unwrap();
        assert_eq!(
            got,
            [
                None,
                Some(10),
                Some(10),
                Some(0),
                Some(LOG_TOP + 1),
                Some(LOG_TOP),
                None,
                Some(0),
                Some(LOG_TOP + 1),
                Some(LOG_TOP + 1),
                None,
                None
            ]
        );
    }
}
