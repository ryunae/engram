//! 시험 DB(`rt_foundation_db_*`) 하나에 함수들을 차례로 돌린다.
//! 함수 하나가 도중에 죽으면 그 함수 이름으로 실패를 적고 다음 함수로 간다.

mod common;

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::time::{Duration, Instant};

use common::*;
use engram_core::pg::{PgFail, lit_str};
use engram_testkit::db::TestDb;
use engram_testkit::{Checks, Value, json};

/// 한글 음절만 풀어 쓰는 NFD. 이 시험의 글자는 ASCII 와 한글 음절뿐이다(유니코드 표의 산식 그대로).
fn nfd(s: &str) -> String {
    let mut out = String::new();
    for ch in s.chars() {
        let u = ch as u32;
        if (0xAC00..=0xD7A3).contains(&u) {
            let i = u - 0xAC00;
            out.push(char::from_u32(0x1100 + i / 588).unwrap());
            out.push(char::from_u32(0x1161 + (i % 588) / 28).unwrap());
            if !i.is_multiple_of(28) {
                out.push(char::from_u32(0x11A7 + i % 28).unwrap());
            }
        } else {
            out.push(ch);
        }
    }
    out
}

fn insert_item_sql(kind: &str, subkind: Option<&str>) -> String {
    format!(
        "insert into core.items (kind, subkind, document_id, title, created_by, occurred_at) \
         values ({}, {}, (select min(id) from core.documents), {}, 'mybot', now()) returning id",
        lit_str(kind),
        engram_core::pg::lit_opt(subkind),
        lit_str("x")
    )
}

fn insert_item(c: &Core, kind: &str, subkind: Option<&str>) -> i64 {
    c.scalar(&insert_item_sql(kind, subkind)).parse().unwrap()
}

/// `prop(name, fmt, required)`. 별칭·선택지·ref_kind 는 `with` 로 덮는다.
fn prop(name: &str, fmt: &str, required: bool) -> Value {
    json!({"name": name, "aliases": [], "format": fmt, "required": required, "options": [], "ref_kind": null})
}

fn remove_alias(c: &Core, item_id: i64, alias: &str) -> Result<String, PgFail> {
    c.run(&format!("select core.remove_alias({}, {}, 'admin', {item_id}, {});", lit_str(&c.host), c.epoch, lit_str(alias)))
}

fn resolve(c: &Core, name: &str) -> Value {
    c.call(&format!("select core.resolve_project({})", lit_str(name)))
}

fn project_list(c: &Core, args: &[Value]) -> Value {
    c.call(&format!("select core.project_list({})", args.iter().map(|a| lit_v(Some(a))).collect::<Vec<_>>().join(", ")))
}

fn rj<T>(r: Result<T, PgFail>) -> Option<String> {
    reject(r)
}

fn s(v: &str) -> Option<String> {
    Some(v.to_owned())
}

fn n(times: usize, v: &str) -> Vec<Option<String>> {
    vec![s(v); times]
}

fn test_project_kind_requires_subkind(c: &Core, ck: &mut Checks) {
    let cases = [("project", None), ("project", Some("team")), ("task", Some("project")), ("project", Some("repo"))];
    let got: Vec<Option<String>> = cases.iter().map(|(k, sub)| fails(c, &insert_item_sql(k, *sub))).collect();
    let mut want = n(3, "items_subkind_check");
    want.push(None);
    ck.check_d(
        "test_project_kind_requires_subkind: subkind 없는 project·모르는 subkind·task 의 subkind 는 items_subkind_check, repo 는 통과",
        got == want,
        format!("{got:?}"),
    );
}

fn test_project_id_must_point_to_project(c: &Core, ck: &mut Checks) {
    let pr = insert_item(c, "project", Some("project"));
    let (t1, t2) = (insert_item(c, "task", None), insert_item(c, "task", None));
    let point = |row: i64, target: i64| c.run(&format!("update core.items set project_id = {target} where id = {row};"));
    let got: Vec<Option<String>> = [(t1, t2), (t1, t1), (pr, pr), (t1, 999999), (t1, pr)].iter().map(|(r, t)| rj(point(*r, *t))).collect();
    let mut want = n(4, "not_a_project");
    want.push(None);
    ck.check_d(
        "test_project_id_must_point_to_project: 할 일·자기 자신·없는 행은 not_a_project, 프로젝트 행은 통과",
        got == want,
        format!("{got:?}"),
    );
}

fn test_link_unique_and_no_self(c: &Core, ck: &mut Checks) {
    let (a, b) = (insert_item(c, "note", None), insert_item(c, "note", None));
    let link = |f: i64, t: i64, kind: &str| {
        format!(
            "insert into core.links (from_id, to_id, kind, created_by, occurred_at) values ({f}, {t}, {}, 'mybot', now());",
            lit_str(kind)
        )
    };
    let got: Vec<Option<String>> = [(a, b, "related"), (a, b, "related"), (a, a, "related"), (b, a, "nope"), (b, a, "related")]
        .iter()
        .map(|(f, t, k)| fails(c, &link(*f, *t, k)))
        .collect();
    ck.check_d(
        "test_link_unique_and_no_self: 같은 두 행·같은 종류 두 번은 유일 제약, 자기 자신은 links_check, 없는 종류는 외래 키",
        got == [None, s("links_from_id_to_id_kind_key"), s("links_check"), s("links_kind_fkey"), None],
        format!("{got:?}"),
    );
}

fn test_type_and_link_events_append_only(c: &Core, ck: &mut Checks) {
    let (a, b) = (insert_item(c, "note", None), insert_item(c, "note", None));
    c.run(&format!(
        "insert into core.types (name, kind, updated_by) values ('t-append', 'note', 'mybot');\
         insert into core.type_events (name, version, actor, definition) values ('t-append', 1, 'mybot', '{{}}');\
         insert into core.link_events (link_id, op, from_id, to_id, kind, actor, occurred_at) values (1, 'add', {a}, {b}, 'related', 'mybot', now());"
    ))
    .unwrap();
    let mut got = Vec::new();
    for t in ["core.type_events", "core.link_events"] {
        for sql in [format!("update {t} set actor = 'x'"), format!("delete from {t}"), format!("truncate {t}")] {
            got.push(rj(c.run(&(sql + ";"))));
        }
    }
    ck.check_d(
        "test_type_and_link_events_append_only: 틀·연결 기록은 고치기·지우기·비우기 모두 history_append_only",
        got == n(6, "history_append_only"),
        format!("{got:?}"),
    );
}

fn test_props_alias_canonicalized(c: &Core, ck: &mut Checks) {
    put_type(
        c,
        "session",
        "note",
        &[],
        &json!([]),
        &json!([with(&prop("date", "date", true), json!({"aliases": ["session_date", "날짜"]}))]),
        None,
    )
    .unwrap();
    let front = json!({"session_date": "2026-10-27", "type": "session"});
    let nt = o(c, "note", "세션", json!({"type": "session", "props": {"session_date": "2026-10-27"}, "raw_frontmatter": front}));
    let row = c.rows(&format!("select props, raw_frontmatter from core.items where id = {}", id(&nt)));
    let direct = c.call(&format!("select core.validate_props('session', {}::jsonb)", lit_str(&json!({"날짜": "2026-03-10"}).to_string())));
    ck.check_d(
        "test_props_alias_canonicalized: 별칭 키는 정식 이름으로 저장되고 원본 프론트매터에는 원래 키가 남음",
        row == json!([{"props": {"date": "2026-10-27"}, "raw_frontmatter": front}]) && direct == json!({"date": "2026-03-10"}),
        &row,
    );
}

fn test_props_unknown_key_rejected(c: &Core, ck: &mut Checks) {
    let before = c.counts();
    let bad = [json!({"date": "2026-10-27", "mood": "좋음"}), json!({"date": "2026-10-27", "session_date": "2026-10-28"})];
    let mut got: Vec<Option<String>> = bad.iter().map(|pp| rj(one(c, "note", "x", json!({"type": "session", "props": pp})))).collect();
    got.push(rj(one(c, "note", "x", json!({"props": {"date": "2026-10-27"}}))));
    ck.check_d(
        "test_props_unknown_key_rejected: 틀에 없는 키·한 칸을 두 이름으로·틀 없는 속성은 invalid_props, 행 수 그대로",
        got == n(3, "invalid_props") && c.counts() == before,
        format!("{got:?}"),
    );
}

fn test_required_means_nonempty(c: &Core, ck: &mut Checks) {
    let props = json!([prop("client", "text", true), with(&prop("channels", "multiselect", true), json!({"options": ["blog", "chat"]}))]);
    put_type(c, "hub", "project", &["client"], &json!([]), &props, None).unwrap();
    let bad = [
        json!({"client": "", "channels": ["blog"]}),
        json!({"client": "리본", "channels": []}),
        json!({"channels": ["blog"]}),
        json!({"client": null, "channels": ["blog"]}),
    ];
    let mut got: Vec<Option<String>> = bad
        .iter()
        .enumerate()
        .map(|(i, pp)| rj(project(c, &format!("허브 {i}"), json!({"subkind": "client", "type": "hub", "props": pp}))))
        .collect();
    got.push(rj(project(c, "허브 속성 없음", json!({"subkind": "client", "type": "hub"}))));
    let good = p(c, "허브", json!({"subkind": "client", "type": "hub", "props": {"client": "리본", "channels": ["blog"]}}));
    ck.check_d(
        "test_required_means_nonempty: 필수 칸이 빈 글자·빈 목록·없음·null 이면 invalid_props, 차 있으면 통과",
        got == n(5, "invalid_props") && good["kind"] == "project",
        format!("{got:?}"),
    );
}

fn test_required_rejects_blank_string(c: &Core, ck: &mut Checks) {
    put_type(c, "blank", "note", &[], &json!([]), &json!([prop("who", "text", true)]), None).unwrap();
    let got: Vec<Option<String>> =
        [" ", "   ", "\t", "\u{a0}\n "].iter().map(|v| rj(one(c, "note", "빈칸", json!({"type": "blank", "props": {"who": v}})))).collect();
    let kept = o(c, "note", "빈칸 아님", json!({"type": "blank", "props": {"who": " 리본 "}}));
    let row = c.rows(&format!("select props from core.items where id = {}", id(&kept)));
    ck.check_d(
        "test_required_rejects_blank_string: 필수 칸이 공백·탭·NBSP·줄바꿈뿐이면 invalid_props, 글자가 있으면 그대로 저장",
        got == n(4, "invalid_props") && row == json!([{"props": {"who": " 리본 "}}]),
        format!("{got:?} {row}"),
    );
}

fn test_props_format_and_options(c: &Core, ck: &mut Checks) {
    let (owner, memo) = (p(c, "형식 주인", json!({})), o(c, "note", "형식 메모", json!({})));
    let props = json!([
        prop("d", "date", false),
        prop("n", "number", false),
        with(&prop("s", "select", false), json!({"options": ["a", "b"]})),
        prop("u", "url", false),
        with(&prop("m", "multiselect", false), json!({"options": ["x"]})),
        prop("free", "multiselect", false),
        with(&prop("owner", "ref", false), json!({"ref_kind": "project"})),
    ]);
    put_type(c, "fmt", "note", &[], &json!([]), &props, None).unwrap();
    let bad = [
        json!({"d": "3/10"}),
        json!({"d": "2026-02-30"}),
        json!({"n": "3"}),
        json!({"s": "c"}),
        json!({"u": "ftp://x"}),
        json!({"m": ["y"]}),
        json!({"free": "x"}),
        json!({"owner": id(&memo)}),
        json!({"owner": 1.5}),
    ];
    let got: Vec<Option<String>> = bad.iter().map(|pp| rj(one(c, "note", "x", json!({"type": "fmt", "props": pp})))).collect();
    let good =
        json!({"d": "2026-03-10", "n": 3, "s": "a", "u": "https://example.com", "m": ["x"], "free": ["아무거나"], "owner": id(&owner)});
    let ok = c.call(&format!("select core.validate_props('fmt', {}::jsonb)", lit_str(&good.to_string())));
    ck.check_d(
        "test_props_format_and_options: 형식·선택지·가리키는 행 종류가 틀리면 invalid_props, 맞으면 그대로",
        got == n(bad.len(), "invalid_props") && ok == good,
        format!("{got:?}"),
    );
}

fn test_status_per_subkind(c: &Core, ck: &mut Checks) {
    let mut dev = common_statuses();
    dev.push(("운영중", "진행중"));
    put_type(c, "dev-project", "project", &["repo"], &statuses(&dev), &json!([]), None).unwrap();
    put_type(c, "project", "project", &["project"], &statuses(&common_statuses()), &json!([]), None).unwrap();
    let repo = p(c, "repo-a", json!({"subkind": "repo", "type": "dev-project", "status": "운영중"}));
    let got = [
        rj(project(c, "proj-a", json!({"type": "project", "status": "운영중"}))),
        rj(project(c, "repo-b", json!({"subkind": "repo", "type": "project"}))),
        rj(project(c, "plain", json!({"status": "운영중"}))),
    ];
    let stage = c.scalar("select core.status_stage('dev-project', '운영중')");
    let default = p(c, "proj-b", json!({"type": "project"}))["status"].clone();
    ck.check_d(
        "test_status_per_subkind: 운영중은 저장소 틀에서 통과(단계 진행중), 프로젝트 틀·틀 없음에서 invalid_status, 틀의 세부 종류가 다르면 invalid_change",
        repo["status"] == "운영중" && stage == "진행중" && got == [s("invalid_status"), s("invalid_change"), s("invalid_status")] && default == "계획중",
        format!("{got:?} {stage} {default}"),
    );
}

