//! Engram 항목을 읽기 전용 마크다운 폴더로 뽑는다.
//! `[export] dir` 은 심링크이고, 뽑을 때마다 새 폴더를 만든 뒤 링크를 바꾸고 옛 폴더를 지운다.

use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::os::fd::AsRawFd;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use engram_cli::args::{Arg, Parser};
use engram_core::json::{self, Value};
use engram_core::py;
use engram_ops::pg::{Fail, Pg};
use engram_ops::{Local, PyErr, err, is_digit, out, pure_path};

const FOLDERS: [(&str, &str); 5] = [("note", "노트"), ("log", "작업일지"), ("task", "할 일"), ("event", "일정"), ("project", "프로젝트")];
const KEYS: [&str; 23] = [
    "engram_id",
    "kind",
    "title",
    "status",
    "day",
    "starts_at",
    "ends_at",
    "end_day",
    "assignee",
    "subkind",
    "project",
    "project_id",
    "tags",
    "engram_type",
    "props",
    "aliases",
    "links",
    "created_by",
    "said_by",
    "document_id",
    "occurred_at",
    "received_at",
    "version",
];
const TITLE_BYTES: usize = 150;
const USAGE: &str = "usage: engram-export [-h] [--config CONFIG] [--out OUT] [--print-dir]";
const ROWS_SQL: &str = "select set_config('default_transaction_read_only', 'on', false);
select set_config('TimeZone', core.tz(), false);
select coalesce(jsonb_agg(jsonb_build_object(
  'engram_id', s.id, 'kind', s.kind, 'title', s.title, 'status', s.status, 'day', s.day, 'starts_at', s.starts_at,
  'ends_at', s.ends_at, 'end_day', s.end_day, 'assignee', s.assignee, 'subkind', i.subkind, 'project', s.project, 'project_id', s.project_id,
  'tags', s.tags, 'engram_type', i.type, 'props', i.props,
  'aliases', (select jsonb_agg(a.alias order by a.alias) from core.aliases a where a.item_id = s.id),
  'links', (select jsonb_agg(l.kind || ' ' || l.to_id order by l.kind, l.to_id) from core.links l where l.from_id = s.id),
  'created_by', s.created_by, 'said_by', d.said_by, 'document_id', s.document_id, 'occurred_at', s.occurred_at,
  'received_at', s.received_at, 'version', s.version, 'body', s.body) order by s.id), '[]')
  from core.state_at('infinity') s join core.items i on i.id = s.id left join core.documents d on d.id = s.document_id";

/// 잡지 않은 예외와 `fail(msg, code)`.
enum Stop {
    Crash(String),
    Fail(String, u8),
}

type R<T> = Result<T, Stop>;

fn crash(e: impl std::fmt::Display) -> Stop {
    Stop::Crash(e.to_string())
}

fn os_crash(path: &Path) -> impl Fn(std::io::Error) -> Stop + '_ {
    move |e| crash(PyErr::os(&e, path))
}

fn get<'a>(row: &'a Value, k: &str) -> Option<&'a Value> {
    match row {
        Value::Dict(m) => m.get(k),
        _ => None,
    }
}

fn at<'a>(row: &'a Value, k: &str) -> R<&'a Value> {
    get(row, k).ok_or_else(|| crash(format!("KeyError: {}", py::repr(&Value::str(k)))))
}

/// `file_name(title, item_id)`. 제목 쪽은 150바이트 안에서 글자 경계로 자른다.
fn file_name(title: &str, item_id: &str) -> String {
    let t: String = engram_core::nfc(title)
        .chars()
        .map(|c| if "/\\:".contains(c) || matches!(c as u32, 0..=0x1f | 0x7f..=0x9f) { '_' } else { c })
        .collect();
    let t = py::strip_end(t.trim_start_matches(|c: char| py::is_space(c) || c == '.'));
    let cut = &t.as_bytes()[..t.len().min(TITLE_BYTES)];
    let kept = match std::str::from_utf8(cut) {
        Ok(s) => s,
        Err(e) => std::str::from_utf8(&cut[..e.valid_up_to()]).unwrap_or(""),
    };
    let t = py::strip_end(kept);
    format!("{} ({item_id}).md", if t.is_empty() { "_" } else { t })
}

fn front(row: &Value) -> String {
    let mut out = String::new();
    for k in KEYS {
        match get(row, k) {
            None | Some(Value::Null) => {}
            Some(Value::Str(s)) if s.is_empty() => {}
            Some(Value::List(x)) if x.is_empty() => {}
            Some(Value::Dict(x)) if x.is_empty() => {}
            Some(v) => out += &format!("{k}: {}\n", json::dumps(v, false, false)),
        }
    }
    out
}

