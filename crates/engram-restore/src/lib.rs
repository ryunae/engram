//! 복원 점검. 실행 파일 `engram-restore-check`(launchd 가 매일 04:30 에 부른다)와 화면의 「복원 점검」 단추가 함께 쓴다.
//! 결과 파일, 알림, 잠금 자리가 같다. 화면 크레이트 밖에 있어 화면을 꺼도 점검은 돈다.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::os::fd::AsRawFd;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::time::{Duration, Instant};

use engram_core::json::{self, Value};
use engram_core::{proc, py};
use indexmap::IndexMap;
use sha2::{Digest, Sha256};

use engram_base::cfg::Cfg;
use engram_base::date::{self, Wall};
use engram_base::incidents;
use engram_base::v::{R, Stop, at, crash, get, is, items, num, s_of, same, str_of, truthy};

const SCRATCH: &str = "engram_restore_check";
const PROTECTED: [&str; 4] = ["postgres", "template0", "template1", "knowledge"];
const AGE_HEADER: &[u8] = b"age-encryption.org/v1";
const KEY_PIN: &str = "age-pub.sha256";
const AGE_CHECKS: [&str; 5] = ["exists", "is_newest", "bytes_ok", "header_ok", "sha_ok"];
// 거름은 engram-dump.sh 매니페스트와 같다. 'pg\_%' 가 pg_toast 와 다른 세션의 pg_temp_N 까지 뺀다
const COUNTS_SQL: &str = r#"select coalesce(jsonb_object_agg(n.nspname || '.' || c.relname,
  (xpath('/row/c/text()', query_to_xml(format('select count(*) as c from %I.%I', n.nspname, c.relname), false, true, '')))[1]::text::bigint), '{}')::text
from pg_class c join pg_namespace n on n.oid = c.relnamespace
where c.relkind in ('r', 'p') and n.nspname not in ('pg_catalog', 'information_schema') and n.nspname not like 'pg\_%'"#;
const EXT_SQL: &str = "select coalesce(jsonb_object_agg(extname, extversion), '{}')::text from pg_extension";
// 장부 모듈(ledger)이 깔린 DB 면 정합성 검사 함수가 있다. 없으면 장부 검사는 건너뛴다(null)
const LEDGER_HAS_SQL: &str = "select to_regprocedure('ledger.integrity()') is not null";
const LEDGER_SQL: &str = "select ledger.integrity()::text";
// 노트 정합성(운영 DB 만, 하루 한 번). 판이 변경 기록의 마지막 판과 다른 항목, 벡터를 만든 글(text_md5)이 지금 글과 다른 노트.
// 노트 벡터 표가 없는 DB(옛 판, 시험의 빈 DB)는 건너뛴다(null). 화면은 결과 파일만 읽으므로 화면을 열 때 드는 값이 없다
const NOTES_HAS_SQL: &str = "select to_regclass('search.note_embeddings') is not null";
const NOTES_SQL: &str = "select json_build_object(\
  'version_drift', (select count(*) from core.items i \
    where i.version <> coalesce((select max(e.version) from core.item_events e where e.item_id = i.id), 0)), \
  'vector_drift', (select count(distinct e.item_id) from search.note_embeddings e join core.items i on i.id = e.item_id \
    where e.text_md5 <> md5(search.note_text(i.title, i.body))))::text";
// 공유 역할(`[share] user`)이 열어 둔 권한(운영 DB 만, 하루 한 번, `engram/share-role.sql`).
// usage: share 밖 스키마의 USAGE. execute: 받은 세 함수(share.view·image·submit)와 확장 함수 밖의 EXECUTE.
// 확장(vector·pgroonga)이 public 에 둔 함수는 앱 계정이 거둘 수 없고, public USAGE 가 막혀 부르지 못해 세지 않는다. 역할이 없으면 null
fn share_sql(role: &str) -> String {
    format!(
        "select coalesce((select json_build_object('role', r.rolname, \
  'usage', (select count(*) from pg_namespace n where n.nspname not in ('share', 'information_schema') and n.nspname not like 'pg\\_%' \
    and has_schema_privilege(r.oid, n.oid, 'USAGE')), \
  'execute', (select count(*) from pg_proc p join pg_namespace n on n.oid = p.pronamespace \
    where n.nspname <> 'information_schema' and n.nspname not like 'pg\\_%' \
      and not (n.nspname = 'share' and p.proname in ('view', 'image', 'submit')) \
      and not exists (select 1 from pg_depend d where d.classid = 'pg_proc'::regclass and d.objid = p.oid and d.deptype = 'e') \
      and has_function_privilege(r.oid, p.oid, 'EXECUTE')))::text \
  from pg_roles r where r.rolname = {}), 'null')",
        engram_core::pg::lit_str(role)
    )
}
const MIG_SQL: &str = "select coalesce(max(version), 0) from public.schema_migrations";
const MODULE_MIG_SQL: &str = "select case when to_regclass('public.module_migrations') is null then '{}' else
  (xpath('/row/j/text()', query_to_xml('select coalesce(jsonb_object_agg(module, v), ''{}'')::text as j from '
    '(select module, max(version) as v from public.module_migrations group by module) m', false, true, '')))[1]::text end";

pub fn oserr(ex: io::Error) -> Stop {
    crash(format!("OSError: {ex}"))
}

