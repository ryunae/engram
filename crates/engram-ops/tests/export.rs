//! 시험 DB `rt_export_*` 와 임시 폴더만 쓴다. 내보낸 본문은 출력하지 않는다.
//!
//! 함수를 직접 부르지 않고 실행 파일을 돌려 본다.
//! - E3·E5·P3 의 앞머리 읽기(`import_obsidian.projects.frontmatter`)는 아래 `front` 가 한다. 줄마다 `키: 값`, 값은 JSON 이다.
//! - E4 의 `ex.file_name` 은 그 제목을 가진 항목을 만들어 실제 파일 이름을 본다.
//! - E8 의 `read_rows` 가로채기는 읽기 전용 기본값일 때만 `core.items` 가 보이는 정책을 시험 DB 에 걸어 본다.
//! - S2·P0 의 `render` 가 던지는 `OSError` 는 파일 크기 한도(`RLIMIT_FSIZE`)로 그 파일 쓰기를 실패시켜 낸다.

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::os::fd::AsRawFd;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use common::tree;
use engram_core::pg::{lit_opt, lit_str};
use engram_testkit::db::{TestDb, base};
use engram_testkit::{Checks, Tmp, Value, json};

const D0: &str = "2026-03-10";
const D1: &str = "2026-03-11";
const FOLDERS: [&str; 5] = ["노트", "일정", "작업일지", "프로젝트", "할 일"];
const BODY: &str = "| 칸 | 값 |\n|---|---|\n| 가 | 1 |\n\n- [ ] 다음 주 코스 정하기\n- [x] ~~우산~~ 챙기기\n[[산책 코스]]를 다시 본다.\n```python\nprint('코드')\n---\n```\n줄 끝\r\n마지막 줄\n";

fn kst(day: &str, hm: &str) -> String {
    format!("{day}T{hm}:00+09:00")
}

/// `test_core_db.Core` 에서 이 시험이 쓰는 것.
struct Core<'a> {
    db: &'a TestDb,
    host: String,
    epoch: i64,
}

impl Core<'_> {
    fn call(&self, sql: &str) -> Value {
        self.db.call(sql)
    }

    fn capture(&self, items: Value, key: &str, said_by: &str, text: &str, at: &str) -> Value {
        self.call(&format!(
            "select core.capture({}, {}, 'mybot', {}, {}, {}, {}::jsonb, {})",
            lit_str(&self.host),
            self.epoch,
            lit_str(key),
            lit_str(said_by),
            lit_str(text),
            lit_str(&items.to_string()),
            lit_opt(Some(at))
        ))
    }

    fn first(&self, items: Value, key: &str, at: &str) -> Value {
        self.capture(items, key, "user", "원문", at)["items"][0].clone()
    }

    fn update(&self, id: i64, version: i64, changes: Value, at: &str) -> Value {
        self.call(&format!(
            "select core.update_item({}, {}, 'mybot', {id}, {version}, {}::jsonb, {}, null, null)",
            lit_str(&self.host),
            self.epoch,
            lit_str(&changes.to_string()),
            lit_opt(Some(at))
        ))
    }

    fn add_link(&self, from: i64, to: i64) {
        self.db
            .run(&format!("select core.add_link({}, {}, 'mybot', {from}, {to}, 'related', '{{}}', null);", lit_str(&self.host), self.epoch))
            .unwrap();
    }

    fn counts(&self) -> Value {
        self.db.rows("select (select count(*) from core.documents) as docs, (select count(*) from core.items) as items, (select count(*) from core.item_events) as events")[0].clone()
    }

    fn n_items(&self) -> usize {
        self.db.scalar("select count(*) from core.items").unwrap().parse().unwrap()
    }
}

fn id(v: &Value) -> i64 {
    v["id"].as_i64().unwrap()
}

struct Run {
    rc: i32,
    out: String,
    err: String,
}

