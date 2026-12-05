//! 글에 붙인 일반 파일(마이그레이션 080). 시험 DB `rt_files_*` 만 쓴다.
//!
//! A: 넣기·읽기. 같은 바이트·같은 이름은 같은 번호, 이름이 다르면 새 번호. 이름·글자 모양·크기를 가리고, 모르는 종류는 octet-stream 으로 둔다.
//! S: 지금 본문에 없는 파일에 표식을 달고 유예가 지난 것만 지우는지. 그림 치우기와 서로 섞이지 않는지.
//! P: 모듈이 꽂은 파일(core.file_pins, 081)은 본문에 없고 유예가 지나도 지우지 않는지. 핀을 빼면 다시 치우는지.

mod common;

use common::*;
use engram_core::pg::lit_str;
use engram_testkit::db::TestDb;
use engram_testkit::{Checks, Value, json};

/// 넣은 결과, 거절이면 그 코드.
fn put(c: &Core, name: &str, mime: &str, hex: &str) -> Result<Value, String> {
    let sql =
        format!("select core.file_add({}, {}, 'user', {}, {}, {})", lit_str(&c.host), c.epoch, lit_str(name), lit_str(mime), lit_str(hex));
    c.try_call(&sql).map_err(|e| reject::<()>(Err(e)).unwrap_or_default())
}

fn add(c: &Core, name: &str, n: u8) -> i64 {
    id(&put(c, name, "application/pdf", &format!("255044462d{n:02x}")).unwrap())
}

fn sweep(c: &Core, apply: bool) -> Value {
    c.call(&format!("select core.file_sweep({}, {}, {apply})", lit_str(&c.host), c.epoch))
}

fn marks(c: &Core) -> Vec<(i64, bool)> {
    let rows = c.rows("select id, unused_since is not null as marked from core.files order by id");
    rows.as_array().unwrap().iter().map(|r| (id(r), r["marked"] == true)).collect()
}

fn age(c: &Core, f: i64, back: &str) {
    c.scalar(&format!("update core.files set unused_since = now() - {}::interval where id = {f} returning id", lit_str(back)));
}

fn body(c: &Core, it: &Value, text: &str) -> Value {
    let now = c.rows(&format!("select version from core.items where id = {}", id(it)))[0]["version"].as_i64().unwrap();
    c.update(id(it), now, &json!({"body": text}), O).unwrap()
}

#[test]
fn add_and_get() {
    let mut ck = Checks::new("files A");
    let db = TestDb::migrated("files_add");
    let c = Core::new(&db);
    let first = put(&c, " 보고서.pdf ", "application/pdf", "255044462d").unwrap();
    let got = c.call(&format!("select core.file_get({})", id(&first)));
    ck.check_d(
        "A1 넣은 파일을 이름(앞뒤 공백 뺌)·종류·바이트 그대로 읽는다",
        first["bytes"] == 5
            && first["name"] == "보고서.pdf"
            && got == json!({"id": id(&first), "name": "보고서.pdf", "mime": "application/pdf", "bytes": 5, "hex": "255044462d"}),
        format!("{first} {got}"),
    );
    let again = put(&c, "보고서.pdf", "application/pdf", "255044462d").unwrap();
    let other = put(&c, "사본.pdf", "application/pdf", "255044462d").unwrap();
    ck.check_d(
        "A2 같은 바이트·이름은 같은 번호, 이름이 다르면 새 번호",
        id(&again) == id(&first) && id(&other) != id(&first),
        format!("{again} {other}"),
    );
    let odd = put(&c, "a.bin", "Text/HTML; x", "00").unwrap();
    let mime = c.call(&format!("select core.file_get({})", id(&odd)))["mime"].clone();
    ck.check_d("A3 모양이 틀린 종류는 application/octet-stream 으로 둔다", mime == "application/octet-stream", &mime);
    let bads = [
        put(&c, "", "text/plain", "00"),
        put(&c, "a/b", "text/plain", "00"),
        put(&c, "a\nb", "text/plain", "00"),
        put(&c, &"가".repeat(201), "text/plain", "00"),
        put(&c, "a", "text/plain", "0"),
        put(&c, "a", "text/plain", "AB"),
        put(&c, "a", "text/plain", ""),
    ];
    let codes: Vec<_> = bads.iter().map(|b| b.clone().err()).collect();
    ck.check_d(
        "A4 이름과 글자 모양을 가린다",
        codes[..4].iter().all(|c| c.as_deref() == Some("bad_file_name")) && codes[4..].iter().all(|c| c.as_deref() == Some("bad_file")),
        format!("{codes:?}"),
    );
    let none = c.scalar("select core.file_get(999999) is null");
    ck.check_d("A5 없는 번호는 null", none == "t", &none);
    let stale = reject(c.run(&format!("select core.file_add({}, {}, 'user', 'a', 'text/plain', '00')", lit_str(&c.host), c.epoch + 1)));
    ck.check_d("A6 다른 epoch 는 거절", stale.as_deref() == Some("epoch_mismatch"), format!("{stale:?}"));
}