fn render(row: &Value) -> R<String> {
    Ok(format!("---\n{}---\n{}", front(row), py::str_of(at(row, "body")?)))
}

/// `out.exists() and (not out.is_dir() or any(out.iterdir()))`.
fn busy(out: &Path) -> R<bool> {
    if !out.exists() {
        return Ok(false);
    }
    if !out.is_dir() {
        return Ok(true);
    }
    Ok(fs::read_dir(out).map_err(os_crash(out))?.next().is_some())
}

/// `Path.mkdir(mode, parents=True, exist_ok=True)`. 부모는 기본 권한, 끝 폴더만 `mode` 다.
fn mkdir(dir: &Path, mode: u32, exist_ok: bool) -> Result<(), PyErr> {
    if let Some(up) = dir.parent().filter(|p| !p.as_os_str().is_empty() && !p.exists()) {
        fs::create_dir_all(up).map_err(|e| PyErr::os(&e, up))?;
    }
    match fs::DirBuilder::new().mode(mode).create(dir) {
        Err(e) if !(exist_ok && dir.is_dir()) => Err(PyErr::os(&e, dir)),
        _ => Ok(()),
    }
}

type Counts = HashMap<String, usize>;

/// 폴더를 쓴다. 쓰기 실패는 `Err(Ok(OSError))`, 그 밖의 예외는 `Err(Err(crash))`.
fn write_tree(rows: &[Value], out: &Path) -> Result<Option<Counts>, Result<PyErr, Stop>> {
    if busy(out).map_err(Err)? {
        return Ok(None);
    }
    mkdir(out, 0o700, true).map_err(Ok)?;
    for (_, folder) in FOLDERS {
        mkdir(&out.join(folder), 0o700, false).map_err(Ok)?;
    }
    let mut n = Counts::new();
    for r in rows {
        let kind = at(r, "kind").map_err(Err)?;
        let Some((_, folder)) = FOLDERS.iter().find(|(k, _)| matches!(kind, Value::Str(s) if s == k)) else {
            return Err(Err(crash(format!("KeyError: {}", py::repr(kind)))));
        };
        let Value::Str(title) = at(r, "title").map_err(Err)? else {
            return Err(Err(crash("TypeError: normalize() argument 2 must be str")));
        };
        let p = out.join(folder).join(file_name(title, &py::str_of(at(r, "engram_id").map_err(Err)?)));
        let text = render(r).map_err(Err)?;
        let mut f = OpenOptions::new().write(true).create_new(true).mode(0o600).open(&p).map_err(|e| Ok(PyErr::os(&e, &p)))?;
        f.write_all(text.as_bytes()).map_err(|e| Ok(PyErr::os_paths(&e, None, None)))?;
        if let Value::Str(k) = kind {
            *n.entry(k.clone()).or_default() += 1;
        }
    }
    Ok(Some(n))
}

fn read_rows(raw: &toml::Table) -> R<Vec<Value>> {
    let pg =
        Pg::new(raw, None).map_err(|e| if e.is_os() { Stop::Fail(format!("DB 를 읽지 못했어요: {}", e.text), 1) } else { crash(e) })?;
    let text = match pg.scalar(ROWS_SQL) {
        Ok(t) => t,
        Err(Fail::Reject(e) | Fail::Error(e)) => return Err(Stop::Fail(format!("DB 를 읽지 못했어요: {e}"), 1)),
        Err(e) => return Err(crash(e)),
    };
    match json::loads(&text) {
        Ok(Value::List(rows)) => Ok(rows),
        Ok(_) => Err(crash("TypeError: rows")),
        Err(_) => Err(crash("JSONDecodeError")),
    }
}

fn summary(n: &Counts) -> String {
    let of = |k: &str| n.get(k).copied().unwrap_or(0);
    format!(
        "내보냄 노트 {} · 작업일지 {} · 할 일 {} · 일정 {} · 프로젝트 {}",
        of("note"),
        of("log"),
        of("task"),
        of("event"),
        of("project")
    )
}

fn lexists(p: &Path) -> bool {
    fs::symlink_metadata(p).is_ok()
}

fn name_of(p: &Path) -> String {
    p.file_name().map_or(String::new(), |n| n.to_string_lossy().into_owned())
}

fn sibling(link: &Path, name: &str) -> PathBuf {
    link.with_file_name(name)
}

fn fresh_name(link: &Path) -> PathBuf {
    let stamp = Local::now().stamp();
    let base = name_of(link);
    let mut i = 1;
    loop {
        let p = sibling(link, &format!("{base}-{stamp}{}", if i > 1 { format!("-{i}") } else { String::new() }));
        if !lexists(&p) && !lexists(Path::new(&format!("{}.tmp", p.display()))) {
            return p;
        }
        i += 1;
    }
}