/// `engram-export --config <cfg> [--out <out>]`. `fsize` 가 있으면 그 바이트보다 큰 파일은 쓰다가 실패한다.
fn export(work: &Path, cfg: &Path, out: Option<&Path>, fsize: Option<u64>) -> Run {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_engram-export"));
    cmd.arg("--config").arg(cfg).current_dir(work).env("HOME", work.join("home"));
    if let Some(o) = out {
        cmd.arg("--out").arg(o);
    }
    if let Some(n) = fsize {
        // SAFETY: fork 뒤 exec 전에 async-signal-safe 인 setrlimit, signal 만 부른다
        unsafe {
            cmd.pre_exec(move || {
                let lim = libc::rlimit { rlim_cur: n, rlim_max: n };
                if libc::setrlimit(libc::RLIMIT_FSIZE, &lim) != 0 {
                    return Err(std::io::Error::last_os_error());
                }
                // 무시하면 한도를 넘는 write 가 신호 대신 EFBIG 오류가 된다
                libc::signal(libc::SIGXFSZ, libc::SIG_IGN);
                Ok(())
            });
        }
    }
    let o = cmd.output().unwrap();
    let r = Run {
        rc: o.status.code().unwrap_or(-1),
        out: String::from_utf8_lossy(&o.stdout).into_owned(),
        err: String::from_utf8_lossy(&o.stderr).into_owned(),
    };
    println!(
        "  $ engram-export {} → rc={} | {}",
        out.map_or(String::new(), |o| format!("--out {}", o.file_name().unwrap().to_string_lossy())),
        r.rc,
        r.err.trim()
    );
    r
}

fn names(dir: &Path) -> Vec<String> {
    let mut v: Vec<String> =
        fs::read_dir(dir).map(|rd| rd.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect()).unwrap_or_default();
    v.sort();
    v
}

/// 링크를 따라가지 않고 모든 항목.
fn walk(dir: &Path) -> Vec<PathBuf> {
    let mut all = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(rd) = fs::read_dir(&d) else { continue };
        for e in rd.flatten() {
            let p = e.path();
            if e.file_type().unwrap().is_dir() {
                stack.push(p.clone());
            }
            all.push(p);
        }
    }
    all
}

fn body_of(raw: &[u8]) -> &[u8] {
    let at = raw[4..].windows(5).position(|w| w == b"\n---\n").unwrap() + 4;
    &raw[at + 5..]
}

/// 앞머리를 읽는다. 첫 줄 `---` 부터 다음 `---` 까지, 줄마다 `키: JSON 값`.
fn front(raw: &[u8]) -> serde_json::Map<String, Value> {
    let text = String::from_utf8_lossy(raw);
    let mut lines = text.split('\n');
    let mut fm = serde_json::Map::new();
    if lines.next() != Some("---") {
        return fm;
    }
    for line in lines.take_while(|l| *l != "---") {
        let (k, v) = line.split_once(':').unwrap();
        fm.insert(k.trim().to_owned(), serde_json::from_str(v.trim()).unwrap_or_else(|_| Value::String(v.trim().to_owned())));
    }
    fm
}

fn fronts(files: &BTreeMap<String, Vec<u8>>, tail: &str) -> Vec<serde_json::Map<String, Value>> {
    files.iter().filter(|(k, _)| k.ends_with(tail)).map(|(_, v)| front(v)).collect()
}

fn fm_of(files: &BTreeMap<String, Vec<u8>>, key: &str) -> serde_json::Map<String, Value> {
    files.get(key).map(|v| front(v)).unwrap_or_default()
}

fn target(link: &Path) -> Option<String> {
    fs::read_link(link).ok().map(|p| p.to_string_lossy().into_owned())
}

fn set(v: &[&str]) -> BTreeSet<String> {
    v.iter().map(|s| (*s).to_owned()).collect()
}

fn listing(dir: &Path) -> BTreeSet<String> {
    names(dir).into_iter().collect()
}