/// `subprocess.run(...).returncode == 0` 와 표준 출력. 시간이 다 되거나 글자가 깨지면 예외다.
pub fn run(bin: &Path, name: &str, args: &[&str], secs: u64) -> R<(bool, String)> {
    let mut cmd = Command::new(bin.join(name));
    cmd.args(args).env_clear().envs([("PATH", "/usr/bin:/bin"), ("LANG", "en_US.UTF-8"), ("PGCONNECT_TIMEOUT", "5")]);
    let out = proc::run(&mut cmd, Duration::from_secs(secs)).map_err(|ex| match ex {
        proc::RunError::Timeout => crash("TimeoutExpired"),
        proc::RunError::Os(ex) => oserr(ex),
    })?;
    match (proc::text(&out.stdout), proc::text(&out.stderr)) {
        (Some(stdout), Some(_)) => Ok((out.status.success(), stdout)),
        _ => Err(crash("UnicodeDecodeError")),
    }
}

/// `_append_600`.
fn append_600(path: &Path, text: &str) -> R<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(oserr)?;
    }
    let mut f = OpenOptions::new().append(true).create(true).mode(0o600).open(path).map_err(oserr)?;
    f.write_all(text.as_bytes()).map_err(oserr)
}

/// `path.mkdir(mode=0o700, parents=True, exist_ok=True)`.
fn mkdir_700(dir: &Path) -> R<()> {
    if let Some(up) = dir.parent() {
        fs::create_dir_all(up).map_err(oserr)?;
    }
    match fs::DirBuilder::new().mode(0o700).create(dir) {
        Err(ex) if !dir.is_dir() => Err(oserr(ex)),
        _ => Ok(()),
    }
}

fn read_json(path: &Path) -> Option<Value> {
    json::loads(&fs::read_to_string(path).ok()?).ok()
}

/// `{datetime.now(KST):%Y-%m-%d %H:%M}`.
fn minute(w: Wall) -> String {
    format!("{} {}", w.date, w.hm())
}

pub struct RestoreCheck {
    cfg: Arc<Cfg>,
    bin: PathBuf,
    db: String,
    scratch: String,
    state_dir: PathBuf,
    lock_path: PathBuf,
    pub result_path: PathBuf,
    alert_path: PathBuf,
    log_path: PathBuf,
}

impl RestoreCheck {
    /// 이름이 안전하지 않으면 시작하지 못한다.
    pub fn new(cfg: Arc<Cfg>) -> R<RestoreCheck> {
        let bin = PathBuf::from(s_of(at(at(&cfg.v, "db")?, "pg_bin")?)?);
        let db = str_of(at(at(&cfg.v, "db")?, "name")?);
        let scratch = match get_nested(&cfg.v, "restore_check", "scratch_db")? {
            Some(v) => s_of(v)?.to_owned(),
            None => SCRATCH.to_owned(),
        };
        if !scratch_ok(&scratch) || scratch == db || PROTECTED.contains(&scratch.as_str()) {
            return Err(crash(format!("ValueError: 시험 DB 이름이 안전하지 않음: {scratch}")));
        }
        let sd = cfg.state_dir()?;
        let logs = match get_nested(&cfg.v, "paths", "log_dir")? {
            Some(v) => engram_core::expand(s_of(v)?),
            None => engram_core::expand("~/engram/logs"),
        };
        Ok(RestoreCheck {
            bin,
            db,
            scratch,
            lock_path: sd.join("restore-check.lock"),
            result_path: sd.join("last-restore-check.json"),
            alert_path: sd.join("RESTORE-ALERT"),
            log_path: logs.join("restore-check.log"),
            state_dir: sd,
            cfg,
        })
    }

    fn q(&self, db: &str, sql: &str) -> R<String> {
        let (ok, stdout) = run(&self.bin, "psql", &["-X", "-At", "-v", "ON_ERROR_STOP=1", "-d", db, "-c", sql], 120)?;
        if !ok {
            return Err(crash("RuntimeError: psql 실패"));
        }
        Ok(py::strip(&stdout).to_owned())
    }

    fn q_json(&self, db: &str, sql: &str) -> R<Value> {
        json::loads(&self.q(db, sql)?).map_err(|_| crash("ValueError: JSON"))
    }

    fn databases(&self) -> R<Vec<String>> {
        Ok(self
            .q("postgres", "select string_agg(datname, ',') from pg_database")?
            .split(',')
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .collect())
    }

    /// 그 DB 의 장부 정합성(`ledger.integrity()`). 장부 모듈이 없으면 null, 부르다 실패하면 `{"ok": false, "why": ...}`.
    fn ledger(&self, db: &str) -> Value {
        match self.q(db, LEDGER_HAS_SQL) {
            Ok(has) if has == "t" => {}
            Ok(_) => return Value::Null,
            Err(_) => return failed_ledger("장부 확인 질의 실패"),
        }
        self.q_json(db, LEDGER_SQL).unwrap_or_else(|_| failed_ledger("ledger.integrity() 실패"))
    }

    /// 그 DB 의 노트 정합성(`{version_drift, vector_drift}`). 표가 없으면 null, 묻다 실패하면 `{"why": ...}`.
    fn notes(&self, db: &str) -> Value {
        match self.q(db, NOTES_HAS_SQL) {
            Ok(has) if has == "t" => {}
            Ok(_) => return Value::Null,
            Err(_) => return Value::dict([("why", Value::str("노트 확인 질의 실패"))]),
        }
        self.q_json(db, NOTES_SQL).unwrap_or_else(|_| Value::dict([("why", Value::str("노트 정합성 질의 실패"))]))
    }