fn test_alias_case_space_collision(c: &Core, ck: &mut Checks) {
    let e = p(c, "Engram", json!({"aliases": ["엔그램"]}));
    let other = p(c, "Other", json!({}));
    let mut got: Vec<Option<String>> = [" engram", "ENGRAM", "엔그램 "].iter().map(|a| rj(add_alias(c, id(&other), a))).collect();
    got.push(rj(project(c, " engram ", json!({}))));
    let same_row = rj(add_alias(c, id(&e), "engram"));
    c.update(id(&e), 1, &json!({"title": "Engram Core"}), O).unwrap();
    let found: Vec<Value> = ["engram", " ENGRAM core", "엔그램"].iter().map(|nm| resolve(c, nm)).collect();
    ck.check_d(
        "test_alias_case_space_collision: 대소문자·앞뒤 공백만 다른 별칭과 이름은 alias_taken, 이름을 바꿔도 옛 이름으로 찾음",
        got == n(4, "alias_taken") && same_row.is_none() && found == vec![json!({"id": id(&e)}); 3],
        format!("{got:?} {found:?}"),
    );
}

fn test_alias_unicode_space_collision(c: &Core, ck: &mut Checks) {
    let (e, other) = (p(c, "Engram 코어", json!({})), p(c, "유니코드 다른 행", json!({})));
    let variants = [
        nfd("Engram 코어"),
        "Engram  코어".into(),
        "Engram\u{a0}코어".into(),
        "Engram\t코어".into(),
        "ENGRAM 코어".into(),
        " engram\u{3000}코어 ".into(),
    ];
    assert_ne!(variants[0], "Engram 코어");
    let taken: Vec<Option<String>> = variants.iter().map(|a| rj(add_alias(c, id(&other), a))).collect();
    let made: Vec<Option<String>> = variants.iter().map(|a| rj(project(c, a, json!({})))).collect();
    let found: Vec<Value> = variants.iter().map(|a| resolve(c, a)).collect();
    let nfd_row = p(c, &nfd("정규화 이름"), json!({"aliases": [nfd("정규화 별칭")]}));
    let stored = c.rows(&format!("select alias from core.aliases where item_id = {} order by alias", id(&nfd_row)));
    ck.check_d(
        "test_alias_unicode_space_collision: NFC·NFD, 겹친 공백, NBSP, 탭, 대소문자만 다른 이름은 alias_taken 이고 모두 같은 행으로 찾음, 이름·별칭은 NFC 로 저장",
        taken == made
            && taken == n(variants.len(), "alias_taken")
            && found == vec![json!({"id": id(&e)}); variants.len()]
            && nfd_row["title"] == "정규화 이름"
            && stored == json!([{"alias": "정규화 별칭"}, {"alias": "정규화 이름"}]),
        format!("{taken:?} {made:?} {found:?} {stored}"),
    );
}

fn test_alias_non_ascii_case_collision(c: &Core, ck: &mut Checks) {
    let (e, other) = (p(c, "Éclair 프로젝트", json!({})), p(c, "정렬 다른 행", json!({})));
    let taken = rj(add_alias(c, id(&other), "ÉCLAIR 프로젝트"));
    let found = resolve(c, "ÉCLAIR 프로젝트");
    ck.check_d(
        "test_alias_non_ascii_case_collision: ASCII 밖 대문자(É)만 다른 별칭도 alias_taken 이고 같은 행으로 찾음(lit() 의 정렬 \"C\" 에서도)",
        taken.as_deref() == Some("alias_taken") && found == json!({"id": id(&e)}),
        format!("{taken:?} {found}"),
    );
}

fn test_alias_remove(c: &Core, ck: &mut Checks) {
    let pr = id(&p(c, "별칭 지우기", json!({"aliases": ["지울 별칭"]})));
    let got = [rj(remove_alias(c, pr, "별칭 지우기")), rj(remove_alias(c, pr, " 지울 별칭")), rj(remove_alias(c, pr, "지울 별칭"))];
    ck.check_d(
        "test_alias_remove: 지금 이름은 못 지움(invalid_change), 별칭은 지워지고 두 번째는 not_found",
        got == [s("invalid_change"), None, s("not_found")] && resolve(c, "지울 별칭").get("id").is_none(),
        format!("{got:?}"),
    );
}

fn test_alias_events_recorded(c: &Core, ck: &mut Checks) {
    let pr = id(&p(c, "별칭 기록", json!({"aliases": ["기록 별칭"]})));
    add_alias(c, pr, "더한 별칭").unwrap();
    add_alias(c, pr, "더한 별칭").unwrap();
    remove_alias(c, pr, "기록 별칭").unwrap();
    c.update(pr, 1, &json!({"title": "별칭 기록 새 이름"}), O).unwrap();
    let rows = c.rows(&format!("select op, alias, actor from core.alias_events where item_id = {pr} order by id"));
    let got: Vec<Option<String>> =
        ["update core.alias_events set actor = 'x'", "delete from core.alias_events", "truncate core.alias_events"]
            .iter()
            .map(|sql| rj(c.run(&format!("{sql};"))))
            .collect();
    let ev = |op: &str, alias: &str, actor: &str| json!({"op": op, "alias": alias, "actor": actor});
    ck.check_d(
        "test_alias_events_recorded: 만들 때 이름·별칭, 더하기, 지우기, 이름 바꾸기가 별칭 기록에 남고(같은 별칭 다시 더하면 안 남음), 기록은 고치기·지우기·비우기 모두 history_append_only",
        rows == json!([
            ev("add", "별칭 기록", "admin"),
            ev("add", "기록 별칭", "admin"),
            ev("add", "더한 별칭", "admin"),
            ev("remove", "기록 별칭", "admin"),
            ev("add", "별칭 기록 새 이름", "mybot")
        ]) && got == n(3, "history_append_only"),
        format!("{rows} {got:?}"),
    );
}

fn test_capture_unknown_project_writes_nothing(c: &Core, ck: &mut Checks) {
    let before = c.counts();
    let got =
        rj(c.capture(&json!([{"kind": "note", "title": "먼저"}, {"kind": "task", "title": "x", "project": "없는 프로젝트"}]), &key(), O));
    ck.check_d(
        "test_capture_unknown_project_writes_nothing: 모르는 프로젝트 이름이면 unknown_project, 원문·항목·기록 행 수 그대로",
        got.as_deref() == Some("unknown_project") && c.counts() == before,
        format!("{got:?}"),
    );
}

fn test_capture_rejects_project(c: &Core, ck: &mut Checks) {
    let before = c.counts();
    let got =
        rj(c.capture(&json!([{"kind": "note", "title": "먼저"}, {"kind": "project", "subkind": "project", "title": "몰래"}]), &key(), O));
    ck.check_d(
        "test_capture_rejects_project: 남기기로 프로젝트 행을 만들면 project_via_capture, 원문·항목·기록 행 수 그대로",
        got.as_deref() == Some("project_via_capture") && c.counts() == before && resolve(c, "몰래").get("id").is_none(),
        format!("{got:?}"),
    );
}

fn test_create_project(c: &Core, ck: &mut Checks) {
    let area = p(c, "만들기 영역", json!({"subkind": "area"}));
    put_type(c, "만들기-틀", "project", &["project"], &json!([]), &json!([prop("owner", "text", true)]), None).unwrap();
    let args = json!({"type": "만들기-틀", "status": "진행중", "due": "2026-11-30", "summary": "요약", "aliases": ["만들기 별칭"], "parent": id(&area),
        "props": {"owner": "리본"}, "raw_frontmatter": {"type": "project", "x": null}, "source_path": "200. Work/만들기.md",
        "archive": {"original_folder": "200. Work"}, "source_key": key()});
    let first = create_project(c, "만들기", &args).unwrap();
    let again = create_project(c, "만들기", &args).unwrap();
    let reused = rj(create_project(c, "만들기 다름", &args));
    let head = &first["project"];
    let row = c.rows(&format!("select raw_frontmatter, source_path, original_folder from core.items where id = {}", id(head)));
    let fields = ["name", "subkind", "type", "status", "stage", "due", "summary", "props", "aliases"].map(|k| head[k].clone());
    ck.check_d(
        "test_create_project: 이름·세부 종류·틀·상태·마감·요약·별칭·부모·속성·원본·보관 칸으로 만들고, 같은 source_key 는 같은 결과(replayed), 다른 내용이면 source_key_reused",
        first["replayed"] == false
            && again == with(&first, json!({"replayed": true}))
            && reused.as_deref() == Some("source_key_reused")
            && fields == [json!("만들기"), json!("project"), json!("만들기-틀"), json!("진행중"), json!("진행중"), json!("2026-11-30"), json!("요약"), json!({"owner": "리본"}), json!(["만들기 별칭"])]
            && head["parent"]["id"] == id(&area)
            && row == json!([{"raw_frontmatter": {"type": "project", "x": null}, "source_path": "200. Work/만들기.md", "original_folder": "200. Work"}])
            && resolve(c, "만들기 별칭") == json!({"id": id(head)}),
        format!("{first} {again} {reused:?} {row}"),
    );
}

fn test_resolve_project_candidates(c: &Core, ck: &mut Checks) {
    for t in ["자동 A", "자동 B", "자동 C", "자동 D"] {
        p(c, t, json!({}));
    }
    let ga = p(c, "가계부", json!({"subkind": "area"}));
    let (many, rev, none) = (resolve(c, "자동"), resolve(c, "가계부 정리"), resolve(c, "zzz"));
    let cands = many["candidates"].as_array().cloned().unwrap_or_default();
    ck.check_d(
        "test_resolve_project_candidates: 이름·별칭에 서로 들어 있으면 후보, 많아야 3개, 없으면 빈 목록",
        cands.len() == 3
            && cands.iter().all(|x| x["name"].as_str().unwrap_or("").starts_with("자동 "))
            && rev == json!({"candidates": [{"id": id(&ga), "name": "가계부", "subkind": "area"}]})
            && none == json!({"candidates": []}),
        format!("{many} {rev} {none}"),
    );
}

fn test_parent_one_per_row(c: &Core, ck: &mut Checks) {
    let (area, p1, p2) =
        (id(&p(c, "영역 가", json!({"subkind": "area"}))), id(&p(c, "프로젝트 가", json!({}))), id(&p(c, "프로젝트 나", json!({}))));
    let t = id(&o(c, "task", "할 일", json!({})));
    let first = add_link(c, p1, area, "parent").unwrap();
    let again = add_link(c, p1, area, "parent").unwrap();
    let got = [
        rj(add_link(c, p1, p2, "parent")),
        rj(add_link(c, t, area, "parent")),
        rj(add_link(c, t, area, "mention")),
        rj(add_link(c, t, area, "nope")),
    ];
    remove_link(c, first).unwrap();
    let gone_twice = rj(remove_link(c, first));
    let moved = add_link(c, p1, p2, "parent").unwrap();
    let ops: Vec<Value> = c
        .rows(&format!("select op from core.link_events where from_id = {p1} order by received_at"))
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["op"].clone())
        .collect();
    ck.check_d(
        "test_parent_one_per_row: 부모는 하나(parent_exists), 같은 연결 다시 걸면 같은 id, 할 일의 부모·손으로 건 본문 언급·없는 종류는 invalid_link, 두 번 끊어도 그대로, 끊은 뒤에는 새 부모",
        again == first
            && got == [s("parent_exists"), s("invalid_link"), s("invalid_link"), s("invalid_link")]
            && gone_twice.is_none()
            && moved != first
            && ops == [json!("add"), json!("remove"), json!("add")],
        format!("{got:?} {gone_twice:?} {ops:?}"),
    );
}

fn test_small_validation_holes(c: &Core, ck: &mut Checks) {
    let pr = id(&p(c, "구멍 프로젝트", json!({})));
    let (a, b, t) =
        (id(&o(c, "note", "구멍 가", json!({}))), id(&o(c, "note", "구멍 나", json!({}))), id(&o(c, "task", "구멍 할 일", json!({}))));
    let link = add_link(c, a, b, "related").unwrap();
    remove_link(c, link).unwrap();
    let (again, never) = (rj(remove_link(c, link)), rj(remove_link(c, 999999999)));
    let events = c.scalar(&format!("select count(*) from core.link_events where link_id = {link}"));
    let bad = [
        rj(create_project(c, "구멍 별칭", &json!({"aliases": [5]}))),
        rj(one(c, "note", "구멍 별칭 메모", json!({"aliases": ["구멍 글자", 7]}))),
        rj(put_type(c, "구멍-별칭", "note", &[], &json!([]), &json!([with(&prop("x", "text", false), json!({"aliases": [5]}))]), None)),
        rj(put_type(c, "구멍-선택", "note", &[], &json!([]), &json!([with(&prop("x", "select", false), json!({"options": [1]}))]), None)),
        rj(put_type(c, "구멍-참조", "note", &[], &json!([]), &json!([with(&prop("x", "ref", false), json!({"ref_kind": "nope"}))]), None)),
        rj(c.update(t, 1, &json!({"project": pr}), O)),
        rj(one(c, "task", "구멍 숫자 프로젝트", json!({"project": pr}))),
    ];
    let mut want = n(2, "invalid_change");
    want.extend(n(3, "invalid_type"));
    want.extend(n(2, "invalid_change"));
    ck.check_d(
        "test_small_validation_holes: 끊긴 연결을 또 끊으면 그대로(없던 id 는 not_found), 글자 아닌 별칭은 invalid_change, 틀의 별칭·선택지가 글자가 아니거나 ref_kind 가 없는 종류면 invalid_type, project 에 숫자를 주면 invalid_change",
        again.is_none() && never.as_deref() == Some("not_found") && events == "2" && bad.to_vec() == want,
        format!("{again:?} {never:?} {events} {bad:?}"),
    );
}

