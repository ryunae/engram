//! 번호 붙은 SQL 이동 파일을 순서대로 적용한다. 한 파일이 한 트랜잭션이다.
//! 파일은 이 실행 파일을 만든 체크아웃의 `engram/migrations` 다.
//!
//! 코어 마이그레이션을 끝까지 올리면 `engram/functions/<스키마>/<이름>.sql` 의 함수를 한 트랜잭션에서 모두 다시 깐다.
//! 함수의 원본은 그 파일이다. 마이그레이션은 표·열·데이터와 함수 지우기(`drop function`)만 맡는다.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use engram_cli::args::{Arg, Parser};
use engram_core::json::Value;
use engram_core::pg::lit_str;
use engram_core::py;
use engram_ops::pg::{Fail, Pg};
use engram_ops::{err, int_value, is_digit, out, pure_path, root};
use sha2::{Digest, Sha256};

const BOOTSTRAP: &str = "
create table if not exists public.schema_migrations (
  version    integer primary key,
  name       text not null,
  sha256     text not null,
  applied_at timestamptz not null default now()
);
";

const MODULE_BOOTSTRAP: &str = "
create table if not exists public.module_migrations (
  module     text not null,
  version    integer not null,
  name       text not null,
  sha256     text not null,
  applied_at timestamptz not null default now(),
  primary key (module, version)
);
";