    /// 그 DB 에서 공유 역할이 열어 둔 권한(`{role, usage, execute}`). 설정에 `[share] user` 가 없거나 역할이 없으면 null, 묻다 실패하면 `{"why": ...}`.
    fn share(&self, db: &str) -> Value {
        let role = match get_nested(&self.cfg.v, "share", "user") {
            Ok(Some(Value::Str(r))) if !r.is_empty() => r.clone(),
            _ => return Value::Null,
        };
        self.q_json(db, &share_sql(&role)).unwrap_or_else(|_| Value::dict([("why", Value::str("공유 역할 권한 질의 실패"))]))
    }

    /// 잡으면 열린 파일, 다른 실행이 잡고 있으면 None.
    pub fn try_lock(&self) -> R<Option<File>> {
        fs::create_dir_all(self.cfg.state_dir()?).map_err(oserr)?;
        let f = File::create(&self.lock_path).map_err(oserr)?;
        // SAFETY: f 가 살아 있는 동안의 파일 번호다
        if unsafe { libc::flock(f.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } == 0 {
            return Ok(Some(f));
        }
        let ex = io::Error::last_os_error();
        if ex.kind() == io::ErrorKind::WouldBlock { Ok(None) } else { Err(oserr(ex)) }
    }

    fn cleanup_files(&self) -> R<()> {
        let tmp = self.cfg.path_of("tmp_dir")?;
        for p in matching(&tmp, "restore-check-", ".dump") {
            fs::remove_file(tmp.join(p)).map_err(oserr)?;
        }
        Ok(())
    }

    fn cleanup(&self) -> R<()> {
        run(&self.bin, "dropdb", &["--if-exists", &self.scratch], 120)?;
        self.cleanup_files()
    }

    fn step_ok(&self, name: &str, args: &[&str]) -> R<bool> {
        Ok(run(&self.bin, name, args, 600)?.0)
    }

    /// `try` 안쪽. 실패하면 그때의 `step` 이 남는다.
    fn compare(&self, dump: &Path, step: &mut &'static str, restored: &mut Value) -> R<Value> {
        self.cleanup_files()?;
        *step = "pg_dump";
        let dump = dump.to_string_lossy();
        // SAFETY: umask 는 프로세스 전체 값이라 바꿨다 바로 돌린다
        let old = unsafe { libc::umask(0o077) };
        let dumped = self.step_ok("pg_dump", &["-Fc", "-d", &self.db, "-f", &dump]);
        unsafe { libc::umask(old) };
        if !dumped? {
            return Err(crash("RuntimeError: pg_dump"));
        }
        *step = "createdb";
        if !self.step_ok("createdb", &[&self.scratch])? {
            return Err(crash("RuntimeError: createdb"));
        }
        *step = "pg_restore";
        if !self.step_ok("pg_restore", &["--exit-on-error", "-d", &self.scratch, &dump])? {
            return Err(crash("RuntimeError: pg_restore"));
        }
        *step = "compare";
        let (src_counts, dst_counts) = (self.q_json(&self.db, COUNTS_SQL)?, self.q_json(&self.scratch, COUNTS_SQL)?);
        let (src_ext, dst_ext) = (self.q_json(&self.db, EXT_SQL)?, self.q_json(&self.scratch, EXT_SQL)?);
        let (src_mig, dst_mig) = (self.q(&self.db, MIG_SQL)?, self.q(&self.scratch, MIG_SQL)?);
        let (src_mod, dst_mod) = (self.q_json(&self.db, MODULE_MIG_SQL)?, self.q_json(&self.scratch, MODULE_MIG_SQL)?);
        *restored = self.ledger(&self.scratch);
        let (Value::Dict(src), Value::Dict(dst)) = (&src_counts, &dst_counts) else { return Err(crash("TypeError: 행 수")) };
        let mut total = 0;
        for n in src.values() {
            total += num(n)?;
        }
        let mut differ: Vec<&String> =
            src.keys().chain(dst.keys().filter(|k| !src.contains_key(*k))).filter(|k| src.get(*k) != dst.get(*k)).collect();
        differ.sort();
        Ok(Value::dict([
            ("tables", Value::int(src.len() as i128)),
            ("total_rows", Value::int(total)),
            ("row_counts_match", Value::Bool(same(&src_counts, &dst_counts))),
            ("mismatched_tables", Value::List(differ.into_iter().map(Value::str).collect())),
            ("extensions_match", Value::Bool(same(&src_ext, &dst_ext))),
            ("extensions", src_ext),
            ("extensions_restored", dst_ext),
            ("schema_migration_match", Value::Bool(src_mig == dst_mig && same(&src_mod, &dst_mod))),
            ("schema_migration", Value::Str(src_mig)),
        ]))
    }

    fn check(&self) -> R<Value> {
        let (t0, began) = (date::now(), Instant::now());
        let mut res = IndexMap::new();
        res.insert("started_at_kst".to_owned(), Value::Str(date::now_kst().iso()));
        res.insert("ok".to_owned(), Value::Bool(false));
        res.insert("failed_step".to_owned(), Value::Null);
        let tmp = self.cfg.path_of("tmp_dir")?;
        mkdir_700(&tmp)?;
        let dump = tmp.join(format!("restore-check-{}.dump", t0.micros.div_euclid(1_000_000)));
        let mut step = "cleanup_before";
        let mut restored = Value::Null;
        match self.compare(&dump, &mut step, &mut restored) {
            Ok(restore) => drop(res.insert("restore".to_owned(), restore)),
            Err(_) => drop(res.insert("failed_step".to_owned(), Value::str(step))),
        }
        let cleaned = self.cleanup().and_then(|()| Ok(!dump.exists() && !self.databases()?.contains(&self.scratch)));
        res.insert("cleanup_ok".to_owned(), Value::Bool(cleaned.unwrap_or(false)));
        let live = self.ledger(&self.db);
        let ledger = if live == Value::Null && restored == Value::Null {
            Value::Null
        } else {
            Value::dict([("live", live), ("restored", restored)])
        };
        let ledger_ok = ledger_ok(&ledger)?;
        res.insert("ledger".to_owned(), ledger);
        // 복원 점검의 통과(ok)와는 따로 본다. 어긋나면 장애 띠에 한 줄(`notes_alarm`)
        res.insert("notes".to_owned(), self.notes(&self.db));
        // 공유 역할 권한도 통과와 따로 본다. 열린 것이 있으면 띠에 한 줄(`share_alarm`)
        res.insert("share".to_owned(), self.share(&self.db));
        let age = self.check_age()?;
        let empty = Value::Dict(IndexMap::new());
        let r = res.get("restore").unwrap_or(&empty);
        let ok = matches!(res.get("failed_step"), Some(Value::Null))
            && res.get("cleanup_ok").is_some_and(truthy)
            && truthy(get(r, "row_counts_match")?)
            && truthy(get(r, "extensions_match")?)
            && truthy(get(r, "schema_migration_match")?)
            && ledger_ok
            && truthy(get(&age, "ok")?);
        res.insert("age_file".to_owned(), age);
        res.insert("ok".to_owned(), Value::Bool(ok));
        let secs: f64 = format!("{:.1}", began.elapsed().as_secs_f64()).parse().unwrap_or(0.0);
        res.insert("seconds".to_owned(), Value::Float(secs));
        res.insert("finished_at_kst".to_owned(), Value::Str(date::now_kst().iso()));
        Ok(Value::Dict(res))
    }

    fn check_age(&self) -> R<Value> {
        let Some(m) = read_json(&self.cfg.state_dir()?.join(format!("last-dump-{}.json", self.db))) else {
            return Ok(Value::dict([("ok", Value::Bool(false)), ("why", Value::str("매니페스트 없음"))]));
        };
        let backups = self.cfg.path_of("backup_dir")?;
        let newest = matching(&backups, &format!("{}-", self.db), ".dump.age");
        let file = get(&m, "dump_file")?;
        let mut out = IndexMap::new();
        out.insert("file".to_owned(), file.clone());
        out.insert("is_newest".to_owned(), Value::Bool(newest.last().is_some_and(|n| is(file, n))));
        let p = backups.join(str_of(file));
        let exists = p.is_file();
        out.insert("exists".to_owned(), Value::Bool(exists));
        if exists {
            let data = fs::read(&p).map_err(oserr)?;
            let sha: String = Sha256::digest(&data).iter().map(|b| format!("{b:02x}")).collect();
            out.insert("bytes_ok".to_owned(), Value::Bool(same(&Value::int(data.len() as i128), get(&m, "dump_age_bytes")?)));
            out.insert("header_ok".to_owned(), Value::Bool(data.starts_with(AGE_HEADER)));
            out.insert("sha_ok".to_owned(), Value::Bool(is(get(&m, "dump_age_sha256")?, &sha)));
        }
        if let Some(same) = key_same(&self.cfg.state_dir()?) {
            out.insert("key_ok".to_owned(), Value::Bool(same));
        }
        let ok = AGE_CHECKS.iter().all(|k| out.get(*k).is_some_and(truthy)) && out.get("key_ok").is_none_or(truthy);
        out.insert("ok".to_owned(), Value::Bool(ok));
        Ok(Value::Dict(out))
    }

    fn log(&self, msg: &str) -> R<()> {
        let w = date::now_kst();
        append_600(&self.log_path, &format!("{} {:02}:{:02}:{:02} KST {msg}\n", w.date, w.h, w.mi, w.s))
    }

    fn alert(&self, step: &str, why: &str) -> R<()> {
        if self.alert_path.exists() {
            let raw = fs::read(&self.alert_path).map_err(oserr)?;
            let text = String::from_utf8_lossy(&raw);
            if let Some(last) = text.split('\n').rfind(|l| l.contains(" key=")) {
                let tail = last.strip_suffix('\r').unwrap_or(last).split_once(" key=").map_or("", |x| x.1);
                if *py::split(tail).first().ok_or_else(|| crash("IndexError: list index out of range"))? == step {
                    return Ok(());
                }
            }
        }
        append_600(&self.alert_path, &format!("{} KST key={step} 단계={step} 사유={why}\n", minute(date::now_kst())))
    }

    /// 다른 점검이 잠금을 쥐고 있어 시작하지 않았다는 기록. 실행 파일만 남긴다(버튼은 `busy` 로 끝난다).
    pub fn lock_busy(&self) -> R<()> {
        self.alert("lock", "restore-check.lock 을 다른 점검이 잡고 있어 시작 안 함")?;
        self.log("SKIP restore-check.lock 잡혀 있음")
    }

    /// 잠금을 잡은 뒤 부른다. 끝나면 잠금을 푼다. 시작 안 했으면 None.
    pub fn run_locked(&self, lock: File) -> R<Option<Value>> {
        let got = self.locked();
        // SAFETY: lock 이 살아 있는 동안의 파일 번호다
        unsafe { libc::flock(lock.as_raw_fd(), libc::LOCK_UN) };
        got
    }

    fn locked(&self) -> R<Option<Value>> {
        let Ok(names) = self.databases() else {
            self.alert("not_started", "postgres 에 못 붙어 시작 안 함")?;
            self.log("SKIP postgres 에 못 붙음")?;
            return Ok(None);
        };
        if names.contains(&self.scratch) {
            self.alert("scratch_exists", &format!("시험 DB {} 가 이미 있어 시작 안 함(안 지움, 사람이 확인)", self.scratch))?;
            self.log(&format!("SKIP 시험 DB {} 이미 있음", self.scratch))?;
            return Ok(None);
        }
        let res = self.check()?;
        let tmp = self.result_path.with_extension("json.tmp");
        fs::write(&tmp, json::dumps_indent_by(&res, 1)).map_err(oserr)?;
        fs::rename(&tmp, &self.result_path).map_err(oserr)?;
        if truthy(at(&res, "ok")?) {
            let r = at(&res, "restore")?;
            self.log(&format!(
                "OK tables={} rows={} secs={}",
                str_of(at(r, "tables")?),
                str_of(at(r, "total_rows")?),
                str_of(at(&res, "seconds")?)
            ))?;
            if self.alert_path.exists() {
                self.keep_alert()?;
            }
            incidents::record(&self.state_dir, "restore-check", false, "복원 점검 통과");
        } else {
            let (step, why) = why_failed(&res)?;
            self.alert(&step, &why)?;
            self.log(&format!("FAIL 단계={step} 사유={why}"))?;
            incidents::record(&self.state_dir, "restore-check", true, &format!("복원 점검 실패: {why}"));
        }
        Ok(Some(res))
    }

    fn keep_alert(&self) -> R<()> {
        let hd = self.cfg.state_dir()?.join("handled");
        mkdir_700(&hd)?;
        let w = date::now_kst();
        let base = format!("RESTORE-ALERT-{:04}{:02}{:02}-{:02}{:02}{:02}", w.date.y, w.date.m, w.date.d, w.h, w.mi, w.s);
        let mut dst = hd.join(&base);
        let mut n = 1;
        while dst.exists() {
            // 같은 초에 두 번이면 덮어쓰지 않게
            dst = hd.join(format!("{base}~{n}"));
            n += 1;
        }
        fs::rename(&self.alert_path, dst).map_err(oserr)
    }
}

/// 결과 파일의 `notes` 로 본 장애 띠 글. 없거나(null) 어긋남이 0 이면 None.
pub fn notes_alarm(n: &Value) -> Option<&'static str> {
    if get(n, "why").is_ok_and(truthy) {
        return Some("노트 정합성 확인 실패");
    }
    ["version_drift", "vector_drift"].iter().any(|k| get(n, k).is_ok_and(truthy)).then_some("노트 정합성 어긋남")
}