fn test_parent_unique_in_table(c: &Core, ck: &mut Checks) {
    let [a, b, d] = ["A", "B", "C"].map(|x| id(&p(c, &format!("부모 색인 {x}"), json!({}))));
    let put = |t: i64| {
        format!("insert into core.links (from_id, to_id, kind, created_by, occurred_at) values ({a}, {t}, 'parent', 'mybot', now());")
    };
    let got = [fails(c, &put(b)), fails(c, &put(d))];
    ck.check_d(
        "test_parent_unique_in_table: 함수를 거치지 않고 표에 바로 넣어도 부모 연결은 행마다 하나(links_one_parent)",
        got == [None, s("links_one_parent")],
        format!("{got:?}"),
    );
}

fn test_parent_cycle_rejected(c: &Core, ck: &mut Checks) {
    let [a, b, d] = ["A", "B", "C"].map(|x| id(&p(c, &format!("고리 {x}"), json!({}))));
    add_link(c, a, b, "parent").unwrap();
    add_link(c, b, d, "parent").unwrap();
    let [x, y] = ["X", "Y"].map(|v| id(&p(c, &format!("짝 {v}"), json!({}))));
    add_link(c, x, y, "parent").unwrap();
    let got = [rj(add_link(c, d, a, "parent")), rj(add_link(c, y, x, "parent")), rj(add_link(c, a, a, "related"))];
    ck.check_d(
        "test_parent_cycle_rejected: 부모 고리(세 단계·두 단계)는 link_cycle, 자기 자신 연결은 invalid_link",
        got == [s("link_cycle"), s("link_cycle"), s("invalid_link")],
        format!("{got:?}"),
    );
}

fn test_project_status_as_of_past_day(c: &Core, ck: &mut Checks) {
    let pr = id(&p(c, "R1 프로젝트", json!({"status": "진행중", "day": "2026-03-20", "occurred_at": kst(D0, "09:00")})));
    c.update(pr, 1, &json!({"status": "보류", "day": "2026-03-31"}), at(&kst(D1, "10:00"))).unwrap();
    let at_ = |cut: &str| c.rows(&format!("select status, day from core.state_at({}::timestamptz) where id = {pr}", lit_str(cut)));
    let (past, now) = (at_(&kst(D1, "00:00")), at_("infinity"));
    ck.check_d(
        "test_project_status_as_of_past_day: 3/11 에 바꾼 상태·마감이 3/10 보기에는 이전 값",
        past == json!([{"status": "진행중", "day": "2026-03-20"}]) && now == json!([{"status": "보류", "day": "2026-03-31"}]),
        format!("{past} {now}"),
    );
}

fn mentions(c: &Core, from: i64) -> Vec<i64> {
    let mut v: Vec<i64> = c
        .rows(&format!("select to_id from core.links where from_id = {from} and kind = 'mention'"))
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["to_id"].as_i64().unwrap())
        .collect();
    v.sort();
    v
}

fn test_body_mentions_synced(c: &Core, ck: &mut Checks) {
    let target = id(&o(c, "task", "언급 대상", json!({})));
    let nt = id(&o(c, "note", "언급", json!({"body": format!("[[#{target}]] 와 [[#999999]] 와 [[#{target}]]")})));
    let links = || c.rows(&format!("select to_id from core.links where from_id = {nt} and kind = 'mention'"));
    let first = links();
    c.update(nt, 1, &json!({"body": format!("지움 [[#{nt}]]")}), O).unwrap();
    let ops: Vec<Value> = c
        .rows(&format!("select op from core.link_events where from_id = {nt} order by received_at"))
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["op"].clone())
        .collect();
    ck.check_d(
        "test_body_mentions_synced: 본문의 [[#id]] 는 본문 언급 연결 하나(없는 id·자기 자신 제외), 지우면 연결도 지워지고 기록에 add·remove",
        first == json!([{"to_id": target}]) && links() == json!([]) && ops == [json!("add"), json!("remove")],
        format!("{first} {ops:?}"),
    );
}

fn test_body_names_become_mentions(c: &Core, ck: &mut Checks) {
    let target = id(&o(c, "note", "서울 맛집 모음", json!({})));
    let named = id(&o(c, "task", "별칭 대상", json!({})));
    add_alias(c, named, "짧은 이름").unwrap();
    o(c, "note", "겹치는 이름", json!({}));
    o(c, "note", "겹치는 이름", json!({}));
    let body = "[[서울 맛집 모음]] 그리고 [[짧은 이름|보이는 글]]\n[[없는 이름]] [[겹치는 이름]] [[본문 잇기]]\n`[[서울 맛집 모음]]`\n![[서울 맛집 모음]]\n```dataview\n[[겹치는 이름]]\n```";
    let nt = id(&o(c, "note", "본문 잇기", json!({"body": body})));
    let mut want = vec![target, named];
    want.sort();
    ck.check_d(
        "test_body_names_become_mentions: [[이름]] 과 별칭은 잇고, 없거나 겹치거나 자기 자신이거나 코드·첨부 안이면 잇지 않는다",
        mentions(c, nt) == want,
        format!("{:?}", mentions(c, nt)),
    );
    let only = id(&o(c, "note", "제목 표기", json!({"body": "[[서울 맛집 모음#추천]]"})));
    ck.check_d(
        "test_body_names_become_mentions: [[이름#제목]] 도 그 노트로 잇는다",
        mentions(c, only) == [target],
        format!("{:?}", mentions(c, only)),
    );
    c.update(nt, 1, &json!({"body": "[[없는 이름]]"}), O).unwrap();
    ck.check_d(
        "test_body_names_become_mentions: 본문에서 지우면 연결도 사라진다",
        mentions(c, nt).is_empty(),
        format!("{:?}", mentions(c, nt)),
    );
    let pair = id(&o(c, "note", "이미 관련", json!({})));
    c.run(&format!("select core.add_link({}, {}, 'admin', {pair}, {target}, 'related', '{{}}', null);", lit_str(&c.host), c.epoch))
        .unwrap();
    c.update(pair, 1, &json!({"body": "[[서울 맛집 모음]]"}), O).unwrap();
    ck.check_d(
        "test_body_names_become_mentions: 이미 관련으로 이어진 짝은 다시 잇지 않는다",
        mentions(c, pair).is_empty(),
        format!("{:?}", mentions(c, pair)),
    );
}

fn test_new_title_links_older_bodies(c: &Core, ck: &mut Checks) {
    let nt = id(&o(c, "note", "먼저 쓴 글", json!({"body": "[[나중 노트]] 와 [[바뀔 이름]] 그리고 `[[코드 안 이름]]`"})));
    let links = || mentions(c, nt);
    ck.check_d("test_new_title_links_older_bodies: 대상이 없으면 연결이 없다", links().is_empty(), format!("{:?}", links()));
    let later = id(&o(c, "note", "나중 노트", json!({})));
    ck.check_d(
        "test_new_title_links_older_bodies: 그 제목의 노트가 생기면 먼저 쓴 글이 이어진다",
        links() == [later],
        format!("{:?}", links()),
    );
    let other = id(&o(c, "note", "다른 이름", json!({})));
    c.update(other, 1, &json!({"title": "바뀔 이름"}), O).unwrap();
    let mut both = vec![later, other];
    both.sort();
    ck.check_d("test_new_title_links_older_bodies: 제목을 바꿔 이름이 맞아도 이어진다", links() == both, format!("{:?}", links()));
    c.update(other, 2, &json!({"title": "또 다른 이름"}), O).unwrap();
    ck.check_d(
        "test_new_title_links_older_bodies: 제목을 또 바꿔도 [[옛 제목]] 은 그대로 이어진다(옛 제목이 별칭으로 남는다)",
        links() == both && aliases(c, other) == ["바뀔 이름"],
        format!("{:?} {:?}", links(), aliases(c, other)),
    );
    o(c, "note", "나중 노트", json!({}));
    ck.check_d(
        "test_new_title_links_older_bodies: 같은 이름이 또 생기면 어느 쪽인지 몰라 끊긴다",
        links() == [other],
        format!("{:?}", links()),
    );
    o(c, "note", "코드 안 이름", json!({}));
    ck.check_d("test_new_title_links_older_bodies: 코드 안의 이름은 잇지 않는다", links() == [other], format!("{:?}", links()));
}

fn aliases(c: &Core, item: i64) -> Vec<String> {
    c.rows(&format!("select alias from core.aliases where item_id = {item} order by alias collate \"C\""))
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["alias"].as_str().unwrap().to_owned())
        .collect()
}

fn test_path_and_table_links(c: &Core, ck: &mut Checks) {
    let book = id(&o(c, "note", "경로 끝 책", json!({})));
    let shop = id(&o(c, "note", "경로 끝 가게", json!({})));
    let full = id(&o(c, "note", "가/나", json!({})));
    let body = "[[자료/책장/경로 끝 책]] [[../업체/경로 끝 가게#메뉴]]\n| 칸 | [[경로 끝 책\\|별칭]] |\n[[가/나]] [[없는/경로 끝 없음]]";
    let nt = id(&o(c, "note", "경로 링크 글", json!({"body": body})));
    let mut want = vec![book, shop, full];
    want.sort();
    ck.check_d(
        "test_path_and_table_links: 폴더 경로 링크는 마지막 조각으로, 표 안 [[이름\\|별칭]] 은 \\ 를 떼고 잇는다. 이름 그대로 있으면 그쪽",
        mentions(c, nt) == want,
        format!("{:?}", mentions(c, nt)),
    );
    let later = id(&o(c, "note", "경로 끝 없음", json!({})));
    want.push(later);
    want.sort();
    ck.check_d(
        "test_path_and_table_links: 경로 링크가 가리키는 제목의 노트가 나중에 생겨도 이어진다",
        mentions(c, nt) == want,
        format!("{:?}", mentions(c, nt)),
    );
}

fn test_rename_keeps_links(c: &Core, ck: &mut Checks) {
    let target = id(&o(c, "note", "이름 바뀔 노트", json!({})));
    let unref = id(&o(c, "note", "아무도 안 부르는 노트", json!({})));
    let nt = id(&o(c, "note", "부르는 글", json!({"body": "[[이름 바뀔 노트|보임]] 과 [[폴더/이름 바뀔 노트]]"})));
    c.update(target, 1, &json!({"title": "새 이름 노트"}), O).unwrap();
    c.update(unref, 1, &json!({"title": "안 불린 새 이름"}), O).unwrap();
    let ev =
        c.scalar(&format!("select count(*) from core.alias_events where item_id = {target} and op = 'add' and alias = '이름 바뀔 노트'"));
    ck.check_d(
        "test_rename_keeps_links: 이름을 바꿔도 [[옛 제목]] 링크가 남고 옛 제목은 별칭(기록 포함), 부르는 글이 없으면 별칭을 남기지 않는다",
        mentions(c, nt) == [target] && aliases(c, target) == ["이름 바뀔 노트"] && aliases(c, unref).is_empty() && ev == "1",
        format!("{:?} {:?} {:?} {ev:?}", mentions(c, nt), aliases(c, target), aliases(c, unref)),
    );
    let twin_a = id(&o(c, "note", "쌍둥이 제목", json!({})));
    o(c, "note", "쌍둥이 제목", json!({}));
    o(c, "note", "쌍둥이 부르는 글", json!({"body": "[[쌍둥이 제목]]"}));
    c.update(twin_a, 1, &json!({"title": "쌍둥이 하나"}), O).unwrap();
    ck.check_d(
        "test_rename_keeps_links: 같은 제목의 다른 노트가 남아 있으면 옛 제목을 별칭으로 남기지 않는다",
        aliases(c, twin_a).is_empty(),
        format!("{:?}", aliases(c, twin_a)),
    );
    c.update(target, 2, &json!({"title": "이름 바뀔 노트"}), O).unwrap();
    c.update(target, 3, &json!({"title": "세 번째 이름"}), O).unwrap();
    ck.check_d(
        "test_rename_keeps_links: 옛 제목으로 되돌렸다 다시 바꿔도 링크가 남는다",
        mentions(c, nt) == [target],
        format!("{:?} {:?}", mentions(c, nt), aliases(c, target)),
    );
}