/// `^(\d{3})_([a-z0-9_]+)\.sql$`. `(번호, 이름)`.
fn file_name(name: &str) -> Option<(i64, String)> {
    let s = name.strip_suffix('\n').unwrap_or(name);
    let c: Vec<char> = s.chars().collect();
    let digits: String = c.get(..3)?.iter().collect();
    if !digits.chars().all(is_digit) || c.get(3) != Some(&'_') {
        return None;
    }
    let rest: String = c[4..].iter().collect();
    let stem = rest.strip_suffix(".sql")?;
    (!stem.is_empty() && stem.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_'))
        .then(|| (int_value(&digits).unwrap_or(0), stem.to_owned()))
}

const FUNCTIONS_BOOTSTRAP: &str = "
create table if not exists public.function_sources (
  path       text primary key,
  sha256     text not null,
  applied_at timestamptz not null default now()
);
";

/// 이 번호부터는 마이그레이션에 함수를 만들지 않는다. 함수는 `engram/functions` 에만 둔다.
pub const FUNCTIONS_FROM: i64 = 77;

/// `engram/functions` 아래 `<스키마>/<이름>.sql`. `(상대 경로, 파일)`, 경로 순.
fn function_files(folder: &Path) -> Result<Vec<(String, PathBuf)>, String> {
    let mut got = Vec::new();
    if !folder.is_dir() {
        return Ok(got);
    }
    for schema in std::fs::read_dir(folder).map_err(|e| e.to_string())? {
        let schema = schema.map_err(|e| e.to_string())?;
        if !schema.path().is_dir() {
            continue;
        }
        let s = schema.file_name().to_string_lossy().into_owned();
        for f in std::fs::read_dir(schema.path()).map_err(|e| e.to_string())? {
            let f = f.map_err(|e| e.to_string())?;
            let n = f.file_name().to_string_lossy().into_owned();
            if n.ends_with(".sql") {
                got.push((format!("{s}/{n}"), f.path()));
            }
        }
    }
    got.sort();
    Ok(got)
}

/// 원장(`function_sources`)에 있는데 파일이 없고 DB 에 그 이름의 함수가 아직 있는 줄. `paths` 는 지금 함수 파일의 상대 경로다.
/// 마이그레이션의 `drop function` 으로 지운 함수는 DB 에 없으니 걸리지 않는다.
fn missing_sql(paths: &str) -> String {
    format!(
        "select s.path from public.function_sources s \
         where s.path <> all({paths}) \
           and exists (select 1 from pg_proc p join pg_namespace n on n.oid = p.pronamespace \
                       where n.nspname = split_part(s.path, '/', 1) \
                         and p.proname = regexp_replace(split_part(s.path, '/', 2), '\\.sql$', ''))"
    )
}

/// 함수 파일을 모두 한 트랜잭션에서 다시 깐다. 하나라도 실패하면 함수는 하나도 바뀌지 않는다.
/// 함수끼리의 순서는 보지 않는다(`check_function_bodies = off`). 원장은 지금 깔린 파일과 sha 다.
///
/// 파일을 지웠는데 함수가 DB 에 남아 있으면(원장에는 있고 파일은 없음) 멈춘다. 다시 깔기는 파일이 있는 함수만 덮어
/// 지운 함수가 몰래 남기 때문이다. 지운 함수면 마이그레이션에 `drop function` 을 쓴다. 옛 판으로 되돌리는 중이라
/// 새 판의 함수를 남겨 두려면 `keep_missing` 이다. 그 함수의 원장 줄도 남아서 다음 다시 깔기가 또 알린다.
fn apply_functions(pg: &Pg, folder: &Path, keep_missing: bool) -> Result<u8, String> {
    let files = function_files(folder)?;
    if files.is_empty() {
        return Ok(0);
    }
    pg.run(FUNCTIONS_BOOTSTRAP).map_err(|e| e.to_string())?;
    let paths = format!("array[{}]::text[]", files.iter().map(|(rel, _)| lit_str(rel)).collect::<Vec<_>>().join(", "));
    let missing = pg.json(&missing_sql(&paths)).map_err(|e| e.to_string())?;
    let missing: Vec<String> = match &missing {
        Value::List(rows) => rows
            .iter()
            .filter_map(|r| match r {
                Value::Dict(m) => match m.get("path") {
                    Some(Value::Str(p)) => Some(p.clone()),
                    _ => None,
                },
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    };
    if !missing.is_empty() && !keep_missing {
        out(&format!(
            "멈춤: 함수 파일이 없는데 DB 에 남은 함수: {}. 지운 함수면 마이그레이션에 drop function 을 쓴다. \
             옛 판으로 되돌리는 중이면 --keep-missing 으로 남긴 채 다시 깐다. 함수는 바뀌지 않았다",
            missing.join(", ")
        ));
        return Ok(1);
    }
    if !missing.is_empty() {
        out(&format!("파일 없는 함수를 남김(--keep-missing): {}", missing.join(", ")));
    }
    // 위에서 본 뒤 잠금을 잡기 전에 바뀌었을 수 있어 트랜잭션 안에서 한 번 더 본다
    let guard = if keep_missing {
        String::new()
    } else {
        format!(
            "do $kb$ begin if exists ({}) then raise exception 'kb_reject:function_file_missing'; end if; end $kb$;\n",
            missing_sql(&paths)
        )
    };
    let mut script = format!(
        "begin;\nselect pg_advisory_xact_lock(hashtext('kb-migrate'));\n{guard}set local check_function_bodies = off;\n\
         delete from public.function_sources where path not in ({});\n",
        missing_sql(&paths)
    );
    for (rel, path) in &files {
        let body = read_text(path)?;
        let sha: String = Sha256::digest(body.as_bytes()).iter().map(|b| format!("{b:02x}")).collect();
        script.push_str(&body);
        script.push_str(&format!(
            "\n;\ninsert into public.function_sources (path, sha256) values ({}, {});\n",
            lit_str(rel),
            lit_str(&sha)
        ));
    }
    script.push_str("commit;\n");
    match pg.run(&script) {
        Ok(_) => {
            out(&format!("함수 파일 {}개 다시 깖", files.len()));
            Ok(0)
        }
        Err(Fail::Reject(e) | Fail::Error(e)) => {
            out(&format!("실패 함수 파일: {e}. 함수는 바뀌지 않았다"));
            Ok(1)
        }
        Err(e) => Err(e.to_string()),
    }
}

/// 마이그레이션만 올린 DB 에서 지금 함수를 `<스키마>/<이름>.sql` 로 뽑는다. 확장이 만든 함수는 뺀다.
fn dump_functions(pg: &Pg, dir: &Path) -> Result<u8, String> {
    let rows = pg
        .json(
            "select n.nspname as schema, p.proname as name, pg_get_functiondef(p.oid) as def \
             from pg_proc p join pg_namespace n on n.oid = p.pronamespace \
             where n.nspname not in ('pg_catalog', 'information_schema') and n.nspname not like 'pg\\_%' \
               and p.prokind in ('f', 'p') \
               and not exists (select 1 from pg_depend d where d.classid = 'pg_proc'::regclass and d.objid = p.oid and d.deptype = 'e') \
             order by 1, 2, pg_get_function_identity_arguments(p.oid) collate \"C\"",
        )
        .map_err(|e| e.to_string())?;
    let Value::List(rows) = rows else { return Err("함수 목록을 못 읽음".to_owned()) };
    let mut files: std::collections::BTreeMap<(String, String), String> = std::collections::BTreeMap::new();
    for r in &rows {
        let get = |k: &str| match engram_cli::render::get_key(r, k) {
            Ok(Some(Value::Str(s))) => Ok(s.clone()),
            _ => Err(format!("함수 목록의 {k} 가 글자가 아님")),
        };
        let (schema, name, def) = (get("schema")?, get("name")?, get("def")?);
        let text = files.entry((schema, name)).or_default();
        if !text.is_empty() {
            text.push('\n');
        }
        text.push_str(def.trim_end_matches('\n'));
        text.push_str(";\n");
    }
    for ((schema, name), text) in &files {
        let d = dir.join(schema);
        std::fs::create_dir_all(&d).map_err(|e| e.to_string())?;
        std::fs::write(d.join(format!("{name}.sql")), text).map_err(|e| e.to_string())?;
    }
    out(&format!("함수 {}개를 파일 {}개로 뽑음", rows.len(), files.len()));
    Ok(0)
}

/// `migration_files(folder)`. 이름 순.
fn migration_files(folder: &Path) -> Result<Vec<(i64, String, PathBuf)>, String> {
    let mut names: Vec<String> = std::fs::read_dir(folder)
        .map_err(|e| e.to_string())?
        .filter_map(|e| e.ok().map(|e| e.file_name().to_string_lossy().into_owned()))
        .collect();
    names.sort();
    Ok(names.into_iter().filter_map(|n| file_name(&n).map(|(v, stem)| (v, stem, folder.join(&n)))).collect())
}

/// `path.read_text()`. 줄바꿈은 `\n` 하나로 바뀐다.
fn read_text(p: &Path) -> Result<String, String> {
    let raw = std::fs::read(p).map_err(|e| e.to_string())?;
    let text = String::from_utf8(raw).map_err(|e| format!("UnicodeDecodeError: {e}"))?;
    Ok(text.replace("\r\n", "\n").replace('\r', "\n"))
}

type RecordSql<'a> = Box<dyn Fn(i64, &str, &str) -> String + 'a>;

struct Ledger<'a> {
    raw: &'a toml::Table,
    pg: Pg,
    /// `(version, name, sha)` 를 원장에 넣는 SQL.
    record: RecordSql<'a>,
    current: String,
}

fn seed(raw: &toml::Table) -> Result<(String, String), String> {
    let host = match raw.get("primary_host") {
        Some(toml::Value::String(s)) => s.clone(),
        Some(_) => return Err("TypeError: primary_host".to_owned()),
        None => return Err("KeyError: 'primary_host'".to_owned()),
    };
    let epoch = match raw.get("epoch") {
        Some(toml::Value::Integer(n)) => n.to_string(),
        Some(toml::Value::String(s)) => {
            py::parse_int(s).ok_or_else(|| format!("ValueError: invalid literal for int() with base 10: {}", py::repr(&Value::str(s))))?
        }
        Some(toml::Value::Boolean(b)) => i32::from(*b).to_string(),
        Some(toml::Value::Float(f)) if f.is_finite() => format!("{}", f.trunc()),
        Some(_) => return Err("TypeError: epoch".to_owned()),
        None => return Err("KeyError: 'epoch'".to_owned()),
    };
    Ok((host, epoch))
}

/// 원장 하나(코어 또는 모듈 하나)에 파일들을 적용한다.
fn apply(l: &Ledger, files: &[(i64, String, PathBuf)], applied: &[(i64, String)]) -> Result<u8, String> {
    let numbers: Vec<i64> = files.iter().map(|f| f.0).collect();
    let mut twins: Vec<i64> = numbers.iter().copied().filter(|v| numbers.iter().filter(|x| *x == v).count() > 1).collect();
    twins.sort();
    twins.dedup();
    if !twins.is_empty() {
        // 이름이 달라 git 은 충돌을 내지 않는다. 그대로 돌리면 둘째에서 깨져 반만 올라간다
        out(&format!("멈춤: 번호가 같은 마이그레이션이 있음: [{}]", twins.iter().map(i64::to_string).collect::<Vec<_>>().join(", ")));
        return Ok(2);
    }
    // 이미 적용한 번호보다 낮은 새 파일은 넣지 않는다. 뒤 번호의 파일이 먼저 들어간 DB 에 앞 번호를 끼우면
    // 새 DB 와 적용 차례가 달라진다. 두 PR 이 번호를 따로 잡아 뒤 번호가 먼저 머지되면 이렇게 된다
    if let Some(top) = applied.iter().map(|a| a.0).max() {
        let late: Vec<String> =
            files.iter().filter(|f| f.0 < top && !applied.iter().any(|a| a.0 == f.0)).map(|f| format!("{:03}", f.0)).collect();
        if !late.is_empty() {
            out(&format!("멈춤: 이미 적용한 {top:03} 보다 번호가 낮은 새 마이그레이션이 있음: [{}]. 번호를 다시 매긴다", late.join(", ")));
            return Ok(2);
        }
    }
    let mut n_new = 0;
    for (version, name, path) in files {
        let file = path.file_name().map_or(String::new(), |n| n.to_string_lossy().into_owned());
        let body = read_text(path)?;
        let sha: String = Sha256::digest(body.as_bytes()).iter().map(|b| format!("{b:02x}")).collect();
        if let Some((_, old)) = applied.iter().find(|(v, _)| v == version) {
            if *old != sha {
                out(&format!("멈춤: {file} 가 적용 뒤 바뀜(sha 불일치)"));
                return Ok(2);
            }
            out(&format!("건너뜀 {file}"));
            continue;
        }
        let (host, epoch) = seed(l.raw)?;
        let script = format!(
            "begin;\nselect pg_advisory_xact_lock(hashtext('kb-migrate'));\nselect set_config('kb.seed_primary_host', {}, true);\nselect set_config('kb.seed_epoch', {}, true);\n{body}\n{}\ncommit;\n",
            lit_str(&host),
            lit_str(&epoch),
            (l.record)(*version, name, &sha)
        );
        match l.pg.run(&script) {
            Ok(_) => {}
            Err(Fail::Reject(e) | Fail::Error(e)) => {
                out(&format!("실패 {file}: {e}"));
                return Ok(1);
            }
            Err(e) => return Err(e.to_string()),
        }
        out(&format!("적용 {file}"));
        n_new += 1;
    }
    let now = l.pg.scalar(&l.current).map_err(|e| e.to_string())?;
    out(&format!("끝: 새로 적용 {n_new}개, 현재 버전 {now}"));
    Ok(0)
}

/// 원장의 `(version, sha256)`.
fn applied_rows(pg: &Pg, sql: &str) -> Result<Vec<(i64, String)>, String> {
    let rows = pg.json(sql).map_err(|e| e.to_string())?;
    let Value::List(rows) = rows else { return Ok(Vec::new()) };
    let mut got = Vec::new();
    for r in &rows {
        let (Some(Value::Int(v)), Some(Value::Str(sha))) =
            (engram_cli::render::get_key(r, "version").ok().flatten(), engram_cli::render::get_key(r, "sha256").ok().flatten())
        else {
            continue;
        };
        if let Ok(v) = v.parse() {
            got.push((v, sha.clone()));
        }
    }
    Ok(got)
}

fn run() -> Result<u8, String> {
    let p = Parser {
        prog: "engram-migrate".to_owned(),
        about: "",
        args: vec![
            engram_ops::help_arg(),
            Arg::opt("--config").req(),
            Arg::opt("--db").help("설정의 db.name 대신 쓸 DB(시험용)"),
            Arg::opt("--module").help("이 모듈의 마이그레이션만 적용"),
            Arg::opt("--module-dir").help("모듈 마이그레이션 폴더(기본 modules/NAME/migrations)"),
            Arg::opt("--upto").help("이 번호까지만 적용(기본은 끝까지). 끝 번호보다 낮으면 함수 파일은 깔지 않는다"),
            Arg::flag("--functions-only").help("마이그레이션은 건너뛰고 함수 파일만 다시 깐다(되돌리기용)"),
            Arg::flag("--keep-missing").help("파일이 없는데 DB 에 남은 함수를 그대로 두고 다시 깐다(옛 판으로 되돌릴 때). 없으면 멈춘다"),
            Arg::flag("--skip-functions").help("함수 파일을 깔지 않는다(뽑기·비교용)"),
            Arg::opt("--dump-functions").help("마이그레이션만 올린 DB 의 함수를 이 폴더에 파일로 뽑는다"),
        ],
        sub: None,
    };
    let a = match engram_ops::parse(&p, &engram_ops::args()) {
        Ok(a) => a,
        Err(code) => return Ok(code as u8),
    };
    let raw = engram_core::config::load_config(a.str("config").unwrap_or(""))?;
    let top = match a.str("upto").map(str::parse::<i64>) {
        Some(Err(_)) => {
            out("멈춤: --upto 는 번호여야 함");
            return Ok(2);
        }
        Some(Ok(n)) => n,
        None => i64::MAX,
    };
    let upto = |files: Vec<(i64, String, PathBuf)>| files.into_iter().filter(|f| f.0 <= top).collect::<Vec<_>>();
    let pg_of = || Pg::new(&raw, a.str("db")).map_err(|e| e.to_string());
    let Some(module) = a.str("module") else {
        let pg = pg_of()?;
        let functions = Path::new(root()).join("engram/functions");
        if let Some(dir) = a.str("dump_functions") {
            return dump_functions(&pg, Path::new(&pure_path(dir)));
        }
        if a.on("functions_only") {
            return apply_functions(&pg, &functions, a.on("keep_missing"));
        }
        pg.run(BOOTSTRAP).map_err(|e| e.to_string())?;
        let applied = applied_rows(&pg, "select version, name, sha256 from public.schema_migrations")?;
        let all = migration_files(&Path::new(root()).join("engram/migrations"))?;
        let last = all.iter().map(|f| f.0).max().unwrap_or(0);
        let files = upto(all);
        let l = Ledger {
            raw: &raw,
            pg,
            record: Box::new(|v, n, sha| {
                format!("insert into public.schema_migrations (version, name, sha256) values ({v}, {}, {});", lit_str(n), lit_str(sha))
            }),
            current: "select coalesce(max(version),0) from public.schema_migrations".to_owned(),
        };
        let code = apply(&l, &files, &applied)?;
        // 앞 번호까지만 올린 DB 에 지금 함수를 깔면 옛 표에 새 함수가 붙는다
        if code != 0 || top < last || a.on("skip_functions") {
            return Ok(code);
        }
        return apply_functions(&l.pg, &functions, a.on("keep_missing"));
    };
    let mut name = module.chars();
    if !(name.next().is_some_and(|c| c.is_ascii_lowercase()) && name.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')) {
        out(&format!("멈춤: 모듈 이름이 맞지 않음: {}", py::repr(&Value::str(module))));
        return Ok(2);
    }
    let folder = match a.str("module_dir") {
        Some(d) => PathBuf::from(pure_path(d)),
        None => Path::new(root()).join("modules").join(module).join("migrations"),
    };
    if !folder.is_dir() {
        out(&format!("멈춤: 마이그레이션 폴더가 없음: {}", folder.display()));
        return Ok(2);
    }
    let pg = pg_of()?;
    pg.run(MODULE_BOOTSTRAP).map_err(|e| e.to_string())?;
    let m = lit_str(module);
    let applied = applied_rows(&pg, &format!("select version, name, sha256 from public.module_migrations where module = {m}"))?;
    let files = upto(migration_files(&folder)?);
    let current = format!("select coalesce(max(version),0) from public.module_migrations where module = {m}");
    let l = Ledger {
        raw: &raw,
        pg,
        record: Box::new(move |v, n, sha| {
            format!(
                "insert into public.module_migrations (module, version, name, sha256) values ({m}, {v}, {}, {});",
                lit_str(n),
                lit_str(sha)
            )
        }),
        current,
    };
    apply(&l, &files, &applied)
}

fn main() -> ExitCode {
    match run() {
        Ok(code) => ExitCode::from(code),
        Err(e) => {
            err(&format!("engram-migrate: {e}"));
            ExitCode::from(1)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_like_the_regex() {
        assert_eq!(file_name("001_kb_meta.sql"), Some((1, "kb_meta".to_owned())));
        assert_eq!(file_name("040_a.sql\n"), Some((40, "a".to_owned())));
        assert_eq!(file_name("٠٤١_a.sql"), Some((41, "a".to_owned())));
        for bad in ["01_a.sql", "001-a.sql", "001_A.sql", "001_.sql", "001_a.sql.bak", "README.txt", "0001_a.sql"] {
            assert_eq!(file_name(bad), None, "{bad}");
        }
    }
}