/// 결과 파일의 `share` 로 본 장애 띠 글. 없거나(null) 열린 것이 0 이면 None.
pub fn share_alarm(n: &Value) -> Option<&'static str> {
    if get(n, "why").is_ok_and(truthy) {
        return Some("공유 역할 권한 확인 실패");
    }
    ["usage", "execute"].iter().any(|k| get(n, k).is_ok_and(truthy)).then_some("공유 역할 권한 어긋남")
}

fn failed_ledger(why: &str) -> Value {
    Value::dict([("ok", Value::Bool(false)), ("why", Value::str(why))])
}

/// 장부 검사 결과가 통과인가. 장부가 없으면(null) 통과, 운영·복원 중 하나라도 ok 가 아니면 실패.
/// 복원이 앞 단계에서 실패해 복원 쪽이 null 이면 그쪽은 이미 다른 사유로 실패다.
pub fn ledger_ok(l: &Value) -> R<bool> {
    if *l == Value::Null {
        return Ok(true);
    }
    for side in ["live", "restored"] {
        let v = get(l, side)?;
        if *v != Value::Null && !truthy(get(v, "ok")?) {
            return Ok(false);
        }
    }
    Ok(true)
}

/// 장부 검사 실패 사유. `운영 locked_drift,total` 처럼 어디서 무엇이 어긋났는지.
fn ledger_why(l: &Value) -> R<Option<String>> {
    let mut parts = Vec::new();
    for (side, name) in [("live", "운영"), ("restored", "복원")] {
        let v = get(l, side)?;
        if *v == Value::Null || truthy(get(v, "ok")?) {
            continue;
        }
        let why = get(v, "why")?;
        if truthy(why) {
            parts.push(format!("{name} {}", str_of(why)));
        } else {
            let keys: Vec<&str> = items(get(v, "failed")?).unwrap_or(&[]).iter().map(s_of).collect::<R<_>>()?;
            parts.push(format!("{name} {}", keys.join(",")));
        }
    }
    Ok((!parts.is_empty()).then(|| format!("회계 정합성 어긋남: {}", parts.join(" / "))))
}