fn test_backlink_context(c: &Core, ck: &mut Checks) {
    let target = id(&o(c, "note", "문맥 대상", json!({})));
    add_alias(c, target, "문맥 별명").unwrap();
    let by_name = id(&o(
        c,
        "note",
        "문맥 부르는 글",
        json!({"body": "첫 줄\n```\n[[문맥 대상]] 코드 안\n```\n- 회의에서 [[문맥 대상#절|이것]] 을 정함\n[[문맥 대상]] 둘째"}),
    ));
    let by_path = id(&o(c, "note", "문맥 경로 글", json!({"body": "앞\n볼트에서 [[자료/문맥 별명]] 가져옴"})));
    let by_num = id(&o(c, "note", "문맥 번호 글", json!({"body": format!("번호로 [[#{target}]] 부름")})));
    let plain = id(&o(c, "task", "문맥 없는 일", json!({})));
    add_link(c, plain, target, "source").unwrap();
    let got = c.call(&format!("select core.links_of({target})"));
    let ctx = |from: i64| got["in"].as_array().unwrap().iter().find(|x| x["item"]["id"] == json!(from)).cloned().unwrap_or(Value::Null);
    let one = |t: &str, h: (usize, usize)| json!({"text": t, "hits": [[h.0, h.1]]});
    ck.check_d(
        "test_backlink_context: 들어오는 연결에 상대 본문에서 이 노트를 부른 블록들(코드 울타리 밖, 별칭, 경로, #번호 포함)을 ctx 로, \
         부른 곳의 수를 ctx_count 로. 목록 항목은 그 항목만, 문단은 빈 줄까지, 부른 곳이 없으면 둘 다 없음",
        ctx(by_name)["ctx"] == json!([one("- 회의에서 [[문맥 대상#절|이것]] 을 정함", (7, 21)), one("[[문맥 대상]] 둘째", (0, 9))])
            && ctx(by_name)["ctx_count"] == json!(2)
            && ctx(by_path)["ctx"] == json!([one("앞\n볼트에서 [[자료/문맥 별명]] 가져옴", (7, 19))])
            && ctx(by_num)["ctx"] == json!([one(&format!("번호로 [[#{target}]] 부름"), (4, 4 + 5 + target.to_string().chars().count()))])
            && ctx(plain).get("ctx").is_none()
            && ctx(plain).get("ctx_count").is_none()
            && got["out"].as_array().unwrap().iter().all(|x| x.get("ctx").is_none()),
        &got,
    );
}

fn test_backlink_day(c: &Core, ck: &mut Checks) {
    let target = id(&o(c, "note", "날짜 대상", json!({"body": "[[날짜 나가는 글]]"})));
    let dated = id(&o(c, "note", "날짜 있는 글", json!({"day": "2026-12-14", "body": "[[날짜 대상]]"})));
    // 노트는 날짜를 주지 않으면 만든 날이 들어간다. 날짜 없는 항목은 할 일로 본다
    let plain = id(&o(c, "task", "날짜 없는 일", json!({"body": "[[날짜 대상]]"})));
    o(c, "note", "날짜 나가는 글", json!({"day": "2026-12-13"}));
    let got = c.call(&format!("select core.links_of({target})"));
    let of = |from: i64| got["in"].as_array().unwrap().iter().find(|x| x["item"]["id"] == json!(from)).cloned().unwrap_or(Value::Null);
    ck.check_d(
        "test_backlink_day: 들어오는 연결에 상대 항목의 날짜(day). 날짜 없는 항목과 나가는 연결에는 칸이 없음",
        of(dated)["day"] == json!("2026-12-14")
            && of(plain).is_object()
            && of(plain).get("day").is_none()
            && got["out"].as_array().unwrap().len() == 1
            && got["out"].as_array().unwrap().iter().all(|x| x.get("day").is_none()),
        &got,
    );
}

fn test_backlink_blocks(c: &Core, ck: &mut Checks) {
    let target = id(&o(c, "note", "블록 대상", json!({})));
    let body = "앞 글\n\n# 머리 [[블록 대상]]\n첫 문단 한 줄\n둘째 줄 [[블록 대상]] 있음\n\n- 위 항목 [[블록 대상]]\n  - 아래 [[블록 대상]]\n    - 더 아래\n- 다른 항목\n\n\
                ```\n[[블록 대상]] 코드\n```\n\n[[블록 대상|별칭]] 셋째 문단\n[[블록 대상]] 같은 문단 다시\n\n마지막 [[블록 대상]]";
    let many = id(&o(c, "note", "블록 여럿 글", json!({"body": body})));
    let long = format!("{} [[블록 대상]] {}", "가".repeat(400), "나".repeat(400));
    let far = id(&o(c, "note", "블록 긴 글", json!({"body": long})));
    let got = c.call(&format!("select core.links_of({target})"));
    let ctx = |from: i64| got["in"].as_array().unwrap().iter().find(|x| x["item"]["id"] == json!(from)).cloned().unwrap_or(Value::Null);
    let texts: Vec<Value> = ctx(many)["ctx"].as_array().map(|a| a.iter().map(|b| b["text"].clone()).collect()).unwrap_or_default();
    // 모든 hits 는 그 블록 글에서 [[ ]] 를 가리킨다(글자 수로 센 자리)
    let aimed = |x: &Value| {
        x["ctx"].as_array().is_some_and(|a| {
            a.iter().all(|b| {
                let t: Vec<char> = b["text"].as_str().unwrap().chars().collect();
                b["hits"].as_array().is_some_and(|h| {
                    !h.is_empty()
                        && h.iter().all(|r| {
                            let (s, e) = (r[0].as_u64().unwrap() as usize, r[1].as_u64().unwrap() as usize);
                            e <= t.len() && t[s..e].iter().collect::<String>().starts_with("[[블록 대상")
                        })
                })
            })
        })
    };
    ck.check_d(
        "test_backlink_blocks: 제목 줄은 그 줄만, 문단은 빈 줄과 제목 사이 덩어리, 목록 항목은 하위 항목까지, 코드 울타리 안은 건너뛰고, \
         같은 블록은 한 번, 3곳까지 주고 ctx_count 는 모든 곳의 수",
        texts
            == [
                json!("# 머리 [[블록 대상]]"),
                json!("첫 문단 한 줄\n둘째 줄 [[블록 대상]] 있음"),
                json!("- 위 항목 [[블록 대상]]\n  - 아래 [[블록 대상]]\n    - 더 아래"),
            ]
            && ctx(many)["ctx"][2]["hits"] == json!([[7, 16], [24, 33]])
            && ctx(many)["ctx_count"] == json!(5)
            && aimed(&ctx(many)),
        &got,
    );
    let t = ctx(far)["ctx"][0]["text"].as_str().unwrap_or("").to_owned();
    ck.check_d(
        "test_backlink_blocks: 300자가 넘는 블록은 부른 곳을 가운데 두고 잘라 앞뒤에 말줄임표",
        t.starts_with('…') && t.ends_with('…') && t.chars().count() == 302 && t.contains(" [[블록 대상]] ") && aimed(&ctx(far)),
        &got,
    );
}

fn test_backlink_block_edges(c: &Core, ck: &mut Checks) {
    let target = id(&o(c, "note", "가장자리 대상", json!({})));
    let r = "[[가장자리 대상]]";
    let note = |title: &str, body: String| id(&o(c, "note", title, json!({"body": body})));
    let crlf = note("가장자리 CRLF", format!("첫 줄 {r}\r\n둘째 줄\r\n\r\n딴 문단\r\n"));
    let tab_blank = note("가장자리 탭 빈 줄", format!("가 {r}\n\t \n나"));
    let tab_child = note("가장자리 탭 하위", format!("  - 부모 {r}\n\t- 자식\n- 다른"));
    let tab_parent = note("가장자리 탭 부모", format!("\t- 탭 부모 {r}\n  - 두 칸은 더 얕음\n\t\t- 더 깊음"));
    let emoji = note("가장자리 이모지", format!("👍🏽 {r} 좋아"));
    let rule = note("가장자리 수평선", format!("앞 문단\n---\n뒤 문단 {r}"));
    let first = note("가장자리 앞 부름", format!("{r} {} {r} {}", "가".repeat(400), "나".repeat(400)));
    let both = note("가장자리 둘 부름", format!("{} {r} 다 {r} {}", "가".repeat(400), "나".repeat(400)));
    let got = c.call(&format!("select core.links_of({target})"));
    let ctx = |from: i64| got["in"].as_array().unwrap().iter().find(|x| x["item"]["id"] == json!(from)).cloned().unwrap_or(Value::Null);
    let text = |from: i64| ctx(from)["ctx"][0]["text"].clone();
    let hits = |from: i64| ctx(from)["ctx"][0]["hits"].clone();
    let sliced = |from: i64| -> Vec<String> {
        let t: Vec<char> = text(from).as_str().unwrap_or("").chars().collect();
        hits(from)
            .as_array()
            .map(|h| h.iter().map(|x| t[x[0].as_u64().unwrap() as usize..x[1].as_u64().unwrap() as usize].iter().collect()).collect())
            .unwrap_or_default()
    };
    ck.check_d(
        "test_backlink_block_edges: CRLF 의 \\r 은 떼고 빈 줄로 문단을 나누며, 탭과 빈칸만 있는 줄도 빈 줄이다",
        text(crlf) == json!(format!("첫 줄 {r}\n둘째 줄")) && hits(crlf) == json!([[4, 15]]) && text(tab_blank) == json!(format!("가 {r}")),
        &got,
    );
    ck.check_d(
        "test_backlink_block_edges: 탭 들여쓰기는 화면(mdhtml tab_width)처럼 4칸 탭 자리로 센다",
        text(tab_child) == json!(format!("  - 부모 {r}\n\t- 자식"))
            && text(tab_parent) == json!(format!("\t- 탭 부모 {r}"))
            && ctx(tab_parent)["ctx_count"] == json!(1),
        &got,
    );
    ck.check_d(
        "test_backlink_block_edges: 이모지(두 글자짜리 포함) 뒤의 자리도 글자 수로 맞고, 수평선은 문단을 나눈다",
        hits(emoji) == json!([[3, 14]]) && sliced(emoji) == [r] && text(rule) == json!(format!("뒤 문단 {r}")),
        &got,
    );
    ck.check_d(
        "test_backlink_block_edges: 300자가 넘는 블록은 처음 부른 곳 둘레만 남기고, 잘린 창 밖의 부른 곳은 hits 에서 뺀다. 창 안이면 둘 다",
        hits(first) == json!([[0, 11]])
            && text(first).as_str().is_some_and(|t| t.chars().count() == 301 && !t.starts_with('…') && t.ends_with('…'))
            && sliced(both) == [r, r],
        &got,
    );
}

fn test_name_find(c: &Core, ck: &mut Checks) {
    let a = id(&o(c, "note", "이름찾기 노트", json!({"body": "첫 줄\n둘째 줄"})));
    let b = id(&o(c, "note", "앞에 이름찾기 노트 둘", json!({})));
    let gone = id(&o(c, "task", "이름찾기 취소한 일", json!({})));
    c.update(gone, 1, &json!({"status": "cancelled"}), O).unwrap();
    add_alias(c, b, "이름찾기 별명").unwrap();
    // 노트보다 나중에 만든 할 일 둘: 앞이 같은 것, 제목이 똑같은 것
    let (later, same) = (id(&o(c, "task", "이름찾기 할 일", json!({}))), id(&o(c, "task", "이름찾기", json!({}))));
    let ids = |v: Value| v.as_array().unwrap().iter().map(|r| r["id"].as_i64().unwrap()).collect::<Vec<_>>();
    let rows = c.call("select core.name_find('이름찾기', 10, false)");
    let fuzzy = ids(rows.clone());
    let exact = ids(c.call("select core.name_find('폴더/이름찾기 노트', 5, true)"));
    let alias = ids(c.call("select core.name_find('이름찾기 별명', 5, true)"));
    let none = c.call("select core.name_find('이름찾기 없음', 5, true)");
    ck.check_d(
        "test_name_find: 제목 찾기는 같은 제목이 맨 위, 그 아래는 노트가 할 일보다 먼저(앞이 같은 것부터), 취소한 것은 빼고, 별칭도 찾는다. \
         줄에 본문과 프로젝트 칸이 있다. exact 는 [[이름]] 규칙(경로의 마지막 조각, 별칭)이고 그 칸이 없다",
        fuzzy == [same, a, b, later]
            && rows[1]["body"] == "첫 줄\n둘째 줄"
            && rows[1]["project"].is_null()
            && rows[1].as_object().unwrap().contains_key("project")
            && c.call("select core.name_find('이름찾기 노트', 5, true)") == json!([{"id": a, "kind": "note", "title": "이름찾기 노트"}])
            && exact == [a]
            && alias == [b]
            && none == json!([]),
        format!("{rows} {exact:?} {alias:?} {none}"),
    );
}

fn test_same_name_pick(c: &Core, ck: &mut Checks) {
    let pj = id(&p(c, "겹이름 가게", json!({})));
    let note = id(&o(c, "note", "겹이름 가게", json!({})));
    let (n1, n2) = (id(&o(c, "note", "겹이름 둘", json!({}))), id(&o(c, "note", "겹이름 둘", json!({}))));
    let (task_pj, task) = (id(&p(c, "겹이름 일감", json!({}))), id(&o(c, "task", "겹이름 일감", json!({}))));
    let (m1, m2, m_pj) =
        (id(&o(c, "note", "겹이름 셋", json!({}))), id(&o(c, "note", "겹이름 셋", json!({}))), id(&p(c, "겹이름 셋", json!({}))));
    let caller = id(&o(
        c,
        "note",
        "겹이름 부르는 글",
        json!({"body": "[[겹이름 가게]] [[폴더/겹이름 가게]] [[겹이름 둘]] [[겹이름 일감]] [[겹이름 셋]]"}),
    ));
    let found = |q: &str| c.call(&format!("select core.name_find({}, 5, true)", lit_str(q)));
    let ids = |v: Value| v.as_array().unwrap().iter().map(|r| r["id"].as_i64().unwrap()).collect::<Vec<_>>();
    let (one, leaf, two) = (ids(found("겹이름 가게")), ids(found("폴더/겹이름 가게")), ids(found("겹이름 둘")));
    let (no_note, three) = (ids(found("겹이름 일감")), ids(found("겹이름 셋")));
    let linked = mentions(c, caller);
    ck.check_d(
        "test_same_name_pick: 프로젝트와 노트가 같은 이름이면 저장한 연결과 이름 찾기(exact)가 노트로(경로 링크도), 같은 이름 노트가 없으면(할 일과 겹침) 프로젝트로. 노트가 둘 이상이면 프로젝트가 있어도 안 잇는다",
        linked == [note, task_pj] && one == [note] && leaf == [note] && two == [n1, n2] && no_note == [task_pj] && three == [m1, m2, m_pj] && note != pj && task != task_pj,
        format!("{linked:?} {one:?} {leaf:?} {two:?} {no_note:?} {three:?}"),
    );
}