/// `STAMP.fullmatch(s)`: `-\d{8}-\d{6}(?:-\d+)?(?:\.tmp)?`.
fn stamp_tail(s: &str) -> bool {
    let s = s.strip_suffix(".tmp").unwrap_or(s);
    let c: Vec<char> = s.chars().collect();
    let digits = |a: usize, b: usize| c.get(a..b).is_some_and(|x| x.iter().all(|d| is_digit(*d)));
    if !(c.first() == Some(&'-') && digits(1, 9) && c.get(9) == Some(&'-') && digits(10, 16)) {
        return false;
    }
    match c.get(16) {
        None => true,
        Some('-') => c.len() > 17 && digits(17, c.len()),
        _ => false,
    }
}

fn swap(link: &Path, built: &Path) -> Result<(), PyErr> {
    let tmp = sibling(link, &format!(".{}.swap", name_of(link)));
    if fs::symlink_metadata(&tmp).is_ok_and(|m| m.file_type().is_symlink()) {
        fs::remove_file(&tmp).map_err(|e| PyErr::os(&e, &tmp))?;
    }
    let target = PathBuf::from(name_of(built));
    std::os::unix::fs::symlink(&target, &tmp).map_err(|e| PyErr::os2(&e, &target, &tmp))?;
    fs::rename(&tmp, link).map_err(|e| PyErr::os2(&e, &tmp, link))?;
    let (base, keep) = (name_of(link), name_of(built));
    let parent = link.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    for e in fs::read_dir(parent).map_err(|e| PyErr::os(&e, parent))? {
        let p = e.map_err(|e| PyErr::os(&e, parent))?.path();
        let name = name_of(&p);
        let tail: String = name.chars().skip(base.chars().count()).collect();
        let real_dir = fs::symlink_metadata(&p).is_ok_and(|m| m.is_dir());
        if name != keep && name.starts_with(&base) && stamp_tail(&tail) && real_dir {
            fs::remove_dir_all(&p).map_err(|e| PyErr::os(&e, &p))?;
        }
    }
    Ok(())
}