/// 가장 큰 파일 바로 아래 크기. 그 파일 하나만 쓰다가 실패하게 한다.
fn just_below_biggest(files: &BTreeMap<String, Vec<u8>>, which: Option<&str>) -> u64 {
    let mut sizes: Vec<(usize, &String)> = files.iter().map(|(k, v)| (v.len(), k)).collect();
    sizes.sort();
    let (big, name) = sizes[sizes.len() - 1];
    assert!(sizes[sizes.len() - 2].0 < big, "가장 큰 파일이 하나가 아님");
    if let Some(w) = which {
        assert!(name.ends_with(w), "가장 큰 파일이 {w} 가 아님: {name}");
    }
    (big - 1) as u64
}

#[test]
fn export_test() {
    let mut t = Checks::new("test_export");
    let work = Tmp::new("engram-export");
    fs::create_dir(work.join("home")).unwrap();
    let db = TestDb::migrated("export");
    let c = Core { db: &db, host: base().primary_host().to_owned(), epoch: base().epoch() };
    let state = work.join("state");
    let sval = |p: &Path| toml::Value::String(p.to_string_lossy().into_owned());
    let export_dir = |d: &str| {
        let mut e = toml::Table::new();
        e.insert("dir".into(), toml::Value::String(d.into()));
        toml::Value::Table(e)
    };
    // HOME 을 임시 폴더로 바꿔 돌리므로 ~ 로 적힌 암호 파일 자리만 풀어 둔다(파일은 읽지 않는다)
    let pw = ("db.password_file", sval(&engram_core::expand(base().db()["password_file"].as_str().unwrap())));
    let write_cfg = |name: &str, dir: &str| {
        base().write(
            &work.join(name),
            &[
                ("db.name", toml::Value::String(db.name.clone())),
                pw.clone(),
                ("paths.state_dir", sval(&state)),
                ("export", export_dir(dir)),
            ],
        )
    };
    let conf = write_cfg("engram.toml", "");
    let w = work.path();

    let proj = c.call(&format!(
        "select core.create_project({}, {}, 'admin', {}, 'project', null, null, null, null, {}::jsonb, null, null, null, null, null, {}, null)",
        lit_str(&c.host),
        c.epoch,
        lit_str("산책 모임"),
        lit_str(&json!(["산책"]).to_string()),
        lit_str("seed-walk")
    ))["project"]["id"]
        .as_i64()
        .unwrap();
    let note = c.first(
        json!([{"kind": "note", "title": "봄 산책 메모", "body": BODY, "tags": ["메모", "산책"], "project": "산책 모임"}]),
        "e-note",
        &kst(D0, "12:00"),
    );
    let task = c.capture(
        json!([{"kind": "task", "title": "코스 정하기", "day": D0, "assignee": "mybot"}]),
        "e-task",
        "bot",
        "원문",
        &kst(D0, "09:00"),
    )["items"][0]
        .clone();
    let event = c.first(
        json!([{"kind": "event", "title": "산책", "day": D1, "starts_at": "14:00", "ends_at": "15:30"}]),
        "e-event",
        &kst(D0, "10:00"),
    );
    c.update(id(&task), 1, json!({"status": "done"}), &kst(D1, "08:00"));
    c.add_link(id(&note), id(&task));
    let item = |i: i64| c.call(&format!("select core.item({i})"));

    let before = c.counts();
    let out = work.join("out");
    let r = export(w, &conf, Some(&out), None);
    let files = tree(&out);
    let got: BTreeMap<String, Vec<String>> = FOLDERS.iter().map(|f| ((*f).to_owned(), names(&out.join(f)))).collect();
    let mut want: BTreeMap<String, Vec<String>> = [
        ("노트", format!("봄 산책 메모 ({}).md", id(&note))),
        ("일정", format!("산책 ({}).md", id(&event))),
        ("프로젝트", format!("산책 모임 ({proj}).md")),
        ("할 일", format!("코스 정하기 ({}).md", id(&task))),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_owned(), vec![v]))
    .collect();
    want.insert("작업일지".to_owned(), Vec::new());
    let modes: BTreeSet<u32> =
        std::iter::once(out.clone()).chain(walk(&out)).map(|p| fs::metadata(&p).unwrap().permissions().mode() & 0o777).collect();
    t.check_d(
        "E1 노트, 할 일, 일정, 프로젝트가 네 폴더에 하나씩(작업일지 폴더는 비어 있음), 이름은 <제목> (<id>).md, 끝 줄은 종류별 수",
        r.rc == 0
            && names(&out) == FOLDERS
            && got == want
            && r.out.trim().split('\n').next_back() == Some("내보냄 노트 1 · 작업일지 0 · 할 일 1 · 일정 1 · 프로젝트 1"),
        format!("{} {:?} {:?}", r.rc, r.err.trim(), got),
    );
    t.check_d(
        "E1 폴더는 0700, 파일은 0600",
        modes == BTreeSet::from([0o700, 0o600]),
        format!("{:?}", modes.iter().map(|m| format!("0o{m:o}")).collect::<Vec<_>>()),
    );
    t.check_d("E7 뽑기 앞뒤로 원문, 항목, 변경 기록 수가 같다", c.counts() == before, format!("{before} {}", c.counts()));

    // 읽기 전용 기본값이 켜진 세션에서만 core.items 가 보이게 한다. 켜지 않고 읽으면 0개를 뽑는다
    db.admin(
        "alter table core.items enable row level security; alter table core.items force row level security; \
         create policy rt_read_only on core.items using (current_setting('default_transaction_read_only') = 'on')",
    );
    let hidden = db.scalar("select count(*) from core.items").unwrap();
    let ro_out = work.join("out-ro");
    let ro = export(w, &conf, Some(&ro_out), None);
    let ro_n = tree(&ro_out).len();
    db.admin("drop policy rt_read_only on core.items; alter table core.items no force row level security; alter table core.items disable row level security");
    t.check_d(
        "E8 내보내기 SQL 은 default_transaction_read_only 를 켠 채로 읽는다",
        hidden == "0" && ro.rc == 0 && ro_n == c.n_items(),
        format!("앱 사용자 읽기 {hidden}, 뽑은 파일 {ro_n}"),
    );

    let key = format!("노트/봄 산책 메모 ({}).md", id(&note));
    let raw = files.get(&key).cloned().unwrap_or_else(|| b"---\n---\n".to_vec());
    let body = body_of(&raw);
    t.check_d(
        "E2 본문이 body 와 바이트까지 같다(표, 체크박스, 취소선, 위키 링크, 코드 블록, CRLF, 끝 개행)",
        body == BODY.as_bytes() && body.ends_with("\n마지막 줄\n".as_bytes()),
        format!("{} 바이트", body.len()),
    );
    let fm = fm_of(&files, &key);
    let n = item(id(&note));
    let pick: serde_json::Map<String, Value> = ["engram_id", "title", "status", "day", "tags", "project", "said_by"]
        .iter()
        .map(|k| ((*k).to_owned(), fm.get(*k).cloned().unwrap_or(Value::Null)))
        .collect();
    t.check_d(
        "E3 앞머리를 frontmatter 로 읽으면 행과 같고 type 키가 없다",
        Value::Object(pick) == json!({"engram_id": n["id"], "title": n["title"], "status": "active", "day": D0, "tags": ["메모", "산책"], "project": "산책 모임", "said_by": "user"})
            && !fm.contains_key("type")
            && fm.get("project_id") == Some(&json!(proj))
            && fm.get("links") == Some(&json!([format!("related {}", id(&task))]))
            && fm.get("kind") == Some(&json!("note"))
            && fm.get("created_by") == Some(&json!("mybot"))
            && fm.get("version") == Some(&n["version"])
            && fm.get("document_id") == Some(&n["document_id"])
            && fm.get("occurred_at") == Some(&json!("2026-03-10T12:00:00+09:00")),
        Value::Object(fm.clone()),
    );

    let big = "가".repeat(400);
    let odd: [&str; 6] = ["a/b: c", ".숨은 제목", &big, "같은 제목", "같은 제목", "\\뒤:\u{1}"];
    let made: Vec<i64> = odd
        .iter()
        .enumerate()
        .map(|(i, title)| id(&c.first(json!([{"kind": "note", "title": title}]), &format!("e-odd-{i}"), &kst(D0, "13:00"))))
        .collect();
    // 파일 이름만 볼 세 제목은 할 일로 만들어 실제 이름을 본다(노트 폴더 수는 그대로)
    let pure_titles = [" . ".to_owned(), "가".repeat(49) + "ab", "가".repeat(50) + "a"];
    let pure_ids: Vec<i64> = pure_titles
        .iter()
        .enumerate()
        .map(|(i, title)| id(&c.first(json!([{"kind": "task", "title": title, "day": D0}]), &format!("e-pure-{i}"), &kst(D0, "13:00"))))
        .collect();
    let pure = [
        format!("a_b_ c ({}).md", made[0]),
        format!("숨은 제목 ({}).md", made[1]),
        "가".repeat(50) + &format!(" ({}).md", made[2]),
        format!("같은 제목 ({}).md", made[3]),
        format!("같은 제목 ({}).md", made[4]),
        format!("_뒤__ ({}).md", made[5]),
    ];
    let out2 = work.join("out2");
    let r2 = export(w, &conf, Some(&out2), None);
    let odd_names = names(&out2.join("노트"));
    let task_names = names(&out2.join("할 일"));
    let pure_want = [
        format!("_ ({}).md", pure_ids[0]),
        "가".repeat(49) + &format!("ab ({}).md", pure_ids[1]),
        "가".repeat(50) + &format!(" ({}).md", pure_ids[2]),
    ];
    t.check_d(
        "E4 file_name 은 / \\ : 제어 문자를 _ 로, 앞 . 을 떼고, 제목 쪽을 150바이트 안에서 글자 경계로 자른다",
        [0, 1, 2, 5].iter().all(|&i| odd_names.contains(&pure[i])) && pure_want.iter().all(|p| task_names.contains(p)),
        format!("{odd_names:?} {task_names:?}"),
    );
    let uniq: BTreeSet<&String> = odd_names.iter().collect();
    t.check_d(
        "E4 이상한 제목 여섯이 모두 서로 다른 파일이고 이름은 255바이트 안이다",
        r2.rc == 0
            && pure.iter().all(|p| odd_names.contains(p))
            && uniq.len() == odd_names.len()
            && odd_names.len() == 7
            && odd_names.iter().all(|x| x.len() <= 255 && !x.starts_with('.') && !x.contains('/') && !x.contains(':')),
        format!("{} {:?} {odd_names:?}", r2.rc, r2.err.trim()),
    );

    let dropped = c.first(json!([{"kind": "task", "title": "버린 일", "day": D0}]), "e-drop", &kst(D0, "09:30"));
    c.update(id(&dropped), 1, json!({"status": "cancelled"}), &kst(D0, "11:00"));
    let out3 = work.join("out3");
    let r3 = export(w, &conf, Some(&out3), None);
    let got3 = tree(&out3);
    let done_fm = fm_of(&got3, &format!("할 일/코스 정하기 ({}).md", id(&task)));
    let drop_fm = fm_of(&got3, &format!("할 일/버린 일 ({}).md", id(&dropped)));
    let ev_fm = fm_of(&got3, &format!("일정/산책 ({}).md", id(&event)));
    let pj_fm = fm_of(&got3, &format!("프로젝트/산책 모임 ({proj}).md"));
    let aliases: Vec<Value> = db
        .rows(&format!("select alias from core.aliases where item_id = {proj} order by alias"))
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x["alias"].clone())
        .collect();
    let g = |m: &serde_json::Map<String, Value>, k: &str| m.get(k).cloned().unwrap_or(Value::Null);
    t.check_d(
        "E5 끝낸 할 일과 버린 할 일이 상태와 함께, 일정은 시각, 프로젝트는 갈래와 별칭",
        r3.rc == 0
            && g(&done_fm, "status") == "done"
            && g(&done_fm, "assignee") == "mybot"
            && g(&done_fm, "said_by") == "bot"
            && g(&drop_fm, "status") == "cancelled"
            && (g(&ev_fm, "starts_at"), g(&ev_fm, "ends_at"), g(&ev_fm, "day")) == (json!("14:00:00"), json!("15:30:00"), json!(D1))
            && !done_fm.contains_key("starts_at")
            && g(&pj_fm, "subkind") == "project"
            && g(&pj_fm, "aliases") == Value::Array(aliases)
            && g(&pj_fm, "aliases").as_array().is_some_and(|a| a.contains(&json!("산책")))
            && g(&pj_fm, "kind") == "project"
            && !done_fm.contains_key("tags")
            && !done_fm.contains_key("project"),
        format!("{} {:?} {:?} {:?} {:?} {:?}", r3.rc, r3.err.trim(), done_fm, drop_fm, ev_fm, pj_fm),
    );

    let full = work.join("full");
    fs::create_dir(&full).unwrap();
    fs::write(full.join("남길 파일.txt"), "그대로").unwrap();
    let before_full = tree(&full);
    let r6 = export(w, &conf, Some(&full), None);
    t.check_d(
        "E6 비어 있지 않은 --out 은 종료 2이고 그 폴더의 파일 수와 내용이 그대로다",
        r6.rc == 2 && tree(&full) == before_full && names(&full) == ["남길 파일.txt"],
        format!("{} {:?}", r6.rc, r6.err.trim()),
    );
    let bad = base().write(
        &work.join("bad.toml"),
        &[
            ("db.name", toml::Value::String(db.name.clone())),
            ("db.port", toml::Value::Integer(1)),
            pw.clone(),
            ("paths.state_dir", sval(&work.join("state-bad"))),
        ],
    );
    let nowhere = work.join("nowhere");
    let r7 = export(w, &bad, Some(&nowhere), None);
    t.check_d(
        "E6 DB 에 못 붙으면 종료 1이고 폴더를 남기지 않는다",
        r7.rc == 1 && !nowhere.exists(),
        format!("{} {:?}", r7.rc, r7.err.trim()),
    );

    let off = export(w, &conf, None, None);
    t.check_d(
        "S0 [export] dir 이 비면 아무것도 하지 않고 내보내기 꺼짐, 종료 0",
        off.rc == 0 && off.out.trim() == "내보내기 꺼짐" && !state.exists(),
        format!("{} {:?} {:?}", off.rc, off.out, off.err),
    );
    let exp = work.join("exp");
    let link = exp.join("now");
    fs::create_dir(&exp).unwrap();
    let sw = write_cfg("swap.toml", &link.to_string_lossy());
    let s1a = export(w, &sw, None, None);
    let first = target(&link);
    let s1b = export(w, &sw, None, None);
    let second = target(&link);
    let total = c.n_items();
    t.check_d(
        "S1 두 번 뽑으면 dir 이 새 폴더를 가리키고 옛 폴더는 없다. 형제는 dir 과 그 폴더 하나뿐이다",
        s1a.rc == 0
            && s1b.rc == 0
            && first.is_some()
            && second.is_some()
            && first != second
            && listing(&exp) == set(&["now", second.as_deref().unwrap_or("")])
            && tree(&link).len() == total,
        format!("{} {} {:?} {first:?} {second:?} {:?}", s1a.rc, s1b.rc, s1b.err.trim(), names(&exp)),
    );

    let record = state.join("last-export.json");
    let rec: Value = fs::read_to_string(&record).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or(json!({}));
    let by_kind: BTreeMap<String, i64> = db
        .rows("select kind, count(*) as n from core.items group by kind")
        .as_array()
        .unwrap()
        .iter()
        .map(|r| (r["kind"].as_str().unwrap().to_owned(), r["n"].as_i64().unwrap()))
        .collect();
    let want_counts: serde_json::Map<String, Value> = ["note", "log", "task", "event", "project"]
        .iter()
        .map(|k| ((*k).to_owned(), json!(by_kind.get(*k).copied().unwrap_or(0))))
        .collect();
    t.check_d(
        "S5 last-export.json 의 수가 시험 DB 의 종류별 수와 같고 폴더 이름과 끝난 시각이 있다",
        rec["counts"] == Value::Object(want_counts)
            && rec["folder"].as_str() == second.as_deref()
            && rec["finished_at"].as_str().is_some_and(|s| !s.is_empty()),
        &rec,
    );

    let old_files = tree(&link);
    let old_record = fs::read(&record).unwrap_or_default();
    let s2 = export(w, &sw, None, Some(just_below_biggest(&old_files, None)));
    let left: Vec<String> = names(&exp).into_iter().filter(|n| n.ends_with(".tmp")).collect();
    t.check_d(
        "S2 둘째 뽑기가 파일 쓰기 중간에 멈추면 dir 은 옛 폴더를 그대로 가리키고 옛 파일이 그대로다",
        s2.rc == 1 && target(&link) == second && tree(&link) == old_files && left.len() == 1 && s2.err.trim().split('\n').count() == 1,
        format!("{} {:?} {left:?}", s2.rc, s2.err.trim()),
    );
    t.check("S5 실패한 실행 뒤 last-export.json 은 앞 성공의 내용 그대로다", record.exists() && fs::read(&record).unwrap() == old_record);
    let s2b = export(w, &sw, None, None);
    let third = target(&link);
    t.check_d(
        "S2 다음 뽑기가 남은 .tmp 를 지운다",
        s2b.rc == 0 && third.is_some() && third != second && listing(&exp) == set(&["now", third.as_deref().unwrap_or("")]),
        format!("{} {:?} {:?}", s2b.rc, s2b.err.trim(), names(&exp)),
    );

    let place = work.join("exp3");
    let (real_dir, sibling, real_file) = (place.join("now"), place.join("now-20260101-000000"), place.join("file"));
    fs::create_dir_all(&real_dir).unwrap();
    fs::create_dir(&sibling).unwrap();
    fs::write(real_dir.join("내 파일.md"), "손대지 않음").unwrap();
    fs::write(&real_file, "파일 그대로").unwrap();
    let before3 = tree(&place);
    let r3d = export(w, &write_cfg("s3d.toml", &real_dir.to_string_lossy()), None, None);
    let r3f = export(w, &write_cfg("s3f.toml", &real_file.to_string_lossy()), None, None);
    t.check_d(
        "S3 dir 자리에 실제 폴더나 파일이 있으면 종료 2이고 그것과 옆 폴더가 그대로다",
        r3d.rc == 2
            && r3f.rc == 2
            && tree(&place) == before3
            && sibling.is_dir()
            && names(&place) == ["file", "now", "now-20260101-000000"],
        format!("{} {} {:?} {:?}", r3d.rc, r3f.rc, r3d.err.trim(), r3f.err.trim()),
    );

    fs::create_dir_all(&state).unwrap();
    let held = fs::File::create(state.join("export.lock")).unwrap();
    // SAFETY: held 가 살아 있는 동안의 파일 번호다
    assert_eq!(unsafe { libc::flock(held.as_raw_fd(), libc::LOCK_EX) }, 0);
    let r4 = export(w, &sw, None, None);
    drop(held);
    t.check_d(
        "S4 잠금을 쥔 채 둘째 실행은 종료 2이고 dir 이 그대로다",
        r4.rc == 2 && target(&link) == third && listing(&exp) == set(&["now", third.as_deref().unwrap_or("")]),
        format!("{} {:?}", r4.rc, r4.err.trim()),
    );

    let mark = "지울-표식-7f3a";
    let gone = c.capture(
        json!([{"kind": "note", "title": format!("{mark} 메모"), "body": format!("앞 {mark} 뒤"), "tags": [mark]}]),
        "p-gone",
        "user",
        &format!("{mark} 원문"),
        &kst(D0, "15:00"),
    );
    let gone_id = id(&gone["items"][0]);
    // 마지막 render 에서 멈추게 한다. 마지막 행(가장 늦게 만든 이 노트)만 한도를 넘게 본문을 길게 둔다. 앞머리는 그대로다
    let pointer =
        id(&c.first(json!([{"kind": "note", "title": "가리키는 노트", "body": "긴 본문 ".repeat(1500)}]), "p-pointer", &kst(D0, "15:05")));
    c.add_link(pointer, gone_id);
    let exp5 = work.join("exp5");
    fs::create_dir(&exp5).unwrap();
    let link5 = exp5.join("now");
    let c5 = write_cfg("purge.toml", &link5.to_string_lossy());
    let everything = || -> Vec<(Vec<u8>, Vec<u8>)> {
        walk(&exp5)
            .into_iter()
            .map(|p| {
                let real_file = fs::symlink_metadata(&p).is_ok_and(|m| m.is_file());
                (p.file_name().unwrap().to_string_lossy().as_bytes().to_vec(), if real_file { fs::read(&p).unwrap() } else { Vec::new() })
            })
            .collect()
    };
    let has = |hay: &[u8]| hay.windows(mark.len()).any(|w| w == mark.as_bytes());
    let seen = || everything().iter().any(|(n, d)| has(&[n.as_slice(), d.as_slice()].concat()));
    let p0 = export(w, &c5, None, None);
    let p0_tree = tree(&link5);
    let pointer_before = fronts(&p0_tree, &format!("({pointer}).md"));
    let stopped = export(w, &c5, None, Some(just_below_biggest(&p0_tree, Some(&format!("({pointer}).md")))));
    let tmp5: Vec<PathBuf> = names(&exp5).into_iter().filter(|n| n.ends_with(".tmp")).map(|n| exp5.join(n)).collect();
    let marked_tmp = tmp5.iter().any(|t| {
        walk(t).iter().any(|q| q.is_file() && has(&[q.file_name().unwrap().to_string_lossy().as_bytes(), &fs::read(q).unwrap()].concat()))
    });
    let before_purge = seen();
    let purged = c.call(&format!(
        "select core.purge_document({}, {}, 'user', {}, {}, true)",
        lit_str(&c.host),
        c.epoch,
        gone["document_id"],
        lit_str("잘못 넣음")
    ));
    let p2 = export(w, &c5, None, None);
    let now5 = fs::canonicalize(&link5).unwrap();
    let names5: Vec<String> =
        walk(&now5).iter().map(|p| p.file_name().unwrap().to_string_lossy().into_owned()).filter(|n| n.ends_with(".md")).collect();
    let pointer_fm = fronts(&tree(&now5), &format!("({pointer}).md"));
    t.check_d(
        "P0 지우기 전에는 표식이 폴더와 멈춘 실행의 .tmp 에 있다",
        p0.rc == 0
            && stopped.rc == 1
            && tmp5.len() == 1
            && marked_tmp
            && before_purge
            && purged["items"] == json!([gone_id])
            && purged["applied"] == true,
        format!("{} {} {:?} {purged}", p0.rc, stopped.rc, tmp5),
    );
    t.check_d(
        "P1 둘째 뽑기 뒤 dir 이 가리키는 폴더에 지운 항목 id 의 파일이 없다",
        p2.rc == 0 && !names5.is_empty() && !names5.iter().any(|x| x.ends_with(&format!("({gone_id}).md"))),
        format!("{} {:?}", p2.rc, p2.err.trim()),
    );
    let now5_name = now5.file_name().unwrap().to_string_lossy().into_owned();
    t.check_d(
        "P2 dir 의 부모 폴더 아래 모든 파일 이름과 바이트에 표식 글이 없다",
        p2.rc == 0 && !seen() && listing(&exp5) == set(&["now", &now5_name]),
        format!("{:?}", names(&exp5)),
    );
    t.check_d(
        "P3 지운 항목을 가리키던 다른 항목의 links 에 지우기 전에는 그 id 가 있었고 지운 뒤에는 없다",
        pointer_before.iter().map(|f| f.get("links").cloned()).collect::<Vec<_>>() == [Some(json!([format!("related {gone_id}")]))]
            && pointer_fm.len() == 1
            && !Value::Object(pointer_fm[0].clone()).to_string().contains(&format!("related {gone_id}")),
        format!("{pointer_before:?} {pointer_fm:?}"),
    );
    t.check(
        "P4 멈춘 실행이 남긴 .tmp 의 표식도 다음 성공 뒤에는 없다",
        marked_tmp && !names(&exp5).iter().any(|n| n.ends_with(".tmp")) && !seen(),
    );
}