fn test_unlinked_mentions(c: &Core, ck: &mut Checks) {
    let target = id(&o(c, "note", "미연결 대상 노트", json!({})));
    add_alias(c, target, "미연결별칭").unwrap();
    add_alias(c, target, "대상").unwrap();
    let plain = id(&o(c, "note", "미연결 글 하나", json!({"body": "머리\n오늘 미연결 대상 노트 를 읽었다\n끝"})));
    let by_alias = id(&o(c, "task", "미연결 글 둘", json!({"body": "별칭으로 미연결별칭 부름"})));
    let code = id(&o(c, "note", "미연결 글 셋", json!({"body": "`미연결 대상 노트`\n```\n미연결 대상 노트\n```"})));
    let linked = id(&o(c, "note", "미연결 글 넷", json!({"body": "[[미연결 대상 노트]] 그리고 미연결 대상 노트"})));
    let gone = id(&o(c, "task", "미연결 글 다섯", json!({"body": "미연결 대상 노트 확인"})));
    c.update(gone, 1, &json!({"status": "cancelled"}), O).unwrap();
    let short = id(&o(c, "note", "미연결 글 여섯", json!({"body": "대상 만 적음"})));
    let got = c.call(&format!("select core.unlinked_mentions({target}, 20)"));
    let rows = got.as_array().unwrap();
    let ids: Vec<i64> = rows.iter().map(|r| r["id"].as_i64().unwrap()).collect();
    let row = |i: i64| rows.iter().find(|r| r["id"] == i).cloned().unwrap_or(Value::Null);
    let one = c.call(&format!("select core.unlinked_mentions({target}, 1)"));
    ck.check_d(
        "test_unlinked_mentions: 제목과 3글자 이상 별칭을 본문에 링크 없이 적은 글만, 코드와 이미 이은 글과 취소한 일은 빼고, 부른 줄을 ctx 로",
        ids.len() == 2
            && ids.contains(&plain)
            && ids.contains(&by_alias)
            && ![code, linked, gone, short, target].iter().any(|x| ids.contains(x))
            && row(plain)["ctx"] == json!("오늘 미연결 대상 노트 를 읽었다")
            && row(plain)["name"] == json!("미연결 대상 노트")
            && row(plain)["version"] == json!(1)
            && row(by_alias)["name"] == json!("미연결별칭")
            && one.as_array().map(Vec::len) == Some(1),
        &got,
    );
}

fn test_relink_all(c: &Core, ck: &mut Checks) {
    // 규칙을 바꾸기 전에 쓴 글처럼: 연결 없이 본문만 있는 글, 이름을 바꾸고 별칭을 남기지 않은 노트
    let book = id(&o(c, "note", "다시 잇기 책", json!({})));
    let moved = id(&o(c, "note", "다시 잇기 옛 이름", json!({})));
    let nt = id(&o(c, "note", "다시 잇기 글", json!({"body": "[[A/B/다시 잇기 책]] [[다시 잇기 옛 이름]]"})));
    c.update(moved, 1, &json!({"title": "다시 잇기 새 이름"}), O).unwrap();
    c.run(&format!("delete from core.aliases where item_id = {moved}; delete from core.links where from_id = {nt};")).unwrap();
    let got = c.call("select core.relink_all('relink-test')");
    let again = c.call("select core.relink_all('relink-test')");
    let mut want = vec![book, moved];
    want.sort();
    ck.check_d(
        "test_relink_all: 옛 글의 경로 링크와 옛 제목 링크를 다시 잇고(더하기만), 두 번 돌리면 할 일이 없다",
        mentions(c, nt) == want
            && aliases(c, moved) == ["다시 잇기 옛 이름"]
            && got["aliases"].as_i64() >= Some(1)
            && got["links"].as_i64() >= Some(2)
            && again == json!({"aliases": 0, "links": 0}),
        format!("{:?} {got} {again}", mentions(c, nt)),
    );
}

fn test_mention_ascii_digits_only(c: &Core, ck: &mut Checks) {
    let target = id(&o(c, "task", "숫자 대상", json!({})));
    let wide = id(&o(c, "note", "전각 숫자", json!({"body": "[[#１]] [[#٣]]"})));
    // lit() 글자는 정렬 "C" 라서 \d 가 ASCII 숫자만 맞는다. 맨 글자로도 넣어 DB 기본 정렬 길을 본다.
    let raw = json!([{"kind": "note", "title": "전각 숫자 맨 글자", "body": "[[#１]] [[#٣]]"}]).to_string();
    let bare =
        fails(c, &format!("select core.capture('{}', {}, 'mybot', '{}', 'user', '원문', '{raw}'::jsonb, null);", c.host, c.epoch, key()));
    let plain = id(&o(c, "note", "숫자 언급", json!({"body": format!("[[#{target}]]")})));
    let links = |i: i64| c.rows(&format!("select to_id from core.links where from_id = {i} and kind = 'mention'"));
    let bare_links = c.rows("select l.to_id from core.links l join core.items i on i.id = l.from_id where i.title = '전각 숫자 맨 글자'");
    ck.check_d(
        "test_mention_ascii_digits_only: [[#１]]·[[#٣]] 는 어느 정렬로 들어와도 연결도 오류도 없고, [[#<id>]] 는 본문 언급 연결",
        bare.is_none() && links(wide) == json!([]) && bare_links == json!([]) && links(plain) == json!([{"to_id": target}]),
        format!("{bare:?}"),
    );
}

fn test_update_item_project(c: &Core, ck: &mut Checks) {
    let (p1, p2) = (id(&p(c, "옮기기 1", json!({"aliases": ["move-one"]}))), id(&p(c, "옮기기 2", json!({"aliases": ["move-two"]}))));
    let t = id(&o(c, "task", "옮길 일", json!({"project": "MOVE-ONE"})));
    let row = || c.rows(&format!("select project_id from core.items where id = {t}"))[0].clone();
    let a = row();
    let moved = c.update(t, 1, &json!({"project": " move-two"}), O).unwrap();
    let b = row();
    c.update(t, 2, &json!({"project": null}), O).unwrap();
    let cleared = row();
    let unknown = rj(c.update(t, 3, &json!({"project": "없는 곳"}), O));
    let on_project: Vec<Option<String>> = [json!({"project": "옮기기 2"}), json!({"kind": "task"}), json!({"type": "hub"})]
        .iter()
        .map(|ch| rj(c.update(p1, 1, ch, O)))
        .collect();
    let by_id = c.update(t, 3, &json!({"project_id": p1}), O).unwrap();
    ck.check_d(
        "test_update_item_project: 이름·별칭으로 옮기고 비우면 project_id 만 바뀜(옛 글자 칸은 안 씀), 프로젝트 행의 소속·종류는 못 바꿈",
        a == json!({"project_id": p1})
            && b == json!({"project_id": p2})
            && cleared == json!({"project_id": null})
            && unknown.as_deref() == Some("unknown_project")
            && on_project == n(3, "invalid_change")
            && moved["item"]["project_id"] == p2
            && by_id["item"]["project_id"] == p1,
        format!("{a} {b} {cleared} {unknown:?} {on_project:?}"),
    );
}

fn test_update_project_type_and_subkind(c: &Core, ck: &mut Checks) {
    put_type(c, "틀가", "project", &["project", "area"], &json!([]), &json!([prop("a", "text", true)]), None).unwrap();
    put_type(c, "틀나", "project", &["project", "area"], &json!([]), &json!([prop("b", "text", true)]), None).unwrap();
    put_type(c, "틀다", "project", &[], &statuses(&[("운영", "진행중")]), &json!([prop("a", "text", false)]), None).unwrap();
    let pr = id(&p(c, "틀 옮기기", json!({"type": "틀가", "status": "진행중", "props": {"a": "1"}})));
    let bad = [
        rj(c.update(pr, 1, &json!({"type": "틀나"}), O)),
        rj(c.update(pr, 1, &json!({"type": "틀다"}), O)),
        rj(c.update(pr, 1, &json!({"type": "틀나", "props": {"b": "2"}, "subkind": "client"}), O)),
        rj(c.update(pr, 1, &json!({"kind": "task"}), O)),
    ];
    let moved = c.update(pr, 1, &json!({"type": "틀나", "props": {"b": "2"}, "subkind": "area"}), O).unwrap()["item"].clone();
    ck.check_d(
        "test_update_project_type_and_subkind: 프로젝트 행의 틀·세부 종류를 바꾸면 새 틀로 속성(invalid_props)·상태(invalid_status)·세부 종류(invalid_change)를 다시 검사하고, 맞으면 바뀜, kind 는 못 바꿈",
        bad == [s("invalid_props"), s("invalid_status"), s("invalid_change"), s("invalid_change")]
            && [&moved["type"], &moved["subkind"], &moved["props"], &moved["version"]] == [&json!("틀나"), &json!("area"), &json!({"b": "2"}), &json!(2)],
        format!("{bad:?} {moved}"),
    );
}

fn test_put_type_cas(c: &Core, ck: &mut Checks) {
    let e = json!([]);
    let v1 = put_type(c, "cas", "note", &[], &e, &json!([prop("a", "text", false)]), None).unwrap();
    let same = put_type(c, "cas", "note", &[], &e, &json!([prop("a", "text", false)]), None).unwrap();
    let v2 = put_type(c, "cas", "note", &[], &e, &json!([prop("a", "text", false), prop("b", "text", false)]), Some(1)).unwrap();
    let stale = rj(put_type(c, "cas", "note", &[], &e, &json!([prop("c", "text", false)]), Some(1)));
    let bad = [
        rj(put_type(c, "bad", "note", &[], &e, &json!([{"name": "x", "format": "color"}]), None)),
        rj(put_type(c, "bad", "project", &["team"], &e, &e, None)),
        rj(put_type(c, "bad", "project", &[], &statuses(&[("운영중", "운영")]), &e, None)),
        rj(put_type(
            c,
            "bad",
            "note",
            &[],
            &e,
            &json!([with(&prop("a", "text", false), json!({"aliases": ["b"]})), prop("b", "text", false)]),
            None,
        )),
        rj(put_type(c, "bad", "note", &[], &statuses(&[("진행중", "진행중"), ("진행중", "진행중")]), &e, None)),
        rj(put_type(c, "cas", "project", &[], &e, &e, Some(2))),
    ];
    let events = c.scalar("select count(*) from core.type_events where name = 'cas'");
    ck.check_d(
        "test_put_type_cas: 처음 1, 같은 정의는 그대로 1, 맞는 버전은 2, 낡은 버전은 version_conflict, 틀린 정의·종류 바꾸기는 invalid_type",
        (v1, same, v2, stale.as_deref(), events.as_str()) == (1, 1, 2, Some("version_conflict"), "2") && bad.to_vec() == n(6, "invalid_type"),
        format!("{v1} {same} {v2} {stale:?} {events} {bad:?}"),
    );
}

fn test_put_type_keeps_rows_valid(c: &Core, ck: &mut Checks) {
    let sts = [("가동", "진행중"), ("정지", "보류")];
    let props = json!([prop("memo", "text", false)]);
    put_type(c, "고아", "project", &["project", "area"], &statuses(&sts), &props, None).unwrap();
    let row = id(&p(c, "고아 영역", json!({"subkind": "area", "type": "고아", "status": "정지"})));
    let got = [
        rj(put_type(c, "고아", "project", &["project", "area"], &statuses(&sts[..1]), &props, Some(1))),
        rj(put_type(c, "고아", "project", &["project"], &statuses(&sts), &props, Some(1))),
        rj(put_type(
            c,
            "고아",
            "project",
            &["project", "area"],
            &statuses(&sts),
            &json!([prop("memo", "text", false), prop("owner", "text", true)]),
            Some(1),
        )),
    ];
    let more = [sts[0], sts[1], ("끝", "완료")];
    let ok = put_type(
        c,
        "고아",
        "project",
        &["project", "area"],
        &statuses(&more),
        &json!([prop("memo", "text", false), prop("owner", "text", false)]),
        Some(1),
    )
    .unwrap();
    ck.check_d(
        "test_put_type_keeps_rows_valid: 쓰는 행이 있는 상태·세부 종류를 빼거나, 행에 없는 필수 속성을 더하면 type_in_use, 행을 그대로 두는 바꾸기는 통과",
        got.to_vec() == n(3, "type_in_use") && ok == 2 && c.call(&format!("select core.item({row})"))["status"] == "정지",
        format!("{got:?} {ok}"),
    );
}