/// `[a-z_][a-z0-9_]{0,62}`.
fn scratch_ok(s: &str) -> bool {
    let b = s.as_bytes();
    (1..=63).contains(&b.len())
        && (b[0].is_ascii_lowercase() || b[0] == b'_')
        && b.iter().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == b'_')
}

/// `d.get(a, {}).get(b)`.
fn get_nested<'a>(d: &'a Value, a: &str, b: &str) -> R<Option<&'a Value>> {
    match engram_cli::render::get_key(d, a)? {
        Some(inner) => engram_cli::render::get_key(inner, b),
        None => Ok(None),
    }
}

/// `dir.glob(f"{head}*{tail}")` 의 이름들, 정렬해서.
fn matching(dir: &Path, head: &str, tail: &str) -> Vec<String> {
    let Ok(found) = fs::read_dir(dir) else { return Vec::new() };
    let mut names: Vec<String> = found
        .flatten()
        .filter_map(|f| f.file_name().into_string().ok())
        .filter(|n| n.len() >= head.len() + tail.len() && n.starts_with(head) && n.ends_with(tail))
        .collect();
    names.sort();
    names
}

/// 판이 다른 확장마다 `이름 실DB 판→복원본 판`. 복원본은 그 맥에 설치된 기본 판으로 깔리므로,
/// 실DB 쪽이 낮으면 brew 가 확장을 올린 뒤 DB 가 아직 안 따라간 것이다(백업 뒤 확장 맞추기가 다음 시각에 올린다).
fn ext_why(live: &Value, restored: &Value) -> R<String> {
    let (Value::Dict(a), Value::Dict(b)) = (live, restored) else { return Ok("확장 버전 불일치".to_owned()) };
    let ver = |d: &IndexMap<String, Value>, k: &str| -> R<String> {
        d.get(k).map(|v| Ok(s_of(v)?.to_owned())).unwrap_or(Ok("없음".to_owned()))
    };
    let mut names: Vec<&String> = a.keys().chain(b.keys().filter(|k| !a.contains_key(*k))).filter(|k| a.get(*k) != b.get(*k)).collect();
    names.sort();
    let parts: Vec<String> = names.into_iter().map(|k| Ok(format!("{k} {}->{}", ver(a, k)?, ver(b, k)?))).collect::<R<_>>()?;
    Ok(format!("확장 판 다름(실DB->복원본/설치본) {}", parts.join(", ")))
}