#[test]
fn sweep_marks_then_deletes() {
    let mut ck = Checks::new("files S");
    let db = TestDb::migrated("files_sweep");
    let c = Core::new(&db);
    let [a, b, orphan] = [("가.pdf", 1), ("나.pdf", 2), ("다.pdf", 3)].map(|(n, k)| add(&c, n, k));
    let note =
        o(&c, "note", "파일 든 글", json!({"body": format!("[가.pdf](/file/{a}) 그리고 [나.pdf](/file/{b}) ![그림](/img/{orphan})")}));
    let look = sweep(&c, false);
    ck.check_d(
        "S1 미리 보기는 안 쓰이는 파일만 보여 주고 바꾸지 않는다. `/img/번호` 는 파일을 붙잡지 않는다",
        look["applied"] == false
            && look["unused"].as_array().is_some_and(|u| u.len() == 1 && id(&u[0]) == orphan)
            && marks(&c).iter().all(|m| !m.1),
        &look,
    );
    let first = sweep(&c, true);
    ck.check_d("S2 처음 돌리면 표식만 단다", first["marked"] == 1 && first["deleted"] == 0, &first);
    body(&c, &note, &format!("[가.pdf](/file/{a})"));
    sweep(&c, true);
    age(&c, b, "8 days");
    age(&c, orphan, "6 days");
    let swept = sweep(&c, true);
    ck.check_d(
        "S3 유예가 지난 것만 지운다",
        swept["deleted"] == 1 && marks(&c) == [(a, false), (orphan, true)],
        format!("{swept} {:?}", marks(&c)),
    );
    let same = add(&c, "다.pdf", 3);
    ck.check_d(
        "S4 같은 파일을 다시 붙이면 표식이 풀린다",
        same == orphan && marks(&c) == [(a, false), (orphan, false)],
        format!("{:?}", marks(&c)),
    );
    let imgs = c.call(&format!("select core.image_sweep({}, {}, false)", lit_str(&c.host), c.epoch));
    ck.check_d("S5 그림 치우기는 파일 표를 보지 않는다", imgs["unused"] == json!([]), &imgs);
}

fn pin(c: &Core, f: i64, owner: &str, on: bool) -> Result<String, String> {
    let fname = if on { "file_pin" } else { "file_unpin" };
    c.try_call(&format!("select to_jsonb(core.{fname}({}, {}, {f}, {}))", lit_str(&c.host), c.epoch, lit_str(owner)))
        .map(|v| v.to_string())
        .map_err(|e| reject::<()>(Err(e)).unwrap_or_default())
}

#[test]
fn pinned_files_survive_sweep() {
    let mut ck = Checks::new("files P");
    let db = TestDb::migrated("files_pin");
    let c = Core::new(&db);
    let [receipt, loose] = [("영수증.jpg", 1), ("버린.pdf", 2)].map(|(n, k)| add(&c, n, k));
    sweep(&c, true);
    let first = pin(&c, receipt, "ledger", true);
    let again = pin(&c, receipt, "ledger", true);
    ck.check_d(
        "P1 꽂으면 true, 다시 꽂으면 false. 꽂으면 지울 표식이 풀린다",
        first.as_deref() == Ok("true") && again.as_deref() == Ok("false") && marks(&c) == [(receipt, false), (loose, true)],
        format!("{first:?} {again:?} {:?}", marks(&c)),
    );
    let look = sweep(&c, false);
    ck.check_d(
        "P2 꽂힌 파일은 안 쓰이는 목록에 없다",
        look["unused"].as_array().is_some_and(|u| u.len() == 1 && id(&u[0]) == loose),
        &look,
    );
    age(&c, receipt, "30 days");
    age(&c, loose, "30 days");
    let swept = sweep(&c, true);
    ck.check_d(
        "P3 유예가 지나도 꽂힌 파일은 지우지 않는다(표식도 풀린다)",
        swept["deleted"] == 1 && marks(&c) == [(receipt, false)],
        format!("{swept} {:?}", marks(&c)),
    );
    let del = |f: i64| c.run(&format!("select core.gate({}, {}); delete from core.files where id = {f}", lit_str(&c.host), c.epoch));
    let (gone, other) = (del(receipt), del(999_999));
    ck.check_d("P4 꽂힌 파일은 직접 지울 수도 없다", gone.is_err() && other.is_ok(), format!("{gone:?} {other:?}"));
    let bad = [pin(&c, 999_999, "ledger", true), pin(&c, receipt, "Ledger", true), pin(&c, receipt, "", true)];
    ck.check_d(
        "P5 없는 파일은 not_found, 모듈 이름 모양이 틀리면 invalid_change",
        bad[0].as_ref().err().map(String::as_str) == Some("not_found")
            && bad[1..].iter().all(|b| b.as_ref().err().map(String::as_str) == Some("invalid_change")),
        format!("{bad:?}"),
    );
    let out = pin(&c, receipt, "ledger", false);
    let none = pin(&c, receipt, "ledger", false);
    sweep(&c, true);
    age(&c, receipt, "8 days");
    let swept = sweep(&c, true);
    ck.check_d(
        "P6 핀을 빼면 true(없던 핀은 false), 그 뒤로는 보통 파일처럼 치운다",
        out.as_deref() == Ok("true") && none.as_deref() == Ok("false") && swept["deleted"] == 1 && marks(&c).is_empty(),
        format!("{out:?} {none:?} {swept}"),
    );
    let stale = reject(c.run(&format!("select core.file_pin({}, {}, {loose}, 'ledger')", lit_str(&c.host), c.epoch + 1)));
    ck.check_d("P7 다른 epoch 는 거절", stale.as_deref() == Some("epoch_mismatch"), format!("{stale:?}"));
}