fn test_projects_lists_by_subkind(c: &Core, ck: &mut Checks) {
    let live = id(&p(c, "목록 진행", json!({"status": "진행중", "day": "2026-04-01"})));
    let shelved = id(&p(c, "목록 보관", json!({"status": "보관"})));
    for sub in ["area", "client", "repo"] {
        p(c, &format!("목록 {sub}"), json!({"subkind": sub}));
    }
    let tasks: Vec<i64> = (0..3).map(|i| id(&o(c, "task", &format!("목록 할 일 {i}"), json!({"project": "목록 진행"})))).collect();
    c.update(tasks[2], 1, &json!({"status": "done"}), O).unwrap();
    o(c, "task", "보관 할 일", json!({"project": "목록 보관"}));
    let lst = |args: &[Value]| -> Vec<Value> {
        project_list(c, args)
            .as_array()
            .unwrap()
            .iter()
            .filter(|r| r["name"].as_str().unwrap_or("").starts_with("목록 "))
            .cloned()
            .collect()
    };
    let (default, clients, every) = (lst(&[]), lst(&[json!("client")]), lst(&[json!("project"), json!(true)]));
    let kept = every.iter().find(|r| r["id"] == shelved).cloned().unwrap_or(json!({}));
    let strip = |r: &Value| {
        let mut r = r.clone();
        r.as_object_mut().unwrap().shift_remove("last_at");
        r
    };
    let names = |rows: &[Value]| rows.iter().map(|r| r["name"].clone()).collect::<Vec<_>>();
    let mut every_ids = ids(&Value::Array(every.clone()));
    every_ids.sort();
    let mut want_ids = vec![live, shelved];
    want_ids.sort();
    ck.check_d(
        "test_projects_lists_by_subkind: 기본은 진행 중인 project 만(상태·단계·마감·할 일 수), client·repo 는 각자, 보관은 p_all 로",
        default.iter().map(strip).collect::<Vec<_>>()
            == [json!({"id": live, "name": "목록 진행", "subkind": "project", "type": null, "status": "진행중", "stage": "진행중", "due": "2026-04-01",
                       "props": {}, "todo": 2, "blocked": 0, "done": 1, "cancelled": 0})]
            && default.iter().chain(&clients).chain(&every).all(|r| truthy(&r["last_at"]))
            && names(&clients) == [json!("목록 client")]
            && names(&lst(&[json!("repo")])) == [json!("목록 repo")]
            && every_ids == want_ids
            && kept["todo"] == 1
            && kept["stage"] == "보관",
        format!("{default:?} {clients:?} {every:?}"),
    );
}

fn test_project_list_default_in_progress(c: &Core, ck: &mut Checks) {
    for st in COMMON {
        p(c, &format!("단계 {st}"), json!({"status": st}));
    }
    put_type(c, "단계-repo", "project", &["repo"], &statuses(&[("운영중", "진행중"), ("종료", "완료")]), &json!([]), None).unwrap();
    p(c, "단계 운영 저장소", json!({"subkind": "repo", "type": "단계-repo", "status": "운영중"}));
    p(c, "단계 종료 저장소", json!({"subkind": "repo", "type": "단계-repo", "status": "종료"}));
    let names = |args: &[Value]| -> Vec<String> {
        let mut v: Vec<String> = project_list(c, args)
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|r| r["name"].as_str())
            .filter(|nm| nm.starts_with("단계 "))
            .map(str::to_owned)
            .collect();
        v.sort();
        v
    };
    let got = (
        names(&[]),
        names(&[json!("project"), json!(false)]),
        names(&[json!("project"), json!(true)]),
        names(&[json!("repo")]),
        names(&[json!("repo"), json!(true)]),
    );
    let mut all: Vec<String> = COMMON.iter().map(|st| format!("단계 {st}")).collect();
    all.sort();
    let two = vec!["단계 계획중".to_owned(), "단계 진행중".to_owned()];
    ck.check_d(
        "test_project_list_default_in_progress: 기본은 공통 단계 계획중·진행중만, p_all 이면 완료·보류·보관까지, 틀의 운영중은 단계 진행중이라 기본에 나옴",
        got == (two.clone(), two, all, vec!["단계 운영 저장소".to_owned()], vec!["단계 운영 저장소".to_owned(), "단계 종료 저장소".to_owned()]),
        format!("{got:?}"),
    );
}

fn test_project_page_shape(c: &Core, ck: &mut Checks) {
    let area = id(&p(c, "페이지 영역", json!({"subkind": "area"})));
    let pr = id(&p(c, "페이지", json!({"status": "진행중", "day": "2026-05-01", "body": "요약", "aliases": ["페이지 별칭"]})));
    let repo = id(&p(c, "페이지 저장소", json!({"subkind": "repo"})));
    add_link(c, pr, area, "parent").unwrap();
    add_link(c, repo, pr, "parent").unwrap();
    let (todo, done) = (
        id(&o(c, "task", "페이지 할 일", json!({"project": "페이지"}))),
        id(&o(c, "task", "페이지 완료한 일", json!({"project": "페이지"}))),
    );
    c.update(done, 1, &json!({"status": "done"}), O).unwrap();
    let memo = id(&o(c, "note", "페이지 메모", json!({"project": "페이지"})));
    let log = id(&o(c, "note", "페이지 작업일지", json!({"project": "페이지", "tags": ["작업일지"]})));
    let page = c.call(&format!("select core.project_page({pr})"));
    let head = &page["project"];
    let kids: Vec<(i64, Value)> = head["children"].as_array().unwrap().iter().map(|k| (id(k), k["subkind"].clone())).collect();
    let link_ids = |dir: &str| page["links"][dir].as_array().unwrap().iter().map(|l| l["item"]["id"].as_i64().unwrap()).collect::<Vec<_>>();
    let fields = ["name", "subkind", "status", "stage", "due", "summary", "aliases"].map(|k| head[k].clone());
    ck.check_d(
        "test_project_page_shape: 머리(상태·단계·마감·요약·별칭·부모·하위), 상태별 할 일, 메모, 작업일지, 연결",
        fields
            == [
                json!("페이지"),
                json!("project"),
                json!("진행중"),
                json!("진행중"),
                json!("2026-05-01"),
                json!("요약"),
                json!(["페이지 별칭"]),
            ]
            && head["parent"] == json!({"id": area, "name": "페이지 영역", "subkind": "area"})
            && kids == [(repo, json!("repo"))]
            && ids(&page["todo"]) == [todo]
            && ids(&page["done"]) == [done]
            && page["blocked"] == json!([])
            && page["cancelled"] == json!([])
            && ids(&page["notes"]) == [memo]
            && ids(&page["journal"]) == [log]
            && link_ids("out") == [area]
            && link_ids("in") == [repo]
            && rj(c.try_call(&format!("select core.project_page({todo})"))).as_deref() == Some("not_found"),
        &page,
    );
}

fn test_archived_project_keeps_items_in_day_view(c: &Core, ck: &mut Checks) {
    let pr = id(&p(c, "보관될 프로젝트", json!({"status": "진행중", "occurred_at": kst(D0, "08:00")})));
    let t = id(&c
        .capture(
            &json!([{"kind": "task", "title": "보관될 할 일", "day": D0, "project": "보관될 프로젝트"}]),
            &key(),
            at(&kst(D0, "09:00")),
        )
        .unwrap()["items"][0]);
    let before = row(&c.day(D0), "open", t);
    c.update(pr, 1, &json!({"status": "보관"}), at(&kst(D1, "09:00"))).unwrap();
    let after = row(&c.day(D0), "open", t);
    ck.check_d(
        "test_archived_project_keeps_items_in_day_view: 보관해도 그 할 일과 지난 날 화면은 그대로, 기본 목록에서만 빠짐",
        before == after
            && after["project"] == "보관될 프로젝트"
            && after["project_id"] == pr
            && !ids(&project_list(c, &[])).contains(&pr)
            && ids(&project_list(c, &[json!("project"), json!(true)])).contains(&pr),
        format!("{before} {after}"),
    );
}

fn test_links_of_both_directions(c: &Core, ck: &mut Checks) {
    let (a, b, t) =
        (id(&o(c, "note", "연결 메모", json!({}))), id(&p(c, "연결 프로젝트", json!({}))), id(&o(c, "task", "연결 할 일", json!({}))));
    let out_id = add_link(c, a, b, "related").unwrap();
    let in_id = add_link(c, t, a, "source").unwrap();
    let got = c.call(&format!("select core.links_of({a})"));
    ck.check_d(
        "test_links_of_both_directions: 나가는 연결은 종류 이름, 들어오는 연결은 반대 이름과 상대 행과 그 지금 상태",
        got == json!({"out": [{"id": out_id, "kind": "related", "label": "관련", "props": {},
                               "item": {"id": b, "kind": "project", "title": "연결 프로젝트", "status": "계획중", "aliases": ["연결 프로젝트"]}}],
                      "in": [{"id": in_id, "kind": "source", "label": "파생", "props": {},
                              "item": {"id": t, "kind": "task", "title": "연결 할 일", "status": "todo", "aliases": []}}]}),
        &got,
    );
}

fn render(v: &Value) -> (String, String, String) {
    let (cv, owner) = (core_value(v), engram_core::json::Value::Null);
    let r = |f: fn(&engram_core::json::Value, &engram_core::json::Value) -> Result<String, _>| {
        f(&cv, &owner).unwrap_or_else(|_| panic!("그리기 실패"))
    };
    (r(engram_cli::render::render_today), r(engram_cli::render::render_day), r(engram_cli::render::render_journal))
}

fn test_today_renders_with_projects(c: &Core, ck: &mut Checks) {
    let today = c.scalar("select (now() at time zone 'Asia/Seoul')::date");
    let pr = id(&p(c, "렌더 프로젝트", json!({})));
    c.update(pr, 1, &json!({"status": "진행중", "day": "2026-12-31"}), Opt { key: Some(&key()), text: Some("진행으로"), ..O }).unwrap();
    let op = id(&o(c, "task", "렌더 할 일", json!({"project": "렌더 프로젝트", "day": today})));
    let d = id(&o(c, "task", "렌더 완료한 일", json!({"project": "렌더 프로젝트", "day": today})));
    c.update(d, 1, &json!({"status": "done"}), O).unwrap();
    let views = views(c, &today);
    let pages: Vec<(String, String, String, String)> = views
        .iter()
        .map(|v| {
            let (t, dd, j) = render(v);
            (t, dd, j, day_body(v))
        })
        .collect();
    let docs: Vec<Value> = c
        .rows(&format!("select document_id from core.item_events where item_id = {pr}"))
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["document_id"].clone())
        .collect();
    let leaked: Vec<&Value> = views
        .iter()
        .flat_map(|v| v["changes"].as_array().unwrap())
        .filter(|x| x.get("item_id") == Some(&json!(pr)) || docs.contains(x.get("document_id").unwrap_or(&Value::Null)))
        .collect();
    let lines: Vec<Vec<String>> = pages
        .iter()
        .map(|(t, ..)| {
            t.split("### 렌더 프로젝트\n").nth(1).unwrap_or("").split("\n\n").next().unwrap_or("").lines().map(str::to_owned).collect()
        })
        .collect();
    let want = [
        format!(r"^\d+\. \[ \] 렌더 할 일 \| id {op} \| v1$"),
        format!(r"^\d+\. \[x\] ~~렌더 완료한 일~~ \| 완료 \d\d:\d\d mybot \| id {d} \| v2$"),
    ];
    let want: Vec<regex::Regex> = want.iter().map(|w| regex::Regex::new(w).unwrap()).collect();
    let tick = |op: &str, pressed: &str, label: &str| {
        regex::escape(&format!(
            r#"<button type="button" class="tick" data-op="{op}" aria-pressed="{pressed}" aria-label="{label}"></button>"#
        ))
    };
    // 상태 화면은 열린 할 일을 「오늘」 묶음 안에 완료 단추와 프로젝트 이름표가 붙은 줄로, 끝낸 할 일은 접힌 「완료」 묶음 안에 다시 열기 단추 줄로 그린다
    let html_open = regex::Regex::new(&format!(
        r#"<h3>오늘 <span class="c">\d+</span></h3><ul class="log">(?:<li [^\n]*?</li>)*?<li class="open" data-id="{op}" tabindex="0">{}<span>렌더 할 일&ensp;<span class="pj">렌더 프로젝트</span></span><span></span></li>"#,
        tick("done", "false", "완료")
    ))
    .unwrap();
    let done_head = regex::Regex::new(r#"<details id="done"><summary>완료 \d+</summary><ul class="log">"#).unwrap();
    let done_li = regex::Regex::new(&format!(
        r#"<li class="done" data-id="{d}" tabindex="0">{}<span>렌더 완료한 일</span>"#,
        tick("reopen", "true", "다시 열기")
    ))
    .unwrap();
    // 앞을 보는 조건 `(?:(?!</details>).)*` 은 regex 크레이트에 없다. 머리 뒤에서 첫 `</details>`·줄바꿈 앞에 그 줄이 시작하는지 본다.
    let has_done = |page: &str| {
        done_head.find_iter(page).any(|m| {
            let rest = &page[m.end()..];
            let limit = [rest.find("</details>"), rest.find('\n')].into_iter().flatten().min().unwrap_or(rest.len());
            done_li.find_iter(rest).any(|li| li.start() < limit)
        })
    };
    let drawn: Vec<(bool, bool)> = pages.iter().map(|pg| (html_open.is_match(&pg.3), has_done(&pg.3))).collect();
    ck.check_d(
        "test_today_renders_with_projects: 오늘 만들고 바꾼 프로젝트가 있어도 봇의 today·day·journal 과 상태 화면이 그려지고, 할 일 줄은 그대로, 변경 기록에 프로젝트 행·원문 없음",
        leaked.is_empty() && lines.iter().all(|ls| ls.len() == 2 && want.iter().zip(ls).all(|(w, l)| w.is_match(l))) && drawn == vec![(true, true); pages.len()],
        format!("{leaked:?} {lines:?} {drawn:?}"),
    );
}