fn why_failed(res: &Value) -> R<(String, String)> {
    let step = get(res, "failed_step")?;
    if truthy(step) {
        return Ok((str_of(step), format!("{} 단계 실패", str_of(step))));
    }
    if !truthy(get(res, "cleanup_ok")?) {
        return Ok(("cleanup".to_owned(), "시험 DB, 임시 덤프 정리 실패".to_owned()));
    }
    let empty = Value::Dict(IndexMap::new());
    let r = get(res, "restore")?;
    let r = if truthy(r) { r } else { &empty };
    let compare = |why: String| Ok(("compare".to_owned(), why));
    if !truthy(get(r, "row_counts_match")?) {
        let names: Vec<&str> = items(get(r, "mismatched_tables")?).unwrap_or(&[]).iter().map(s_of).collect::<R<_>>()?;
        return compare(format!("행 수 불일치 {}", names.join(",")));
    }
    if !truthy(get(r, "extensions_match")?) {
        return compare(ext_why(get(r, "extensions")?, get(r, "extensions_restored")?)?);
    }
    if !truthy(get(r, "schema_migration_match")?) {
        return compare("이동 버전 불일치".to_owned());
    }
    let l = get(res, "ledger")?;
    if *l != Value::Null
        && let Some(why) = ledger_why(l)?
    {
        return Ok(("ledger".to_owned(), why));
    }
    let a = get(res, "age_file")?;
    let a = if truthy(a) { a } else { &empty };
    let why = get(a, "why")?;
    if truthy(why) {
        return Ok(("age_file".to_owned(), str_of(why)));
    }
    let mut bad = Vec::new();
    for k in AGE_CHECKS {
        if !truthy(get(a, k)?) {
            bad.push(k);
        }
    }
    if bad.is_empty() && matches!(get(a, "key_ok")?, Value::Bool(false)) {
        return Ok(("age_key".to_owned(), format!("백업 공개키가 처음 본 것과 다름(일부러 바꿨으면 state/{KEY_PIN} 을 지운다)")));
    }
    Ok(("age_file".to_owned(), format!("최신 .age 확인 실패 {}", bad.join(","))))
}

