//! 시험 DB 와 빈 포트만 쓴다.
//! R2 의 칸 셈(`cells`)은 실행 파일 안 함수다. 같은 값은 `src/routine.rs` 의 단위 시험 `cells_match_the_python_test` 가 본다.
//! 기대값 셈에 쓰는 다음 열쇠는 아래 `next_key` 가 센다.

mod common;

use std::collections::BTreeSet;
use std::fs::File;
use std::sync::atomic::{AtomicUsize, Ordering};

use common::{Api, Core, form, q, s, start_api, strs, together, with};
use engram_core::pg::lit_str;
use engram_testkit::db::{TestDb, base};
use engram_testkit::{Checks, Tmp, Value, json};

type Job<'a> = Box<dyn FnOnce() -> (u16, Value) + Send + 'a>;

const EVERY: [i64; 7] = [1, 2, 3, 4, 5, 6, 7];

struct R<'a> {
    api: &'a Api,
    seq: AtomicUsize,
}

impl R<'_> {
    /// `edit(op, actor="user", **kw)`.
    fn edit(&self, op: Value, kw: Value) -> (u16, Value) {
        self.api.post("/routine", &with(&json!({"actor": "user", "op": op}), kw))
    }

    fn ed(&self, op: &str, kw: Value) -> (u16, Value) {
        self.edit(json!(op), kw)
    }

    /// `view(lo=None, hi=None)`.
    fn view(&self, lo: Option<&str>, hi: Option<&str>) -> (u16, Value) {
        let pairs: Vec<(&str, &str)> =
            [("from", lo), ("to", hi)].into_iter().filter_map(|(k, v)| v.filter(|v| !v.is_empty()).map(|v| (k, v))).collect();
        let qs = form(&pairs);
        self.api.get(&format!("/routines{}", if qs.is_empty() { String::new() } else { format!("?{qs}") }))
    }

    fn span(&self, lo: &str, hi: &str) -> Value {
        self.view(Some(lo), Some(hi)).1
    }

    /// `tick(day, keys, value="했음")`.
    fn tick(&self, day: &str, keys: &[&str], value: &str) -> (u16, Value) {
        let n = self.seq.fetch_add(1, Ordering::SeqCst);
        let set: serde_json::Map<String, Value> = keys.iter().map(|k| ((*k).to_owned(), json!(value))).collect();
        self.api.post(
            "/daily",
            &json!({"actor": "mybot", "type": "루틴", "day": day, "set": set, "source_key": format!("mybot:dm:{n}"), "text": format!("말 {n}")}),
        )
    }

    /// `types()`. 이름으로 찾는다.
    fn types(&self) -> Value {
        self.api.get("/types").1
    }

    fn typ(&self, name: &str) -> Value {
        self.types().as_array().and_then(|a| a.iter().find(|t| t["name"] == name)).cloned().unwrap_or(Value::Null)
    }

    fn routines(&self) -> Value {
        self.typ("루틴")
    }

    fn field(&self, key: &str) -> Value {
        self.routines()["props"].as_array().and_then(|a| a.iter().find(|p| p["name"] == key)).cloned().unwrap_or(Value::Null)
    }

    fn put_routines(&self, props: &Value, version: &Value) -> (u16, Value) {
        self.api.put("/type", &json!({"actor": "user", "name": "루틴", "kind": "note", "props": props, "expected_version": version}))
    }
}

fn row(out: &Value, key: &str) -> Value {
    out["routines"].as_array().and_then(|a| a.iter().find(|r| r["key"] == key)).cloned().unwrap_or(Value::Null)
}

fn rdef(key: &str, label: &str, plan: Value) -> Value {
    json!({"name": key, "label": label, "format": "select", "options": ["했음"], "plan": plan})
}

fn korean(r: &(u16, Value)) -> bool {
    r.1["detail"].as_str().unwrap_or("").chars().any(|c| ('가'..='힣').contains(&c))
}

/// 다음 루틴 열쇠(`r` 뒤 가장 큰 번호 + 1). 기대값 셈이다.
fn next_key(props: &Value) -> String {
    let top = props.as_array().unwrap().iter().map(|p| p["name"].as_str().unwrap()[1..].parse::<i64>().unwrap()).max().unwrap_or(0);
    format!("r{}", top + 1)
}

/// `re.fullmatch(r"r[1-9][0-9]*", k)`.
fn is_key(k: &str) -> bool {
    let d = k.strip_prefix('r').unwrap_or("");
    !d.is_empty() && !d.starts_with('0') && d.bytes().all(|b| b.is_ascii_digit())
}

/// `[{**p, **kw} if p["name"] == key else p for p in props]`.
fn swap(props: &Value, key: &str, kw: Value) -> Value {
    Value::Array(props.as_array().unwrap().iter().map(|p| if p["name"] == key { with(p, kw.clone()) } else { p.clone() }).collect())
}

fn plus(props: &Value, more: &[Value]) -> Value {
    let mut v = props.as_array().cloned().unwrap_or_default();
    v.extend_from_slice(more);
    Value::Array(v)
}