fn test_helpers_need_gate(c: &Core, ck: &mut Checks) {
    let pr = id(&p(c, "문지기 프로젝트", json!({})));
    let first = c.scalar("select min(id) from core.items");
    let calls = [
        format!(
            "select core.create_item((select min(id) from core.documents), 'mybot', now(), {}::jsonb)",
            lit_str(&json!({"kind": "note", "title": "몰래"}).to_string())
        ),
        format!("select core.claim_alias({pr}, '몰래 별칭', 'mybot')"),
        format!("select core.sync_mentions({pr}, '[[#{first}]]', 'mybot', now())"),
    ];
    let rows = || {
        c.rows("select (select count(*) from core.items) as items, (select count(*) from core.aliases) as aliases, (select count(*) from core.links) as links")
    };
    let before = rows();
    let open: Vec<Option<String>> = calls.iter().map(|sql| fails(c, &format!("{sql};"))).collect();
    c.run("select kb.set_read_only(true);").unwrap();
    let (ro, gated) = {
        let r = catch_unwind(AssertUnwindSafe(|| {
            (calls.iter().map(|sql| fails(c, &format!("{sql};"))).collect::<Vec<_>>(), rj(add_alias(c, pr, "몰래 별칭")))
        }));
        c.run("select kb.set_read_only(false);").unwrap();
        r.unwrap_or_else(|e| std::panic::resume_unwind(e))
    };
    ck.check_d(
        "test_helpers_need_gate: 쓰기 도우미(create_item·claim_alias·sync_mentions)를 바로 부르면 읽기 전용이든 아니든 ungated_write, 행 수 그대로",
        open == ro && open == n(3, "ungated_write") && gated.as_deref() == Some("read_only") && rows() == before,
        format!("{open:?} {ro:?} {gated:?}"),
    );
}

fn test_type_change_checks_current_status(c: &Core, ck: &mut Checks) {
    put_type(c, "현재-가", "project", &[], &statuses(&[("가", "진행중"), ("끝", "완료")]), &json!([]), None).unwrap();
    put_type(c, "현재-나", "project", &[], &statuses(&[("가", "진행중"), ("새", "진행중")]), &json!([]), None).unwrap();
    let pr = id(&p(c, "현재 상태 P1", json!({"type": "현재-가", "status": "가", "occurred_at": kst("2026-10-01", "09:00")})));
    c.update(pr, 1, &json!({"status": "끝"}), at(&kst("2026-10-10", "09:00"))).unwrap();
    let late = rj(c.update(pr, 2, &json!({"type": "현재-나", "status": "새"}), at(&kst("2026-10-05", "09:00"))));
    let kept = c.call(&format!("select core.item({pr})"));
    let moved = c
        .update(pr, kept["version"].as_i64().unwrap(), &json!({"type": "현재-나", "status": "새"}), at(&kst("2026-10-11", "09:00")))
        .unwrap()["item"]
        .clone();
    ck.check_d(
        "test_type_change_checks_current_status: 틀을 바꾸며 더 늦은 상태 기록보다 이른 상태를 주면, 바뀐 뒤 현재 상태(끝)가 새 틀에 없어 invalid_status, 늦은 시각이면 바뀜",
        late.as_deref() == Some("invalid_status")
            && [&kept["type"], &kept["status"], &kept["version"]] == [&json!("현재-가"), &json!("끝"), &json!(2)]
            && [&moved["type"], &moved["status"], &moved["version"]] == [&json!("현재-나"), &json!("새"), &json!(3)],
        format!("{late:?} {kept} {moved}"),
    );
}

fn test_required_multiselect_blank_elements(c: &Core, ck: &mut Checks) {
    put_type(c, "빈-선택", "note", &[], &json!([]), &json!([prop("ch", "multiselect", true)]), None).unwrap();
    let bad = [json!([""]), json!([" ", " "]), json!(["blog", ""]), json!(["blog", " "])];
    let got: Vec<Option<String>> =
        bad.iter().map(|v| rj(one(c, "note", "빈 선택", json!({"type": "빈-선택", "props": {"ch": v}})))).collect();
    let ok = o(c, "note", "찬 선택", json!({"type": "빈-선택", "props": {"ch": ["blog"]}}));
    let row = c.rows(&format!("select props from core.items where id = {}", id(&ok)));
    ck.check_d(
        "test_required_multiselect_blank_elements: 필수 다중 선택이 빈 글자뿐이면 빈 목록처럼 invalid_props, 찬 목록 속 빈 글자도 invalid_props, 찬 목록은 통과",
        got == n(bad.len(), "invalid_props") && row == json!([{"props": {"ch": ["blog"]}}]),
        format!("{got:?} {row}"),
    );
}

fn test_create_project_needs_source_key(c: &Core, ck: &mut Checks) {
    let before = c.counts();
    let call = |k: Option<&str>| {
        format!(
            "select core.create_project({}, {}, 'admin', '키 없는 프로젝트', 'project', null, null, null, null, null, null, null, null, null, null, {}, null)",
            lit_str(&c.host),
            c.epoch,
            engram_core::pg::lit_opt(k)
        )
    };
    let got = [fails(c, &call(None)), fails(c, &call(Some("")))];
    ck.check_d(
        "test_create_project_needs_source_key: source_key 가 없거나 빈 글자면 쓰기 전에 invalid_change, 행 수 그대로",
        got.to_vec() == n(2, "invalid_change") && c.counts() == before,
        format!("{got:?}"),
    );
}

fn test_gate_flag_bound_to_transaction(c: &Core, ck: &mut Checks) {
    let note = |t: &str| {
        format!(
            "select core.create_item((select min(id) from core.documents), 'mybot', now(), {}::jsonb);\n",
            lit_str(&json!({"kind": "note", "title": t}).to_string())
        )
    };
    let before = c.counts();
    // `Pg::run` 은 스크립트를 한 번에 보내 한 트랜잭션이라 문장 사이의 커밋 경계를 `commit;` 으로 적는다.
    let got = [
        fails(c, &(String::from("select set_config('core.gated', 'on', false);\ncommit;\n") + &note("몰래 세션"))),
        fails(c, &(String::from("select set_config('core.gated', txid_current()::text, false);\ncommit;\n") + &note("몰래 지난 트랜잭션"))),
    ];
    ck.check_d(
        "test_gate_flag_bound_to_transaction: 세션 수준으로 문지기 표식을 꾸며도(on, 지난 트랜잭션 번호) 쓰기 도우미는 ungated_write, 행 수 그대로",
        got.to_vec() == n(2, "ungated_write") && c.counts() == before,
        format!("{got:?}"),
    );
}

/// writer_sql 을 연 트랜잭션에 둔 채 then 을 부른다. 쓰기 트랜잭션은 1.5초 뒤 커밋한다.
fn while_writer_open(c: &Core, writer_sql: &str, then: impl FnOnce() -> Option<String>) -> (Option<String>, Option<String>) {
    let script = format!("begin;\n{writer_sql};\nselect pg_sleep(1.5), 'fnd-writer-open';\ncommit;\n");
    std::thread::scope(|sc| {
        let h = sc.spawn(|| fails(c, &script));
        let deadline = Instant::now() + Duration::from_secs(10);
        // Rust `Pg::run` 은 스크립트를 한 번에 보내 pg_stat_activity.query 가 처음부터 스크립트 전체다. 쓰기 문장이 끝나 잠자는 중(PgSleep)인지까지 본다.
        while c.scalar(
            "select count(*) from pg_stat_activity where pid <> pg_backend_pid() and datname = current_database() \
             and query like '%fnd-writer-open%' and wait_event = 'PgSleep'",
        ) != "1"
        {
            assert!(Instant::now() < deadline && !h.is_finished(), "쓰기 트랜잭션이 열린 채로 서지 않음");
            std::thread::sleep(Duration::from_millis(50));
        }
        let got = then();
        (h.join().unwrap(), got)
    })
}

fn test_put_type_waits_for_writers(c: &Core, ck: &mut Checks) {
    let sts = [("가동", "진행중"), ("정지", "보류")];
    put_type(c, "줄-수정", "project", &[], &statuses(&sts), &json!([]), None).unwrap();
    let pr = id(&p(c, "줄 세우기 수정", json!({"type": "줄-수정", "status": "가동"})));
    let upd = format!(
        "select core.update_item({}, {}, 'mybot', {pr}, 1, {}::jsonb, null, null, null)",
        lit_str(&c.host),
        c.epoch,
        lit_str(&json!({"status": "정지"}).to_string())
    );
    let a = while_writer_open(c, &upd, || rj(put_type(c, "줄-수정", "project", &[], &statuses(&sts[..1]), &json!([]), Some(1))));
    put_type(c, "줄-생성", "project", &[], &statuses(&sts), &json!([]), None).unwrap();
    let new = format!(
        "select core.create_project({}, {}, 'admin', '줄 세우기 생성', 'project', '줄-생성', '정지', null, null, null, null, null, null, null, null, {}, null)",
        lit_str(&c.host),
        c.epoch,
        lit_str(&key())
    );
    let b = while_writer_open(c, &new, || rj(put_type(c, "줄-생성", "project", &[], &statuses(&sts[..1]), &json!([]), Some(1))));
    ck.check_d(
        "test_put_type_waits_for_writers: 틀을 검사한 쓰기(상태 바꾸기·만들기)가 커밋 전이면, 그 상태를 빼는 put_type 은 커밋을 기다렸다가 type_in_use",
        a == (None, s("type_in_use")) && b == a,
        format!("{a:?} {b:?}"),
    );
}

fn test_project_list_last_at(c: &Core, ck: &mut Checks) {
    let at9 = |day: &str| kst(day, "09:00");
    p(c, "기록 진행", json!({"occurred_at": at9("2026-09-01")}));
    let quiet = id(&p(c, "기록 조용", json!({"occurred_at": at9("2026-08-01")})));
    let task =
        c.capture(&json!([{"kind": "task", "title": "기록 할 일", "project": "기록 진행"}]), &key(), at(&at9("2026-09-10"))).unwrap();
    c.update(id(&task["items"][0]), 1, &json!({"day": "2026-09-20"}), at(&at9("2026-09-15"))).unwrap();
    c.update(quiet, 1, &json!({"status": "진행중"}), at(&at9("2026-08-05"))).unwrap();
    c.capture(
        &json!([{"kind": "note", "title": "봇이 스스로 남긴 노트", "project": "기록 조용"}]),
        &key(),
        Opt { said_by: "bot", at: Some(&at9("2026-10-01")), ..O },
    )
    .unwrap();
    let got: Vec<(String, String)> = project_list(c, &[])
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["name"] == "기록 진행" || r["name"] == "기록 조용")
        .map(|r| (r["name"].as_str().unwrap().to_owned(), r["last_at"].as_str().unwrap_or("").to_owned()))
        .collect();
    // 같은 순간인지는 DB 에 묻는다.
    let same = |a: &str, b: &str| c.scalar(&format!("select {}::timestamptz = {}::timestamptz", lit_str(a), lit_str(b))) == "t";
    let want = [("기록 진행", at9("2026-09-15")), ("기록 조용", at9("2026-08-05"))];
    ck.check_d(
        "test_project_list_last_at: last_at 은 프로젝트 행과 그 안 항목을 만들고 바꾼 가장 늦은 시각, 봇이 스스로 말한 원문은 안 셈",
        got.len() == 2 && want.iter().all(|(nm, w)| got.iter().any(|(g, last)| g == nm && !last.is_empty() && same(last, w))),
        format!("{got:?}"),
    );
}

fn test_highlights(c: &Core, ck: &mut Checks) {
    let body = "앞 ==첫 강조== 뒤 ==둘째 강조==\na == b 이고 c == d\n`==코드 안==`\n```\n==울타리 안==\n```\n== 빈칸 == 과 ===셋=== 과 ==끝 빈칸 ==";
    let live = id(&o(c, "note", "강조 노트", json!({"body": body})));
    let _long = id(&o(c, "note", "긴 강조", json!({"body": format!("=={}==", "가".repeat(201))})));
    let _bot = id(&o(c, "note", "봇 노트", json!({"body": "==봇 강조==", "tags": ["봇용"]})));
    let _private = id(&o(c, "note", "민감 노트", json!({"body": "==민감 강조==", "tags": ["민감"]})));
    let _task = id(&o(c, "task", "할 일", json!({"body": "==할 일 강조=="})));
    let gone = id(&o(c, "note", "지운 노트", json!({"body": "==지운 강조=="})));
    c.update(gone, 1, &json!({"status": "cancelled"}), O).unwrap();
    let marks = c.call(&format!("select to_jsonb(core.body_marks({}))", lit_str(body)));
    let all = c.call("select core.highlights('2026-12-15', 10)");
    let again = c.call("select core.highlights('2026-12-15', 10)");
    let one = c.call("select core.highlights('2026-12-15', 1)");
    let mut texts: Vec<&str> = all.as_array().unwrap().iter().map(|r| r["text"].as_str().unwrap()).collect();
    texts.sort();
    ck.check_d(
        "test_highlights: ==강조== 는 화면과 같은 규칙으로 뽑고(코드·울타리·빈칸 안쪽·=== 는 아님), 살아 있는 노트 것만, 같은 날에는 같은 차례로 준다",
        marks == json!(["첫 강조", "둘째 강조"])
            && texts == ["둘째 강조", "첫 강조"]
            && all.as_array().unwrap().iter().all(|r| r["id"] == json!(live) && r["title"] == "강조 노트")
            && all == again
            && one.as_array().map(|a| a.len()) == Some(1)
            && one[0] == all[0],
        format!("{marks} {all} {one}"),
    );
}

