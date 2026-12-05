//! 안 쓰는 그림 치우기(마이그레이션 053). 시험 DB `rt_images_*` 만 쓴다.
//!
//! S: 지금 본문에 없는 그림에 표식을 달고, 유예가 지난 것만 지우는지. 글자를 되돌리거나 다시 붙여 넣으면 표식이 풀리는지.
//!    옛 판과 원문에 남은 글자는 그림을 붙잡지 않는지.
//! U: 052 까지만 올린 DB 에 넣어 둔 그림이 053 을 올린 뒤에도 그대로이고 표식 없이 시작하는지.

mod common;

use common::*;
use engram_core::pg::lit_str;
use engram_testkit::db::TestDb;
use engram_testkit::{Checks, Value, json, last_line};

/// PNG 머리 바이트 뒤에 `n` 을 붙인 그림. 바이트가 다르면 번호도 다르다.
fn add(c: &Core, n: u8) -> i64 {
    let hex = format!("89504e470d0a1a0a{n:02x}");
    id(&c.call(&format!("select core.image_add({}, {}, 'user', 'image/png', {})", lit_str(&c.host), c.epoch, lit_str(&hex))))
}

fn sweep(c: &Core, apply: bool) -> Value {
    c.call(&format!("select core.image_sweep({}, {}, {apply})", lit_str(&c.host), c.epoch))
}

/// `[(번호, 표식이 있는가)]`.
fn marks(c: &Core) -> Vec<(i64, bool)> {
    let rows = c.rows("select id, unused_since is not null as marked from core.images order by id");
    rows.as_array().unwrap().iter().map(|r| (id(r), r["marked"] == true)).collect()
}

fn age(c: &Core, img: i64, back: &str) {
    c.scalar(&format!("update core.images set unused_since = now() - {}::interval where id = {img} returning id", lit_str(back)));
}

fn body(c: &Core, it: &Value, text: &str) -> Value {
    let now = c.rows(&format!("select version from core.items where id = {}", id(it)))[0]["version"].as_i64().unwrap();
    c.update(id(it), now, &json!({"body": text}), O).unwrap()
}

#[test]
fn sweep_marks_then_deletes() {
    let mut ck = Checks::new("images S");
    let db = TestDb::migrated("images_sweep");
    let c = Core::new(&db);
    let [a, b, orphan] = [1, 2, 3].map(|n| add(&c, n));
    let note = o(&c, "note", "그림 든 글", json!({"body": format!("앞 ![그림](/img/{a}) 뒤 ![둘](/img/{b})")}));

    let look = sweep(&c, false);
    ck.check_d(
        "S1 미리 보기는 안 쓰이는 그림만 보여 주고 아무것도 바꾸지 않는다",
        look["applied"] == false
            && look["unused"].as_array().is_some_and(|u| u.len() == 1 && id(&u[0]) == orphan)
            && marks(&c).iter().all(|m| !m.1),
        &look,
    );
    let first = sweep(&c, true);
    ck.check_d(
        "S2 처음 돌리면 표식만 달고 지우지 않는다",
        first["marked"] == 1 && first["deleted"] == 0 && marks(&c) == [(a, false), (b, false), (orphan, true)],
        &first,
    );
    age(&c, orphan, "6 days 23 hours");
    let early = sweep(&c, true);
    ck.check_d("S3 유예 7일이 안 지났으면 남는다", early["deleted"] == 0 && marks(&c).len() == 3, &early);

    body(&c, &note, &format!("앞 ![그림](/img/{a}) 뒤"));
    let dropped = sweep(&c, true);
    ck.check_d(
        "S4 본문에서 글자를 지우면 옛 판과 원문에 글자가 남아 있어도 표식이 달린다",
        dropped["marked"] == 1 && marks(&c) == [(a, false), (b, true), (orphan, true)],
        &dropped,
    );
    body(&c, &note, &format!("앞 ![그림](/img/{a}) 뒤 ![둘](/img/{b})"));
    let back = sweep(&c, true);
    ck.check_d("S5 글자를 되돌리면 표식이 풀린다", back["deleted"] == 0 && marks(&c) == [(a, false), (b, false), (orphan, true)], &back);

    age(&c, orphan, "8 days");
    let same = add(&c, 3);
    ck.check_d(
        "S6 같은 바이트를 다시 붙여 넣으면 같은 번호이고 표식이 풀린다",
        same == orphan && marks(&c) == [(a, false), (b, false), (orphan, false)],
        format!("{same} {:?}", marks(&c)),
    );

    body(&c, &note, &format!("![둘](/img/{b})"));
    sweep(&c, true);
    age(&c, a, "8 days");
    age(&c, orphan, "8 days");
    age(&c, b, "8 days");
    let swept = sweep(&c, true);
    ck.check_d(
        "S7 유예가 지난 것만 지우고, 표식이 묵었어도 지금 본문에 있으면 남기며 표식을 푼다",
        swept["deleted"] == 2 && swept["deleted_bytes"] == 18 && swept["unused"] == json!([]) && marks(&c) == [(b, false)],
        &swept,
    );
    let gone = c.scalar(&format!("select core.image_get({a}) is null"));
    ck.check_d("S8 지운 번호는 읽으면 없다", gone == "t", &gone);
    let stale = reject(c.run(&format!("select core.image_sweep({}, {}, true)", lit_str(&c.host), c.epoch + 1)));
    ck.check_d("S9 다른 epoch 는 거절", stale.as_deref() == Some("epoch_mismatch"), format!("{stale:?}"));
}

#[test]
fn upgrade_052_053() {
    let mut ck = Checks::new("images U");
    let db = TestDb::empty("images_up");
    let c = Core::new(&db);
    let up52 = migrate_upto(&db, Some(52));
    ck.check_d("U0 001~052 만 적용", up52.status.success() && version(&db) == 52, last_line(&stdout(&up52)));
    let old = add(&c, 9);
    let up = migrate_upto(&db, None);
    let again = add(&c, 9);
    ck.check_d(
        "U1 053 을 올려도 있던 그림은 그대로이고 표식 없이 시작하며, 같은 바이트는 여전히 같은 번호다",
        up.status.success() && again == old && marks(&c) == [(old, false)],
        format!("{} {old} {again} {:?}", last_line(&stdout(&up)), marks(&c)),
    );
}