fn try_lock(f: &File) -> R<bool> {
    // SAFETY: f 가 살아 있는 동안의 파일 번호다
    if unsafe { libc::flock(f.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } == 0 {
        return Ok(true);
    }
    let e = std::io::Error::last_os_error();
    if e.kind() == std::io::ErrorKind::WouldBlock { Ok(false) } else { Err(crash(PyErr::os_paths(&e, None, None))) }
}

fn state_dir(raw: &toml::Table) -> R<PathBuf> {
    let paths = raw.get("paths").ok_or_else(|| crash("KeyError: 'paths'"))?;
    match paths.get("state_dir") {
        Some(toml::Value::String(s)) => Ok(engram_core::expand(s)),
        Some(_) => Err(crash("TypeError: state_dir")),
        None => Err(crash("KeyError: 'state_dir'")),
    }
}

fn export(raw: &toml::Table, link: &Path) -> R<u8> {
    if lexists(link) && !fs::symlink_metadata(link).is_ok_and(|m| m.file_type().is_symlink()) {
        return Err(Stop::Fail(format!("{} 가 내보내기 링크가 아니라 아무것도 하지 않았어요", link.display()), 2));
    }
    let state = state_dir(raw)?;
    fs::create_dir_all(&state).map_err(os_crash(&state))?;
    let lock_path = state.join("export.lock");
    let lock = File::create(&lock_path).map_err(os_crash(&lock_path))?;
    if !try_lock(&lock)? {
        return Err(Stop::Fail("다른 내보내기가 돌고 있어요".to_owned(), 2));
    }
    let rows = read_rows(raw)?;
    let built = fresh_name(link);
    let tmp = PathBuf::from(format!("{}.tmp", built.display()));
    let wrote = (|| -> Result<Counts, Result<PyErr, Stop>> {
        let n = write_tree(&rows, &tmp)?.unwrap_or_default();
        fs::rename(&tmp, &built).map_err(|e| Ok(PyErr::os2(&e, &tmp, &built)))?;
        swap(link, &built).map_err(Ok)?;
        Ok(n)
    })();
    let n = match wrote {
        Ok(n) => n,
        Err(Ok(e)) => return Err(Stop::Fail(format!("폴더를 쓰지 못했어요: {}", e.text), 1)),
        Err(Err(stop)) => return Err(stop),
    };
    let record = state.join("last-export.json");
    let part = state.join("last-export.tmp");
    let counts = Value::Dict(FOLDERS.iter().map(|(k, _)| ((*k).to_owned(), Value::int(n.get(*k).copied().unwrap_or(0) as i128))).collect());
    let body = Value::dict([("finished_at", Value::Str(Local::now().iso())), ("counts", counts), ("folder", Value::Str(name_of(&built)))]);
    fs::write(&part, json::dumps(&body, false, false)).map_err(os_crash(&part))?;
    fs::rename(&part, &record).map_err(|e| crash(PyErr::os2(&e, &part, &record)))?;
    drop(lock);
    out(&summary(&n));
    Ok(0)
}

fn run(argv: &[String]) -> R<u8> {
    let p = Parser {
        prog: "engram-export".to_owned(),
        about: "Engram 항목을 읽기 전용 마크다운 폴더로 뽑는다",
        args: vec![
            engram_ops::help_arg(),
            Arg::opt("--config").help("없으면 ENGRAM_CONFIG, 그다음 ~/engram/config/engram.toml"),
            Arg::opt("--out").help("설정 [export] dir 대신 한 번만 쓸 없거나 빈 폴더"),
            Arg::flag("--print-dir").help("설정 [export] dir 를 내고 끝낸다"),
        ],
        sub: None,
    };
    let a = match engram_ops::parse(&p, argv) {
        Ok(a) => a,
        Err(code) => return Ok(code as u8),
    };
    let path = a
        .str("config")
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .or_else(|| std::env::var("ENGRAM_CONFIG").ok().filter(|s| !s.is_empty()));
    let raw = match engram_core::pyos::load_config(path.as_deref().unwrap_or(engram_cli::commands::DEFAULT_CONFIG)) {
        Ok(raw) => raw,
        Err(e) if e.is_os() || e.name == "TOMLDecodeError" => {
            err(&format!("{USAGE}\nengram-export: error: 설정을 읽지 못했어요: {}", e.text));
            return Ok(2);
        }
        Err(e) => return Err(crash(e)),
    };
    let link = match raw.get("export") {
        None => String::new(),
        Some(toml::Value::Table(t)) => match t.get("dir") {
            None => String::new(),
            Some(toml::Value::String(s)) => s.clone(),
            Some(_) => return Err(crash("TypeError: export.dir")),
        },
        Some(_) => return Err(crash("AttributeError: 'export' object has no attribute 'get'")),
    };
    let expanded = || PathBuf::from(pure_path(&engram_core::expand(&link).to_string_lossy()));
    if a.on("print_dir") {
        out(&if link.is_empty() { String::new() } else { expanded().display().to_string() });
        return Ok(0);
    }
    let Some(given) = a.str("out") else {
        if link.is_empty() {
            out("내보내기 꺼짐");
            return Ok(0);
        }
        return export(&raw, &expanded());
    };
    let dest = engram_core::expand(&pure_path(given));
    if busy(&dest)? {
        return Err(Stop::Fail(format!("비어 있지 않아 쓰지 않았어요: {}", dest.display()), 2));
    }
    let rows = read_rows(&raw)?;
    let n = match write_tree(&rows, &dest) {
        Ok(n) => n.unwrap_or_default(),
        Err(Ok(e)) => return Err(crash(e)),
        Err(Err(stop)) => return Err(stop),
    };
    out(&summary(&n));
    Ok(0)
}

fn main() -> ExitCode {
    match run(&engram_ops::args()) {
        Ok(code) => ExitCode::from(code),
        Err(Stop::Fail(msg, code)) => {
            err(&format!("engram-export: {msg}"));
            ExitCode::from(code)
        }
        Err(Stop::Crash(e)) => {
            err(&format!("engram-export: {e}"));
            ExitCode::from(1)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_names_like_python() {
        assert_eq!(file_name("a/b: c", "1"), "a_b_ c (1).md");
        assert_eq!(file_name(".숨은 제목", "2"), "숨은 제목 (2).md");
        assert_eq!(file_name(&"가".repeat(400), "3"), format!("{} (3).md", "가".repeat(50)));
        assert_eq!(file_name("\\뒤:\u{1}", "5"), "_뒤__ (5).md");
        assert_eq!(file_name(" . ", "9"), "_ (9).md");
        assert_eq!(file_name(&format!("{}ab", "가".repeat(49)), "3"), format!("{}ab (3).md", "가".repeat(49)));
        assert_eq!(file_name(&format!("{}a", "가".repeat(50)), "4"), format!("{} (4).md", "가".repeat(50)));
    }

    #[test]
    fn stamps() {
        assert!(
            stamp_tail("-20260101-000000")
                && stamp_tail("-20260101-000000-2")
                && stamp_tail("-20260101-000000-2.tmp")
                && stamp_tail("-20260101-000000.tmp")
        );
        assert!(!stamp_tail("-20260101-00000") && !stamp_tail("-20260101-000000-") && !stamp_tail("x") && !stamp_tail(".swap"));
    }
}