fn test_dangling_refs(c: &Core, ck: &mut Checks) {
    let live = id(&o(c, "note", "있는노트", json!({})));
    add_alias(c, live, "있는별칭").unwrap();
    let _task = id(&o(c, "task", "할일제목", json!({"body": "[[할일이부른없는이름]]"})));
    let gone = id(&o(c, "note", "버린이름", json!({"body": "[[없는취소호출]]"})));
    c.update(gone, 1, &json!({"status": "cancelled"}), O).unwrap();
    let one = id(&o(
        c,
        "note",
        "부르는 하나",
        json!({"body": "[[끊긴없는이름]]\n[[끊긴없는이름]]\n[[있는노트]]\n[[있는별칭]]\n[[폴더/있는노트]]\n[[폴더/없는이름]]\n[[폴더/버린이름]]\n[[끊긴절#절]]\n[[있는노트#없는절]]\n[[할일제목]]"}),
    ));
    let two = id(&o(c, "note", "부르는 둘", json!({"body": "앞에 [[끊긴없는이름]] 뒤\n[[버린이름]]"})));
    let fenced = id(&o(
        c,
        "note",
        "울타리 글",
        json!({"body": "[[울타리밖]]\n`[[코드안]]`\n```\n[[울타리안]]\n```\n![[임베드없음]]\n[[없는표\\|보이는말]]"}),
    ));
    let _dup_a = id(&o(c, "note", "같은이름", json!({})));
    let _dup_b = id(&o(c, "note", "같은이름", json!({})));
    let _self_note = id(&o(c, "note", "나자신", json!({"body": "[[나자신]]\n[[같은이름]]"})));
    let related = id(&o(c, "note", "관련부르는쪽", json!({"body": "[[있는노트]]"})));
    add_link(c, related, live, "related").unwrap();
    let missing: i64 = c.scalar("select coalesce(max(id), 0) + 1000 from core.items").parse().unwrap();
    let hashed = id(&o(c, "note", "번호 부르는 글", json!({"body": format!("[[#{live}]] [[#{missing}]]")})));
    let mut many = Vec::new();
    for n in 0..21 {
        many.push(id(&o(c, "note", &format!("많은 {n}"), json!({"body": "[[많은호출]]"}))));
    }
    many.sort();
    let got = c.call("select core.dangling_refs(100)");
    let rows = got.as_array().unwrap();
    let row = |name: &str| rows.iter().find(|r| r["name"] == name).cloned().unwrap_or(Value::Null);
    let names: Vec<&str> = rows.iter().map(|r| r["name"].as_str().unwrap()).collect();
    let callers = |r: &Value| r["items"].as_array().unwrap().iter().map(|it| it["id"].as_i64().unwrap()).collect::<Vec<_>>();
    let missing_name = format!("#{missing}");
    let live_name = format!("#{live}");
    let top = c.call("select core.dangling_refs(1)");
    let wanted = ["끊긴없는이름", "폴더/없는이름", "끊긴절", "울타리밖", "없는표", missing_name.as_str(), "많은호출"];
    let absent = [
        "있는노트",
        "있는별칭",
        "폴더/있는노트",
        "폴더/버린이름",
        "할일제목",
        "울타리안",
        "코드안",
        "임베드없음",
        "없는취소호출",
        "할일이부른없는이름",
        "같은이름",
        "나자신",
        "버린이름",
        live_name.as_str(),
    ];
    let pair = row("끊긴없는이름");
    let crowd = row("많은호출");
    ck.check_d(
        "test_dangling_refs: 없는 이름은 부른 노트별로 묶고, 살아있는 제목·별칭·경로의 마지막 조각·코드 울타리·취소한 글·할 일 본문·휴지통 제목은 빼며, 없는 #번호는 남긴다",
        wanted.iter().all(|n| names.contains(n))
            && absent.iter().all(|n| !names.contains(n))
            && pair["n"] == json!(2)
            && callers(&pair) == {
                let mut ids = vec![one, two];
                ids.sort();
                ids
            }
            && pair["items"].as_array().unwrap().iter().all(|it| it["title"].is_string())
            && row("울타리밖")["n"] == json!(1)
            && callers(&row("울타리밖")) == vec![fenced]
            && row(&missing_name)["n"] == json!(1)
            && callers(&row(&missing_name)) == vec![hashed]
            && crowd["n"] == json!(21)
            && callers(&crowd) == many[..20]
            && top.as_array().map(|a| a.len()) == Some(1)
            && top[0]["name"] == "많은호출",
        format!("{got} {top}"),
    );
}

fn test_section_refs(c: &Core, ck: &mut Checks) {
    let aim = id(&o(c, "note", "절있는노트", json!({"body": "## 있는 절"})));
    let aka = id(&o(c, "note", "별칭노트", json!({"body": "## 다른 절"})));
    add_alias(c, aka, "절별칭").unwrap();
    let _dup_a = id(&o(c, "note", "두개절이름", json!({})));
    let _dup_b = id(&o(c, "note", "두개절이름", json!({})));
    let call_body = "[[절있는노트#없는 절]]\n[[절있는노트#있는 절|보이는말]]\n[[절있는노트#가#나]]\n[[절별칭#절]]\n[[폴더/절있는노트#길]]\n[[절있는노트]]\n[[없는노트이름#절]]\n[[두개절이름#절]]\n[[#제자리절]]\n[[#12#절]]\n[[#12]]\n```\n[[절있는노트#울타리]]\n```\n[[절있는노트#없는 절]]";
    let caller = id(&o(c, "note", "절 부르는 글", json!({"body": call_body})));
    let long = id(&o(c, "note", "긴절노트", json!({"body": "가".repeat(12000)})));
    let _long_caller = id(&o(c, "note", "긴 절 부름", json!({"body": "[[긴절노트#끝]]"})));
    let gone = id(&o(c, "note", "취소부른글", json!({"body": "[[절있는노트#취소]]"})));
    c.update(gone, 1, &json!({"status": "cancelled"}), O).unwrap();
    let got = c.call("select core.section_refs()");
    let mut refs: Vec<(i64, String, i64)> = got["refs"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["id"] == caller || r["id"] == gone)
        .map(|r| (r["id"].as_i64().unwrap(), r["ref"].as_str().unwrap().to_owned(), r["target"].as_i64().unwrap()))
        .collect();
    refs.sort();
    let mut want: Vec<(i64, String, i64)> = [
        ("절별칭#절", aka),
        ("절있는노트#가#나", aim),
        ("절있는노트#없는 절", aim),
        ("절있는노트#있는 절", aim),
        ("폴더/절있는노트#길", aim),
        ("#제자리절", caller),
        ("#12#절", caller),
    ]
    .iter()
    .map(|(r, t)| (caller, (*r).to_owned(), *t))
    .collect();
    want.sort();
    let mut targets: Vec<(i64, String)> = got["targets"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|t| t["id"] == aim || t["id"] == aka || t["id"] == caller)
        .map(|t| (t["id"].as_i64().unwrap(), t["body"].as_str().unwrap().to_owned()))
        .collect();
    targets.sort();
    let long_body =
        got["targets"].as_array().unwrap().iter().find(|t| t["id"] == long).map(|t| t["body"].as_str().unwrap().chars().count());
    let titled = got["targets"].as_array().unwrap().iter().all(|t| t["title"].is_string() && t["kind"] == "note")
        && got["refs"].as_array().unwrap().iter().filter(|r| r["id"] == caller).all(|r| r["title"] == "절 부르는 글");
    ck.check_d(
        "test_section_refs: 대상이 하나로 잡히는 [[노트#절]] 과 같은 노트 안 [[#절]](대상은 부른 노트)을 부른 노트·원문·대상으로 내고, 대상 본문은 한 번씩 통째로 준다(쪽 나누기는 API). 이름 없는 것·이름이 둘인 것·#번호·울타리·취소한 글은 뺀다",
        refs == want
            && targets == vec![(aim, "## 있는 절".to_owned()), (aka, "## 다른 절".to_owned()), (caller, call_body.to_owned())]
            && long_body == Some(12000)
            && titled,
        got.to_string(),
    );
}

type T = fn(&Core, &mut Checks);

#[test]
fn foundation_db() {
    let tests: Vec<(&str, T)> = vec![
        ("test_project_kind_requires_subkind", test_project_kind_requires_subkind),
        ("test_project_id_must_point_to_project", test_project_id_must_point_to_project),
        ("test_link_unique_and_no_self", test_link_unique_and_no_self),
        ("test_type_and_link_events_append_only", test_type_and_link_events_append_only),
        ("test_props_alias_canonicalized", test_props_alias_canonicalized),
        ("test_props_unknown_key_rejected", test_props_unknown_key_rejected),
        ("test_required_means_nonempty", test_required_means_nonempty),
        ("test_required_rejects_blank_string", test_required_rejects_blank_string),
        ("test_props_format_and_options", test_props_format_and_options),
        ("test_status_per_subkind", test_status_per_subkind),
        ("test_alias_case_space_collision", test_alias_case_space_collision),
        ("test_alias_unicode_space_collision", test_alias_unicode_space_collision),
        ("test_alias_non_ascii_case_collision", test_alias_non_ascii_case_collision),
        ("test_alias_remove", test_alias_remove),
        ("test_alias_events_recorded", test_alias_events_recorded),
        ("test_capture_unknown_project_writes_nothing", test_capture_unknown_project_writes_nothing),
        ("test_capture_rejects_project", test_capture_rejects_project),
        ("test_create_project", test_create_project),
        ("test_resolve_project_candidates", test_resolve_project_candidates),
        ("test_parent_one_per_row", test_parent_one_per_row),
        ("test_parent_unique_in_table", test_parent_unique_in_table),
        ("test_small_validation_holes", test_small_validation_holes),
        ("test_parent_cycle_rejected", test_parent_cycle_rejected),
        ("test_project_status_as_of_past_day", test_project_status_as_of_past_day),
        ("test_body_mentions_synced", test_body_mentions_synced),
        ("test_body_names_become_mentions", test_body_names_become_mentions),
        ("test_new_title_links_older_bodies", test_new_title_links_older_bodies),
        ("test_mention_ascii_digits_only", test_mention_ascii_digits_only),
        ("test_path_and_table_links", test_path_and_table_links),
        ("test_rename_keeps_links", test_rename_keeps_links),
        ("test_relink_all", test_relink_all),
        ("test_name_find", test_name_find),
        ("test_same_name_pick", test_same_name_pick),
        ("test_unlinked_mentions", test_unlinked_mentions),
        ("test_update_item_project", test_update_item_project),
        ("test_update_project_type_and_subkind", test_update_project_type_and_subkind),
        ("test_put_type_cas", test_put_type_cas),
        ("test_put_type_keeps_rows_valid", test_put_type_keeps_rows_valid),
        ("test_projects_lists_by_subkind", test_projects_lists_by_subkind),
        ("test_project_list_default_in_progress", test_project_list_default_in_progress),
        ("test_project_page_shape", test_project_page_shape),
        ("test_archived_project_keeps_items_in_day_view", test_archived_project_keeps_items_in_day_view),
        ("test_links_of_both_directions", test_links_of_both_directions),
        ("test_backlink_context", test_backlink_context),
        ("test_backlink_day", test_backlink_day),
        ("test_backlink_blocks", test_backlink_blocks),
        ("test_backlink_block_edges", test_backlink_block_edges),
        ("test_today_renders_with_projects", test_today_renders_with_projects),
        ("test_helpers_need_gate", test_helpers_need_gate),
        ("test_type_change_checks_current_status", test_type_change_checks_current_status),
        ("test_required_multiselect_blank_elements", test_required_multiselect_blank_elements),
        ("test_create_project_needs_source_key", test_create_project_needs_source_key),
        ("test_gate_flag_bound_to_transaction", test_gate_flag_bound_to_transaction),
        ("test_put_type_waits_for_writers", test_put_type_waits_for_writers),
        ("test_project_list_last_at", test_project_list_last_at),
        ("test_dangling_refs", test_dangling_refs),
        ("test_highlights", test_highlights),
        ("test_section_refs", test_section_refs),
    ];
    let mut ck = Checks::new("foundation_db");
    let db = TestDb::migrated("foundation_db");
    let c = Core::new(&db);
    c.capture(&json!([{"kind": "note", "title": "시작"}]), "seed", O).unwrap();
    for (name, t) in tests {
        if let Err(e) = catch_unwind(AssertUnwindSafe(|| t(&c, &mut ck))) {
            let msg = e.downcast_ref::<String>().cloned().or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default();
            ck.check_d(name, false, msg);
        }
    }
}