/// 백업을 잠그는 공개키가 처음 본 것과 같은가. 개인키는 이 맥에 없어서 백업을 풀어 볼 수 없다.
/// 공개키 파일이 다른 키로 바뀌면 그 뒤 백업은 가진 개인키로 못 여는데, 다른 점검은 모두 통과한다.
/// 키 파일이 없으면(`ENGRAM_AGE_PUB` 로 다른 곳을 쓰는 설치) 보지 않는다. 처음 본 키는 적어 둔다.
fn key_same(state: &Path) -> Option<bool> {
    let key = fs::read(state.parent()?.join("keys/engram-backup-age-public.txt")).ok()?;
    let now: String = Sha256::digest(key.trim_ascii()).iter().map(|b| format!("{b:02x}")).collect();
    let pin = state.join(KEY_PIN);
    match fs::read_to_string(&pin) {
        Ok(old) => Some(old.trim() == now),
        Err(_) => Some(fs::write(&pin, format!("{now}\n")).is_ok()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 마이그레이션한 `rt_` DB 에 어긋남을 만들면 노트 정합성 질의가 그 수를 세고 장애 띠 글이 나온다. 깨끗한 DB 는 0 이라 띠가 없다.
    #[test]
    fn notes_drift_is_counted_and_shows_on_the_band() {
        let db = engram_testkit::db::TestDb::migrated("notedrift");
        let measure = || json::loads(&db.admin(NOTES_SQL)).unwrap();
        assert_eq!(db.admin(NOTES_HAS_SQL), "t");
        let clean = measure();
        assert_eq!(clean, json::loads(r#"{"version_drift": 0, "vector_drift": 0}"#).unwrap());
        assert_eq!(notes_alarm(&clean), None);
        assert_eq!(notes_alarm(&Value::Null), None, "표가 없는 DB");

        // 변경 기록 없이 들어간 노트 둘(판 1, 기록 0). 하나는 옛 글의 벡터, 하나는 지금 글의 벡터
        let note = |title: &str| -> i64 {
            db.admin(&format!(
                "with d as (insert into core.documents (actor, source_key, payload_sha256, said_by, text, occurred_at) \
                 values ('mybot', '{title}', 'x', 'bot', '본문', now()) returning id) \
                 insert into core.items (kind, document_id, title, body, created_by, occurred_at) \
                 select 'note', id, '{title}', '본문', 'mybot', now() from d returning id"
            ))
            .lines()
            .next()
            .unwrap()
            .parse()
            .unwrap()
        };
        let (stale, fresh) = (note("옛"), note("새"));
        let vector = |id: i64, md5: &str| {
            db.admin(&format!(
                "insert into search.note_embeddings (item_id, chunk_no, model, text_md5, embedding) \
                 values ({id}, 0, 'm', {md5}, array_fill(0, array[1024])::vector)"
            ));
        };
        vector(stale, "'옛 글'");
        vector(fresh, &format!("(select md5(search.note_text(title, body)) from core.items where id = {fresh})"));
        let drift = measure();
        assert_eq!(drift, json::loads(r#"{"version_drift": 2, "vector_drift": 1}"#).unwrap());
        assert_eq!(notes_alarm(&drift), Some("노트 정합성 어긋남"));
        assert_eq!(notes_alarm(&Value::dict([("why", Value::str("노트 정합성 질의 실패"))])), Some("노트 정합성 확인 실패"));
    }

    /// 공유 역할 권한을 마이그레이션한 `rt_` DB 에서 잰다. 마이그레이션 103 이 옛 함수의 「누구나 실행」을 거두고,
    /// `share-role.sql` 을 돌리면 열린 것이 0 이라 띠가 없다. 누가 스키마나 함수를 다시 열면 그 수가 늘고 띠에 한 줄 뜬다.
    #[test]
    fn share_role_grants_are_counted_and_show_on_the_band() {
        use engram_testkit::db::{TestDb, admin, base};
        struct Role(String);
        impl Drop for Role {
            fn drop(&mut self) {
                let _ = admin("postgres", &format!("drop role if exists {}", self.0));
            }
        }
        // 역할은 DB 를 지운 뒤에 지운다(권한이 그 DB 에 있다). 값은 선언 반대 순서로 사라진다
        let role = Role(format!("rt_share_{}", engram_testkit::unique()));
        let db = TestDb::migrated("sharegrant");
        admin("postgres", &format!("create role {} nologin", role.0)).unwrap();
        let measure = || json::loads(&db.admin(&share_sql(&role.0))).unwrap();
        assert_eq!(json::loads(&db.admin(&share_sql("rt_no_such_role"))).unwrap(), Value::Null, "역할이 없으면 null");
        // 마이그레이션 103: 마이그레이션 시절부터 있던 함수는 아무 권한 없는 역할도 부를 수 없다
        let can = |f: &str| db.admin(&format!("select has_function_privilege('{}', '{f}', 'EXECUTE')", role.0));
        assert_eq!(can("kb.set_purge_open(text, integer, boolean)"), "f");

        let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../engram/share-role.sql");
        let out = Command::new(base().pg_bin().join("psql"))
            .args(["-X", "-At", "-v", "ON_ERROR_STOP=1", "-d", &db.name, "-v", &format!("role={}", role.0), "-v", "pw=", "-f"])
            .arg(&script)
            .output()
            .unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        let clean = measure();
        assert_eq!(get(&clean, "usage").unwrap(), &Value::int(0), "{clean:?}");
        assert_eq!(get(&clean, "execute").unwrap(), &Value::int(0), "{clean:?}");
        assert_eq!(share_alarm(&clean), None);
        assert_eq!(share_alarm(&Value::Null), None);
        assert_eq!(can("share.view(text)"), "t");

        db.admin(&format!(
            "grant usage on schema core to {0}; grant execute on function kb.set_purge_open(text, integer, boolean) to {0}",
            role.0
        ));
        let open = measure();
        assert_eq!((get(&open, "usage").unwrap(), get(&open, "execute").unwrap()), (&Value::int(1), &Value::int(1)), "{open:?}");
        assert_eq!(share_alarm(&open), Some("공유 역할 권한 어긋남"));
        assert_eq!(share_alarm(&Value::dict([("why", Value::str("공유 역할 권한 질의 실패"))])), Some("공유 역할 권한 확인 실패"));
        drop(db);
    }

    #[test]
    fn scratch_names_like_python() {
        assert!(scratch_ok("engram_restore_check") && scratch_ok("_a1") && scratch_ok(&"a".repeat(63)));
        assert!(
            !scratch_ok("")
                && !scratch_ok("1a")
                && !scratch_ok("A")
                && !scratch_ok("a-b")
                && !scratch_ok(&"a".repeat(64))
                && !scratch_ok("가")
        );
    }

    #[test]
    fn failure_reasons_in_order() {
        let res = |s: &str| json::loads(s).unwrap();
        assert_eq!(why_failed(&res(r#"{"failed_step": "pg_dump"}"#)).unwrap().1, "pg_dump 단계 실패");
        assert_eq!(why_failed(&res(r#"{"failed_step": null, "cleanup_ok": false}"#)).unwrap().0, "cleanup");
        let drift = r#"{"cleanup_ok": true, "restore": {"row_counts_match": false, "mismatched_tables": ["a", "b"]}}"#;
        assert_eq!(why_failed(&res(drift)).unwrap().1, "행 수 불일치 a,b");
        let ext = r#"{"cleanup_ok": true, "restore": {"row_counts_match": true, "extensions_match": false,
          "extensions": {"vector": "0.8.7", "plpgsql": "1.0", "old": "1.1"}, "extensions_restored": {"plpgsql": "1.0", "vector": "1.0.0", "new": "2.0"}}}"#;
        assert_eq!(why_failed(&res(ext)).unwrap().1, "확장 판 다름(실DB->복원본/설치본) new 없음->2.0, old 1.1->없음, vector 0.8.7->1.0.0");
        let old = r#"{"cleanup_ok": true, "restore": {"row_counts_match": true, "extensions_match": false}}"#;
        assert_eq!(why_failed(&res(old)).unwrap().1, "확장 버전 불일치", "옛 결과 파일(복원본 판 없음)");
        let age = r#"{"cleanup_ok": true, "restore": {"row_counts_match": true, "extensions_match": true, "schema_migration_match": true}, "age_file": {"exists": true, "is_newest": false}}"#;
        assert_eq!(why_failed(&res(age)).unwrap().1, "최신 .age 확인 실패 is_newest,bytes_ok,header_ok,sha_ok");
        let key = r#"{"cleanup_ok": true, "restore": {"row_counts_match": true, "extensions_match": true, "schema_migration_match": true}, "age_file": {"exists": true, "is_newest": true, "bytes_ok": true, "header_ok": true, "sha_ok": true, "key_ok": false}}"#;
        assert_eq!(why_failed(&res(key)).unwrap().0, "age_key");
        let ok = r#"{"cleanup_ok": true, "restore": {"row_counts_match": true, "extensions_match": true, "schema_migration_match": true}"#;
        let ledger = format!(
            r#"{ok}, "ledger": {{"live": {{"ok": false, "failed": ["total"]}}, "restored": {{"ok": false, "why": "ledger.integrity() 실패"}}}}}}"#
        );
        assert_eq!(
            why_failed(&res(&ledger)).unwrap(),
            ("ledger".to_owned(), "회계 정합성 어긋남: 운영 total / 복원 ledger.integrity() 실패".to_owned())
        );
    }

    #[test]
    fn ledger_checks() {
        let v = |s: &str| json::loads(s).unwrap();
        assert!(ledger_ok(&Value::Null).unwrap(), "장부 모듈이 없으면 통과");
        assert!(ledger_ok(&v(r#"{"live": {"ok": true}, "restored": null}"#)).unwrap(), "복원이 앞에서 실패한 것은 다른 사유");
        assert!(!ledger_ok(&v(r#"{"live": {"ok": true}, "restored": {"ok": false}}"#)).unwrap());
        assert_eq!(ledger_why(&v(r#"{"live": {"ok": true}, "restored": {"ok": true}}"#)).unwrap(), None);
    }

    #[test]
    fn backup_key_is_pinned_on_first_sight() {
        let root = std::env::temp_dir().join(format!("engram-keypin-{}", std::process::id()));
        let (state, keys) = (root.join("state"), root.join("keys"));
        fs::create_dir_all(&state).unwrap();
        let without = key_same(&state);
        fs::create_dir_all(&keys).unwrap();
        let file = keys.join("engram-backup-age-public.txt");
        fs::write(&file, "age1first\n").unwrap();
        let first = key_same(&state);
        let again = key_same(&state);
        fs::write(&file, "age1first").unwrap();
        let trimmed = key_same(&state);
        fs::write(&file, "age1other\n").unwrap();
        let swapped = key_same(&state);
        fs::remove_file(state.join(KEY_PIN)).unwrap();
        let repinned = key_same(&state);
        fs::remove_dir_all(&root).unwrap();
        assert_eq!(
            [without, first, again, trimmed, swapped, repinned],
            [None, Some(true), Some(true), Some(true), Some(false), Some(true)]
        );
    }
}