fn err(r: &(u16, Value)) -> (u16, Value) {
    (r.0, r.1["error"].clone())
}

fn rkey(r: &(u16, Value)) -> Value {
    r.1["routine"]["key"].clone()
}

#[test]
fn routine() {
    let mut c = Checks::new("routine");
    let db = TestDb::migrated("routine");
    let core = Core::new(&db);
    let work = Tmp::new("routine");
    let conf = common::conf(&work, "engram.toml", &[("engram_actors", strs(&["mybot", "user", "other"])), ("owner_actor", s("user"))]);
    let log = File::create(work.join("api.log")).unwrap();
    let host = base().primary_host().to_owned();
    let api = start_api(&conf, &db.name, &[("ENGRAM_SELF_HOST", host.as_str())], Some(&log));
    let r = R { api: &api, seq: AtomicUsize::new(1) };
    let written = || (core.call(&format!("select count(*) from core.type_events where name = {}", lit_str("루틴"))), core.counts());
    let today = core.call("select to_jsonb((now() at time zone core.tz())::date)").as_str().unwrap().to_owned();
    let day = |n: i64| common::ymd(&today).days(n).fmt("%Y-%m-%d");
    let weekday = |n: i64| common::weekday(common::ymd(&day(n))) + 1;
    let errs = |e: &str| (400u16, json!(e));

    let (st, empty) = r.view(None, None);
    let (s2, ranged) = r.view(Some(&day(-30)), Some(&day(0)));
    let (s3, missing) = r.ed("pause", json!({"name": "피아노"}));
    c.check_d(
        "R11 틀이 없으면 GET /routines 는 200 과 빈 routines 이고, 정의 바꾸기는 400 unknown_routine",
        (st, s2, s3) == (200, 200, 400)
            && empty == json!({"today": today, "from": today, "to": today, "version": null, "routines": []})
            && ranged["routines"] == json!([])
            && (&ranged["from"], &ranged["to"]) == (&json!(day(-30)), &json!(today))
            && missing["error"] == "unknown_routine",
        format!("{empty} {ranged} {missing}"),
    );

    let spans = [
        r.view(Some(&day(-61)), Some(&day(0))),
        r.view(Some(&day(-62)), Some(&day(0))),
        r.view(Some(&day(0)), Some(&day(-1))),
        r.view(Some("2026-02-30"), None),
    ];
    c.check_d(
        "R12 기간은 62일까지이고 63일, 거꾸로 된 기간, 없는 날은 400",
        spans.iter().map(|x| x.0).collect::<Vec<_>>() == [200, 400, 400, 400]
            && spans[0].1["routines"].as_array().map(Vec::len) == Some(0)
            && spans[1..].iter().all(|x| x.1["error"] == "bad_request"),
        format!("{spans:?}"),
    );

    let added: Vec<(u16, Value)> = [("피아노", json!([5, 1, 3])), ("산책", json!(EVERY)), ("줄넘기", json!([2]))]
        .into_iter()
        .map(|(n, d)| r.ed("add", json!({"name": n, "days": d})))
        .collect();
    let t = r.routines();
    c.check_d(
        "R1 add 셋이 판 1, 2, 3 과 key r1, r2, r3 을 차례로 내고, 칸 정의에 label 과 날짜 붙은 plan 이 그대로 남는다",
        added.iter().all(|a| a.0 == 200)
            && added.iter().map(|(_, o)| (o["version"].clone(), o["noop"].clone(), o["routine"]["key"].clone())).collect::<Vec<_>>()
                == [(json!(1), json!(false), json!("r1")), (json!(2), json!(false), json!("r2")), (json!(3), json!(false), json!("r3"))]
            && added[0].1["routine"] == json!({"key": "r1", "label": "피아노", "days": [1, 3, 5], "state": "active", "since": today})
            && (&t["kind"], &t["version"]) == (&json!("note"), &json!(3))
            && t["props"]
                == json!([
                    rdef("r1", "피아노", json!([{"from": today, "days": [1, 3, 5]}])),
                    rdef("r2", "산책", json!([{"from": today, "days": EVERY}])),
                    rdef("r3", "줄넘기", json!([{"from": today, "days": [2]}]))
                ]),
        format!("{added:?} {t}"),
    );

    let before = written();
    let (st, out) = r.tick(&day(-3), &["r1"], "응");
    c.check_d(
        "R10 체크 값 응은 400 invalid_props 이고 아무것도 쓰지 않는다",
        st == 400 && out["error"] == "invalid_props" && written() == before,
        &out,
    );

    let past = json!([
        rdef("r1", "피아노", json!([{"from": day(-30), "days": [1, 3, 5]}])),
        rdef("r2", "산책", json!([{"from": day(-30), "days": EVERY}])),
        rdef("r3", "줄넘기", json!([{"from": day(-30), "days": [2]}]))
    ]);
    let v4 = core.call(&format!(
        "select to_jsonb(core.put_type({}, {}, 'user', {}, 'note', array[]::text[], '[]', {}::jsonb, 3))",
        lit_str(&core.host),
        core.epoch,
        lit_str("루틴"),
        lit_str(&past.to_string())
    ));
    for n in -30..0 {
        let mut keys = Vec::new();
        if weekday(n) == 1 {
            keys.push("r1");
        }
        if [-1, -2, -5].contains(&n) {
            keys.push("r2");
        }
        if n == -10 {
            keys.push("r3");
        }
        if !keys.is_empty() {
            r.tick(&day(n), &keys, "했음");
        }
    }
    let then = r.span(&day(-30), &day(0));
    let (st, out) = r.ed("set", json!({"name": "피아노", "days": [4, 2]}));
    let now = r.span(&day(-30), &day(0));
    let has = |v: &Value, x: &str| v.as_array().is_some_and(|a| a.contains(&json!(x)));
    let heads = |v: &Value| -> Vec<Value> {
        v["routines"].as_array().map_or_else(Vec::new, |a| {
            a.iter().map(|r| json!(r["cells"].as_array().map_or(&[][..], |c| &c[..c.len().saturating_sub(1)]))).collect()
        })
    };
    let last = |v: &Value| v.as_array().and_then(|a| a.last()).cloned().unwrap_or(Value::Null);
    c.check_d(
        "R3 set --days 는 오늘부터 새 줄이고 어제까지의 칸은 앞뒤로 같다. 오늘 칸만 새 요일로 계산한다",
        v4 == 4
            && st == 200
            && out["version"] == 5
            && out["routine"] == json!({"key": "r1", "label": "피아노", "days": [2, 4], "state": "active", "since": today})
            && r.field("r1")["plan"] == json!([{"from": day(-30), "days": [1, 3, 5]}, {"from": today, "days": [2, 4]}])
            && has(&row(&then, "r1")["cells"], "done")
            && has(&row(&then, "r2")["cells"], "missed")
            && heads(&now) == heads(&then)
            && last(&row(&now, "r1")["cells"]) == if [2, 4].contains(&weekday(0)) { "due" } else { "free" },
        format!("{out} {then} {now}"),
    );

    let (st, out) = r.ed("set", json!({"name": "피아노", "days": [4]}));
    let (s2, same) = r.ed("set", json!({"name": "피아노", "days": [4]}));
    c.check_d(
        "R4 같은 날 두 번 바꾸면 오늘 줄 하나를 고치고, 같은 요일로 다시 바꾸면 noop",
        (st, s2) == (200, 200)
            && out["version"] == 6
            && same == with(&out, json!({"noop": true}))
            && r.field("r1")["plan"] == json!([{"from": day(-30), "days": [1, 3, 5]}, {"from": today, "days": [4]}]),
        format!("{out} {same}"),
    );

    let (paused, again) = (r.ed("pause", json!({"name": "산책"})).1, r.ed("pause", json!({"name": "산책"})).1);
    let resting = row(&r.view(None, None).1, "r2");
    let (resumed, twice) = (r.ed("resume", json!({"name": "산책"})).1, r.ed("resume", json!({"name": "산책"})).1);
    let back = row(&r.view(None, None).1, "r2");
    c.check_d(
        "R5 pause 는 오늘부터 쉬어 그날 칸이 none 이고, resume 은 가장 최근 요일로 돌아온다. 같은 날 쉬었다 다시 하면 plan 과 since 가 처음 그대로이고 \
         이미 그 상태면 noop",
        [&paused["version"], &paused["noop"], &again["version"], &again["noop"]] == [&json!(7), &json!(false), &json!(7), &json!(true)]
            && paused["routine"] == json!({"key": "r2", "label": "산책", "days": [], "state": "paused", "since": today})
            && resting["cells"] == json!(["none"])
            && [&resumed["version"], &twice["version"], &twice["noop"]] == [&json!(8), &json!(8), &json!(true)]
            && resumed["routine"] == json!({"key": "r2", "label": "산책", "days": EVERY, "state": "active", "since": day(-30)})
            && r.field("r2")["plan"] == json!([{"from": day(-30), "days": EVERY}])
            && back["cells"] == json!(["due"]),
        format!("{paused} {again} {resting} {resumed} {twice} {back}"),
    );

    let (st, renamed) = r.ed("set", json!({"name": "산책", "new_name": "걷기"}));
    let (s2, old) = r.ed("pause", json!({"name": "산책"}));
    let (s3, fresh) = r.ed("add", json!({"name": "산책", "days": EVERY}));
    let v = r.span(&day(-30), &day(0));
    let (walk, new) = (row(&v, "r2"), row(&v, "r4"));
    let notes = api.get(&format!("/daily?day={}&type={}", day(-1), q("루틴"))).1;
    let new_cells = new["cells"].as_array().cloned().unwrap_or_default();
    let head: BTreeSet<String> =
        new_cells[..new_cells.len().saturating_sub(1)].iter().map(|x| x.as_str().unwrap_or("").to_owned()).collect();
    c.check_d(
        "R7 set --name 은 label 만 바꾸고 key 와 지난 체크는 그대로다. 옛 label 은 unknown_routine 이고, 옛 label 로 add 하면 새 key 이며 지난 칸은 모두 none",
        (st, s2, s3) == (200, 400, 200)
            && renamed["routine"]["key"] == "r2"
            && renamed["routine"]["label"] == "걷기"
            && old["error"] == "unknown_routine"
            && fresh["routine"]["key"] == "r4"
            && walk["label"] == "걷기"
            && [-1i64, -2, -5].iter().all(|n| walk["cells"][(30 + n) as usize] == "done")
            && new["label"] == "산책"
            && head == BTreeSet::from(["none".to_owned()])
            && new_cells.last() == Some(&json!("due"))
            && notes[0]["props"]["r2"] == "했음"
            && notes[0]["props"].as_object().is_some_and(|o| o.keys().all(|k| is_key(k))),
        format!("{renamed} {old} {fresh} {walk} {new} {notes}"),
    );

    let (st, gone) = r.ed("remove", json!({"name": "줄넘기"}));
    let (s2, gone2) = r.ed("remove", json!({"key": "r4"}));
    let (s3, again) = r.ed("remove", json!({"key": "r3"}));
    let (s4, dead) = r.ed("pause", json!({"key": "r3"}));
    let v = r.span(&day(-30), &day(0));
    let (s5, more) = r.ed("add", json!({"name": "수채화", "days": [1]}));
    let t = r.routines();
    let props = t["props"].as_array().cloned().unwrap_or_default();
    let r3 = row(&v, "r3");
    c.check_d(
        "R6 remove 는 노트가 있든 없든 ended 줄을 붙이고 칸과 key 를 남긴다. 지난 체크는 남고, 다시 빼면 noop, 뺀 루틴은 다른 바꾸기를 받지 않고, 다음 add 는 가장 큰 번호 다음 key",
        (st, s2, s3, s4, s5) == (200, 200, 200, 400, 200)
            && (&gone["routine"]["state"], &gone2["routine"]["state"]) == (&json!("ended"), &json!("ended"))
            && again["noop"] == true
            && dead["error"] == "unknown_routine"
            && props.iter().map(|p| p["name"].clone()).collect::<Vec<_>>() == ["r1", "r2", "r3", "r4", "r5"].map(|k| json!(k))
            && props.get(2..4).is_some_and(|p| p.iter().all(|p| last(&p["plan"]) == json!({"from": today, "state": "ended"})))
            && r3["state"] == "ended"
            && r3["cells"][20] == "done"
            && last(&r3["cells"]) == "none"
            && more["routine"]["key"] == "r5",
        format!("{gone} {gone2} {again} {dead} {r3} {more} {t}"),
    );

    r.ed("pause", json!({"name": "수채화"}));
    let cur = r.routines();
    let (v0, before) = (cur["version"].clone(), written());
    let put = |props: Value, name: &str| {
        api.put("/type", &json!({"actor": "user", "name": name, "kind": "note", "props": props, "expected_version": v0}))
    };
    let r1_plan_rev = json!(r.field("r1")["plan"].as_array().unwrap().iter().rev().collect::<Vec<_>>());
    let cp = &cur["props"];
    let refused: Vec<(&str, (u16, Value), u16, &str)> = vec![
        ("없는 이름", r.ed("set", json!({"name": "없는것", "days": [1]})), 400, "unknown_routine"),
        ("하는 루틴과 겹친 이름", r.ed("add", json!({"name": "피아노", "days": [1]})), 409, "routine_exists"),
        ("쉬는 루틴과 겹친 이름", r.ed("add", json!({"name": "수채화", "days": [2]})), 409, "routine_exists"),
        ("겹치게 이름 바꾸기", r.ed("set", json!({"name": "걷기", "new_name": "피아노"})), 409, "routine_exists"),
        ("빈 days", r.ed("add", json!({"name": "요가", "days": []})), 400, "bad_request"),
        ("요일 8", r.ed("add", json!({"name": "요가", "days": [8]})), 400, "bad_request"),
        ("겹친 요일", r.ed("add", json!({"name": "요가", "days": [1, 1]})), 400, "bad_request"),
        ("41자", r.ed("add", json!({"name": "가".repeat(41), "days": [1]})), 400, "bad_request"),
        ("보이지 않는 글자", r.ed("add", json!({"name": "요\u{200d}가", "days": [1]})), 400, "bad_request"),
        ("key 와 name 함께", r.ed("pause", json!({"name": "걷기", "key": "r2"})), 400, "bad_request"),
        ("글이 아닌 op", r.edit(json!(["add"]), json!({"name": "요가", "days": [1]})), 400, "bad_request"),
        ("요일도 이름도 없는 set", r.ed("set", json!({"name": "걷기"})), 400, "bad_request"),
        ("비밀값", r.ed("add", json!({"name": "password=x1", "days": [1]})), 422, "secret"),
        (
            "다른 틀의 plan",
            put(json!([{"name": "오전", "format": "text", "plan": [{"from": today, "days": [1]}]}]), "날씨"),
            400,
            "invalid_type",
        ),
        ("차례가 뒤바뀐 plan", put(swap(cp, "r1", json!({"plan": r1_plan_rev})), "루틴"), 400, "invalid_type"),
        ("지금 key 빼기", put(json!(cp.as_array().unwrap()[1..]), "루틴"), 400, "invalid_type"),
        ("key 모양", put(plus(cp, &[rdef("swim", "요가", json!([{"from": today, "days": [1]}]))]), "루틴"), 400, "invalid_type"),
        ("aliases", put(swap(cp, "r1", json!({"aliases": ["건반"]})), "루틴"), 400, "invalid_type"),
    ];
    let wrong: Vec<_> =
        refused.iter().filter(|(_, x, code, why)| err(x) != (*code, json!(why))).map(|(k, x, ..)| format!("{k}: {x:?}")).collect();
    let keyed: Vec<Value> = ["차례가 뒤바뀐 plan", "지금 key 빼기", "aliases"]
        .iter()
        .map(|k| refused.iter().find(|x| x.0 == *k).unwrap().1.1["key"].clone())
        .collect();
    c.check_d(
        "R8 없는 이름, 살아 있거나 쉬는 루틴과 겹친 이름, 틀린 days, 41자, 다른 틀의 plan, 뒤바뀐 plan, key 빼기, key 모양, aliases 는 거절하고 아무것도 쓰지 않는다",
        wrong.is_empty() && keyed == vec![json!("r1"); 3] && written() == before && r.routines()["version"] == v0 && r.typ("날씨").is_null(),
        format!("{wrong:?} {keyed:?}"),
    );

    let (st, reused) = r.ed("add", json!({"name": "줄넘기", "days": [2]}));
    c.check_d("R8 뺀 루틴과 같은 이름의 add 는 받고 새 key 다", st == 200 && reused["routine"]["key"] == "r6", &reused);

    let v1 = r.routines()["version"].as_i64().unwrap();
    let (st, stale) = r.ed("add", json!({"name": "피리", "days": [1], "expected_version": v1 - 1}));
    let unchanged = r.routines()["version"] == v1;
    let pair = together(vec![
        Box::new(|| r.ed("add", json!({"name": "하나", "days": [1]}))) as Job<'_>,
        Box::new(|| r.ed("add", json!({"name": "둘", "days": [2]}))),
    ]);
    let (one, two) = (&pair[0], &pair[1]);
    let (s3, ok) = r.ed("add", json!({"name": "피리", "days": [1], "expected_version": v1 + 2}));
    let t = r.routines();
    let labels: Vec<Value> =
        t["props"].as_array().map_or_else(Vec::new, |a| a.iter().skip(6).take(2).map(|p| p["label"].clone()).collect());
    let pair_keys: BTreeSet<String> = [rkey(one), rkey(two)].iter().map(|k| k.as_str().unwrap_or("").to_owned()).collect();
    c.check_d(
        "R9 낡은 expected_version 은 409 와 지금 목록이고 아무것도 쓰지 않는다. 판 없이 두 스레드가 다른 이름을 add 하면 둘 다 남는다",
        st == 409
            && stale["error"] == "version_conflict"
            && stale["version"] == v1
            && unchanged
            && stale["routines"].as_array().map(|a| a.iter().map(|x| x["key"].clone()).collect::<Vec<_>>())
                == Some((1..=6).map(|n| json!(format!("r{n}"))).collect())
            && stale["routines"][0] == json!({"key": "r1", "label": "피아노", "days": [4], "state": "active", "since": today})
            && (one.0, two.0, s3) == (200, 200, 200)
            && pair_keys == BTreeSet::from(["r7".to_owned(), "r8".to_owned()])
            && ok["routine"]["key"] == "r9"
            && t["version"] == v1 + 3
            && (labels == [json!("하나"), json!("둘")] || labels == [json!("둘"), json!("하나")]),
        format!("{stale} {one:?} {two:?} {ok} {t}"),
    );

    let cur = r.routines();
    let (s0, _) = r.put_routines(&plus(&cur["props"], &[rdef("r10", "단소", json!([{"from": today, "days": [1]}]))]), &cur["version"]);
    let (st, out) = r.ed("add", json!({"name": "오카리나", "days": [2]}));
    c.check_d(
        "R6 다음 key 는 지금 정의의 가장 큰 번호에 1을 더한 것이고, PUT /type 으로 그 key 를 더하면 add 는 그다음 key 다",
        (s0, st) == (200, 200) && out["routine"]["key"] == "r11",
        &out,
    );

    let (cur, before) = (r.routines(), written());
    let blank: Vec<(u16, Value)> = ["\u{3164}", "\u{115f}", "\u{2800}", "\u{0301}", "\u{e000}", "\u{3164} \u{3164}"]
        .iter()
        .map(|n| r.ed("add", json!({"name": n, "days": [1]})))
        .collect();
    let (st, put_r50) =
        r.put_routines(&plus(&cur["props"], &[rdef("r50", "\u{3164}", json!([{"from": today, "days": [1]}]))]), &cur["version"]);
    c.check_d(
        "R13 글자, 숫자, 부호, 기호가 없는 이름(한글 채움 글자, 빈 점자, 홀로 붙는 표, 사용자 영역 글자)은 POST /routine 이 400 bad_request, \
         PUT /type 이 400 invalid_type 과 그 key 이고 아무것도 쓰지 않는다",
        blank.iter().all(|x| err(x) == errs("bad_request"))
            && st == 400
            && put_r50["error"] == "invalid_type"
            && put_r50["key"] == "r50"
            && written() == before
            && r.routines()["version"] == cur["version"],
        format!("{blank:?} {put_r50}"),
    );

    let before = written();
    let future = [r.tick(&day(1), &["r1"], "했음"), r.tick(&day(1), &["r1"], ""), r.tick(&day(300), &["r2", "r11"], "했음")];
    let untouched = written() == before;
    let (st, past) = r.tick(&day(-400), &["r1"], "했음");
    let then = r.span(&day(-400), &day(-400));
    c.check_d(
        "R14 DB 오늘 뒤의 날에 체크하거나 풀면 400 bad_request 이고 아무것도 쓰지 않는다. 루틴을 시작하기 전의 지난날 체크는 받고 그날 칸은 done 이다",
        future.iter().all(|x| err(x) == errs("bad_request")) && untouched && st == 201 && row(&then, "r1")["cells"] == json!(["done"]),
        format!("{future:?} {past} {then}"),
    );

    let (cur, before) = (r.routines(), written());
    let long_key = format!("r{}", "9".repeat(5000));
    let long: Vec<(u16, Value)> = [long_key.as_str(), "r1000000000"]
        .iter()
        .map(|k| r.put_routines(&plus(&cur["props"], &[rdef(k, "장구", json!([{"from": today, "days": [1]}]))]), &cur["version"]))
        .collect();
    let (st, by_key) = r.ed("pause", json!({"key": long_key}));
    let untouched = written() == before;
    let (s2, _) =
        r.put_routines(&plus(&cur["props"], &[rdef("r123456789", "장구", json!([{"from": today, "days": [1]}]))]), &cur["version"]);
    let (s3, after) = r.ed("add", json!({"name": "꽹과리", "days": [2]}));
    c.check_d(
        "R15 key 는 r 다음 1~9자리 숫자다. 5000자리와 10자리 key 는 PUT /type 이 400 invalid_type, POST /routine 이 400 bad_request 이고 \
         아무것도 쓰지 않는다. 틈 있는 9자리 key 도 400 이고 그 뒤 add 는 그대로 다음 key 를 받는다",
        long.iter().all(|x| err(x) == errs("invalid_type"))
            && err(&(st, by_key.clone())) == errs("bad_request")
            && untouched
            && (s2, s3) == (400, 200)
            && after["routine"]["key"] == next_key(&cur["props"]),
        format!("{long:?} {by_key} {after}"),
    );

    let (cur, before) = (r.routines(), written());
    let (r1, nk) = (r.field("r1"), next_key(&cur["props"]));
    let cp = &cur["props"];
    let r1_plan = r1["plan"].as_array().unwrap();
    let r2_plan = r.field("r2")["plan"].clone();
    let r3_plan = r.field("r3")["plan"].as_array().unwrap().clone();
    let moved: Vec<(&str, Value, &str)> = vec![
        ("지난 줄 바꾸기", swap(cp, "r1", json!({"plan": plus(&json!([with(&r1_plan[0], json!({"days": [1]}))]), &r1_plan[1..])})), "r1"),
        ("지난날 줄 붙이기", swap(cp, "r2", json!({"plan": plus(&r2_plan, &[json!({"from": day(-1), "days": [1]})])})), "r2"),
        ("뺀 루틴 복원", swap(cp, "r3", json!({"label": "줄넘기 둘", "plan": r3_plan[..r3_plan.len() - 1]})), "r3"),
        ("모르는 칸 키", swap(cp, "r1", json!({"memo": "건반"})), "r1"),
        (
            "살아 있는 이름 맞바꾸기",
            Value::Array(
                cp.as_array()
                    .unwrap()
                    .iter()
                    .map(|p| {
                        let label = match p["name"].as_str() {
                            Some("r1") => json!("걷기"),
                            Some("r2") => json!("피아노"),
                            _ => p["label"].clone(),
                        };
                        with(p, json!({"label": label}))
                    })
                    .collect(),
            ),
            "r1",
        ),
        ("내일 줄의 새 루틴", plus(cp, &[rdef(&nk, "해금", json!([{"from": day(1), "days": [1]}]))]), nk.as_str()),
    ];
    let refused: Vec<(&str, (u16, Value), &str)> =
        moved.iter().map(|(k, props, key)| (*k, r.put_routines(props, &cur["version"]), *key)).collect();
    let untouched = written() == before;
    let (st, _) = r.put_routines(&swap(cp, "r1", json!({"label": "건반"})), &cur["version"]);
    let (s2, _) = r.put_routines(
        &plus(&r.routines()["props"], &[rdef(&nk, "가야금", json!([{"from": day(-20), "days": [3]}]))]),
        &json!(cur["version"].as_i64().unwrap() + 1),
    );
    let wrong: Vec<_> = refused
        .iter()
        .filter(|(_, x, key)| !(err(x) == errs("invalid_type") && x.1["key"] == *key))
        .map(|(k, x, _)| format!("{k}: {x:?}"))
        .collect();
    c.check_d(
        "R16 PUT /type 은 지금 루틴의 plan 을 한 줄도 바꾸거나 붙이지 않는다. 지난 줄 바꾸기, 지난날 줄 붙이기, 뺀 루틴 복원, 모르는 칸 키, \
         살아 있는 이름 맞바꾸기, 내일 줄은 400 invalid_type 과 그 key 이고 아무것도 쓰지 않는다. 겹치지 않는 이름 바꾸기와 지난날부터의 새 루틴은 받는다",
        wrong.is_empty()
            && untouched
            && (st, s2) == (200, 200)
            && r.field("r1")["label"] == "건반"
            && r.field("r1")["plan"] == r1["plan"]
            && r.field(&nk)["plan"] == json!([{"from": day(-20), "days": [3]}]),
        format!("{wrong:?}"),
    );

    let plan0 = r.field("r1")["plan"].clone();
    let steps = [r.ed("set", json!({"key": "r1", "days": [2]})), r.ed("pause", json!({"key": "r1"})), r.ed("resume", json!({"key": "r1"}))];
    let after = r.field("r1")["plan"].clone();
    let (st, back) = r.ed("set", json!({"key": "r1", "days": [1, 3, 5]}));
    c.check_d(
        "R17 같은 날의 바꾸기는 그날 줄 하나를 마지막 뜻으로 바꾼다. set 화, pause, resume 은 화로 돌아오고, 어제까지의 줄과 같은 요일로 되돌리면 \
         그날 줄이 없어져 since 가 그대로다",
        steps.iter().map(|x| (x.0, x.1["routine"]["days"].clone(), x.1["routine"]["state"].clone())).collect::<Vec<_>>()
            == [(200, json!([2]), json!("active")), (200, json!([]), json!("paused")), (200, json!([2]), json!("active"))]
            && after == json!([plan0[0], {"from": today, "days": [2]}])
            && plan0[0] == json!({"from": day(-30), "days": [1, 3, 5]})
            && st == 200
            && back["noop"] == false
            && back["routine"]["since"] == day(-30)
            && r.field("r1")["plan"] == json!([plan0[0]]),
        format!("{steps:?} {after} {back}"),
    );

    let (st, far) = r.view(Some("9999-12-01"), Some("9999-12-31"));
    c.check_d(
        "R18 마지막 날 9999-12-31 까지의 기간도 날마다 칸을 준다",
        st == 200
            && row(&far, "r2")["cells"] == json!(vec!["due"; 31])
            && far["routines"].as_array().is_some_and(|a| a.iter().all(|x| x["cells"].as_array().map(Vec::len) == Some(31))),
        format!("{st} {}", far["error"]),
    );

    let v0 = r.routines()["version"].as_i64().unwrap();
    let rr = &r;
    let many =
        together((0..10).map(|i| Box::new(move || rr.ed("add", json!({"name": format!("동시{i}"), "days": [1]}))) as Job<'_>).collect());
    let keys: BTreeSet<String> = many.iter().map(|x| rkey(x).as_str().unwrap_or("").to_owned()).collect();
    c.check_d(
        "R19 판 없이 열 스레드가 같은 때 add 하면 모두 200 이고 key 열 개가 서로 다르며 판이 정확히 열 오른다",
        many.iter().all(|x| x.0 == 200)
            && keys.len() == 10
            && many.iter().all(|x| rkey(x).is_string())
            && r.routines()["version"] == v0 + 10,
        format!("{many:?}"),
    );

    let (cur, before) = (r.routines(), written());
    let n: i64 = next_key(&cur["props"])[1..].parse().unwrap();
    let gap_keys = ["r999999999".to_owned(), format!("r{}", n + 2)];
    let gaps: Vec<(u16, Value)> = gap_keys
        .iter()
        .map(|k| r.put_routines(&plus(&cur["props"], &[rdef(k, "소고", json!([{"from": today, "days": [1]}]))]), &cur["version"]))
        .collect();
    let untouched = written() == before;
    let (st, added) = r.ed("add", json!({"name": "소고", "days": [1]}));
    let cur = r.routines();
    let (s2, _) = r.put_routines(
        &plus(
            &cur["props"],
            &[
                rdef(&format!("r{}", n + 1), "징", json!([{"from": today, "days": [2]}])),
                rdef(&format!("r{}", n + 2), "북", json!([{"from": today, "days": [3]}])),
            ],
        ),
        &cur["version"],
    );
    let tail: Vec<Value> = r.routines()["props"]
        .as_array()
        .map_or_else(Vec::new, |a| a[a.len().saturating_sub(3)..].iter().map(|p| p["name"].clone()).collect());
    c.check_d(
        "R20 PUT /type 이 새로 더하는 key 는 다음 key 부터 빈틈 없이 이어질 때만 받는다. r999999999 와 둘을 건너뛴 key 는 400 invalid_type 과 \
         그 key, 다음 key 를 적은 한국어 한 줄이고 아무것도 쓰지 않는다. 그 뒤 add 는 그대로 다음 key 이고, 다음 key 부터 이어 붙인 둘은 받는다",
        gaps.iter().zip(&gap_keys).all(|(x, k)| {
            err(x) == errs("invalid_type") && x.1["key"] == *k && korean(x) && x.1["detail"].as_str().unwrap_or("").contains(&format!("r{n}"))
        }) && untouched
            && st == 200
            && added["routine"]["key"] == format!("r{n}")
            && s2 == 200
            && tail == [json!(format!("r{n}")), json!(format!("r{}", n + 1)), json!(format!("r{}", n + 2))],
        format!("{gaps:?} {added}"),
    );

    let (st, yoga) = r.ed("add", json!({"name": "yoga", "days": [1]}));
    let twins: Vec<(u16, Value)> =
        ["Yoga", "YOGA", "yOgA", "yoga\u{a0}", "\u{3000}YOGA"].iter().map(|x| r.ed("add", json!({"name": x, "days": [2]}))).collect();
    let spaced: Vec<(u16, Value)> = ["tai  chi", " 명상\u{3000}\u{3000}호흡 ", "taiji\u{a0}\u{2003}quan"]
        .iter()
        .map(|x| r.ed("add", json!({"name": x, "days": [3]})))
        .collect();
    let nbsp = r.ed("add", json!({"name": "Tai\u{a0}Chi", "days": [3]}));
    let (s2, paused) = r.ed("pause", json!({"name": "YOGA"}));
    let (s3, renamed) = r.ed("set", json!({"name": "yoga", "new_name": "Yoga"}));
    let clash = r.ed("set", json!({"name": "명상 호흡", "new_name": "TAI   CHI"}));
    let cur = r.routines();
    let relabeled = Value::Array(
        cur["props"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| if p["label"] == "명상 호흡" { with(p, json!({"label": "YOGA"})) } else { p.clone() })
            .collect(),
    );
    let bad_put = [
        r.put_routines(
            &plus(&cur["props"], &[rdef(&next_key(&cur["props"]), "해금  둘", json!([{"from": today, "days": [1]}]))]),
            &cur["version"],
        ),
        r.put_routines(&relabeled, &cur["version"]),
    ];
    let listed = r.view(None, None).1;
    let yk = rkey(&(st, yoga.clone()));
    let listed_labels: Vec<Value> =
        listed["routines"].as_array().map_or_else(Vec::new, |a| a.iter().filter(|x| x["key"] == yk).map(|x| x["label"].clone()).collect());
    c.check_d(
        "R21 label 은 공백 덩어리(NBSP 와 유니코드 공백 포함)를 한 칸으로 접고 앞뒤를 잘라 저장한다. 겹침과 이름 찾기는 대소문자와 공백을 가리지 않는다. \
         대소문자만 다른 add 와 NBSP 로 띄운 add 와 그런 이름 바꾸기는 409 routine_exists 이고, YOGA 로 yoga 를 찾으며, yoga 를 Yoga 로 바꾸기는 받는다. \
         PUT /type 의 접지 않은 label 과 대소문자만 다른 겹친 label 은 400 invalid_type 이다. 목록은 저장한 label 그대로다",
        (st, s2, s3) == (200, 200, 200)
            && twins.iter().chain([&nbsp, &clash]).all(|x| err(x) == (409, json!("routine_exists")))
            && spaced.iter().map(|x| x.1["routine"]["label"].clone()).collect::<Vec<_>>() == [json!("tai chi"), json!("명상 호흡"), json!("taiji quan")]
            && paused["routine"]["key"] == yk
            && renamed["routine"]["key"] == yk
            && renamed["routine"]["label"] == "Yoga"
            && listed_labels == [json!("Yoga")]
            && bad_put.iter().all(|x| err(x) == errs("invalid_type")),
        format!("{yoga} {twins:?} {spaced:?} {nbsp:?} {paused} {renamed} {clash:?} {bad_put:?}"),
    );

    let cur = r.routines();
    let nk = next_key(&cur["props"]);
    let (s0, _) = r.put_routines(&plus(&cur["props"], &[rdef(&nk, "아쟁", json!([{"from": today, "state": "paused"}]))]), &cur["version"]);
    let before = written();
    let tries = [r.ed("resume", json!({"key": nk})), r.ed("resume", json!({"name": "아쟁"}))];
    let untouched = written() == before;
    let (st, fixed) = r.ed("set", json!({"key": nk, "days": [5]}));
    c.check_d(
        "R22 days 줄 없이 쉼만 있는 루틴의 resume 은 400 invalid_type 과 그 key, 다시 할 요일이 없다는 한국어 한 줄이고 아무것도 쓰지 않는다. \
         set 으로 요일을 정하면 다시 한다",
        s0 == 200
            && tries.iter().all(|x| err(x) == errs("invalid_type") && x.1["key"] == nk && korean(x))
            && untouched
            && st == 200
            && fixed["routine"]["days"] == json!([5])
            && fixed["routine"]["state"] == "active",
        format!("{tries:?} {fixed}"),
    );
}
