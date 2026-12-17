//! 링크 규칙 사본 둘이 같은 답을 내는지 입력 표 하나로 본다.
//! DB 쪽은 저장할 때 `[[이름]]` 을 잇는 `core.ref_target`, 화면 쪽은 `core.links_of` 를 받아
//! `wiki_targets` 로 만든 표로 `[[이름]]` 을 그리는 `mdhtml.render` 다.
//! 화면은 이어진 항목만 보므로 후보 전부를 이 노트에 이은 뒤 그린다. DB 답은 잇기 전에 받는다
//! (이미 이어진 항목은 `ref_target` 이 다시 잇지 않는다).

mod common;

use common::{Calls, nfd};
use engram_core::pg::lit_str;
use engram_testkit::db::TestDb;
use engram_testkit::json;

fn add(db: &TestDb, kind: &str, title: &str) -> i64 {
    let sub = if kind == "project" { "'project'" } else { "null" };
    db.admin(&format!(
        "with x as (insert into core.items (kind, subkind, document_id, title, created_by, occurred_at) \
         values ({}, {sub}, (select min(id) from core.documents), {}, 't', now()) returning id) select id from x",
        lit_str(kind),
        lit_str(title)
    ))
    .parse()
    .unwrap()
}

#[test]
fn db_and_screen_pick_the_same_target() {
    let db = TestDb::migrated("link_rule");
    db.admin("insert into core.documents (actor, source_key, payload_sha256, said_by, text, occurred_at) values ('t', 'k', 'x', 'user', '', now())");
    let me = add(&db, "note", "나");
    // (이름표, 종류, 제목). 이름표는 아래 표에서 답을 적는 데만 쓴다
    let seed = [
        ("위키", "note", "위키 B"),
        ("가계", "project", "가계 부"),
        ("겹1", "note", "겹친 제목"),
        ("겹2", "note", "겹친 제목"),
        ("거래처노트", "note", "거래처"),
        ("거래처", "project", "거래처"),
        ("일", "task", "일과 프로젝트"),
        ("일프", "project", "일과 프로젝트"),
        ("노일1", "note", "노트와 일"),
        ("노일2", "task", "노트와 일"),
        ("ab", "note", "a/b"),
        ("b", "note", "b"),
        ("회의", "note", "회의록"),
    ];
    let ids: Vec<(&str, &str, i64)> = seed.iter().map(|(tag, kind, title)| (*tag, *kind, add(&db, kind, title))).collect();
    let id_of = |tag: &str| ids.iter().find(|x| x.0 == tag).unwrap().2;
    db.admin(&format!("insert into core.aliases (alias, item_id, created_by) values ('가계 별칭', {}, 't')", id_of("가계")));

    // (입력, 가야 할 곳의 이름표). None 은 잇지 않는다
    let table: &[(&str, Option<&str>)] = &[
        ("위키 B", Some("위키")),
        (" 위키 B ", Some("위키")),
        ("위키 B#절", Some("위키")),
        ("자료/책장/위키 B", Some("위키")),
        ("../업체/가계 부", Some("가계")),
        ("가계 별칭", Some("가계")),
        ("자료/가계 별칭", Some("가계")),
        ("겹친 제목", None),
        ("거래처", Some("거래처노트")),
        ("일과 프로젝트", Some("일프")),
        ("노트와 일", None),
        ("a/b", Some("ab")),
        ("x/b", Some("b")),
        ("자료/", None),
        ("없는 이름", None),
        ("나", None),
        (&nfd("회의록"), Some("회의")),
    ];
    let href = |tag: &str| {
        let (_, kind, id) = ids.iter().find(|x| x.0 == tag).unwrap();
        format!("/{}/{id}", if *kind == "project" { "project" } else { "item" })
    };
    let from_db: Vec<Option<String>> = table
        .iter()
        .map(|(aim, _)| {
            let got = db.admin(&format!("select core.ref_target({}, {me})", lit_str(aim)));
            (!got.is_empty()).then(|| href(ids.iter().find(|x| x.2.to_string() == got).unwrap().0))
        })
        .collect();

    let links: String = ids.iter().map(|(_, _, id)| format!("({me}, {id}, 'related', 't', now())")).collect::<Vec<_>>().join(", ");
    db.admin(&format!("insert into core.links (from_id, to_id, kind, created_by, occurred_at) values {links}"));
    let links: serde_json::Value = serde_json::from_str(&db.admin(&format!("select core.links_of({me})"))).unwrap();
    let mut c = Calls::new();
    let wiki = c.ok("pages.wiki_targets", json!([links]));
    let from_screen: Vec<Option<String>> = table
        .iter()
        .map(|(aim, _)| {
            let html = c.ok("mdhtml.render", json!([format!("[[{aim}]]"), wiki, false])).as_str().unwrap().to_owned();
            // 못 찾은 이름은 `/open?name=…`(이름으로 찾기)로 그린다. 잇는 곳으로 치지 않는다
            html.split_once("href=\"")
                .map(|(_, rest)| rest.split(['"', '#']).next().unwrap().to_owned())
                .filter(|h| !h.starts_with("/open?"))
        })
        .collect();

    let mut bad = Vec::new();
    for (i, (aim, want)) in table.iter().enumerate() {
        let want = want.map(href);
        if from_db[i] != want || from_screen[i] != want {
            bad.push(format!("[[{aim}]] 바라는 곳 {want:?}, DB {:?}, 화면 {:?}", from_db[i], from_screen[i]));
        }
    }
    assert!(bad.is_empty(), "링크 규칙이 어긋남:\n{}", bad.join("\n"));
}
