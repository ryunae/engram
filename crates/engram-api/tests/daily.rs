//! 그날 틀 노트(POST /daily, GET /daily). 시험 DB 와 빈 포트만 쓴다.

mod common;

use std::collections::BTreeSet;
use std::fs::File;
use std::sync::atomic::{AtomicUsize, Ordering};

use common::{Api, Core, keyset, q, s, start_api, strs, together, with, without, ymd};
use engram_core::pg::lit_str;
use engram_testkit::db::{TestDb, base};
use engram_testkit::{Checks, Tmp, Value, json};

type Job<'a, T> = Box<dyn FnOnce() -> T + Send + 'a>;

fn weather() -> Value {
    json!([{"name": "오전", "format": "text"}, {"name": "오후", "format": "text"}, {"name": "밤", "format": "text"}])
}

fn fields() -> Value {
    json!(["오전", "오후", "밤"].map(|n| json!({"name": n, "label": n})))
}

struct D<'a> {
    api: &'a Api,
    seq: AtomicUsize,
}

impl D<'_> {
    /// `fill(day, want, actor="mybot", typ="날씨", **kw)`.
    fn fill_as(&self, day: Option<&str>, want: Value, actor: &str, typ: &str, kw: Value) -> (u16, Value) {
        let n = self.seq.fetch_add(1, Ordering::SeqCst);
        let mut body = with(
            &json!({"actor": actor, "type": typ, "set": want, "source_key": format!("{actor}:dm:{n}"), "text": format!("말 {n}")}),
            kw,
        );
        if let Some(d) = day {
            body["day"] = json!(d);
        }
        self.api.post("/daily", &body)
    }

    fn fill(&self, day: &str, want: Value) -> (u16, Value) {
        self.fill_as(Some(day), want, "mybot", "날씨", json!({}))
    }

    fn get(&self, path: &str) -> (u16, Value) {
        self.api.get(path)
    }
}

/// `[r[k] for r in rows]`.
fn col(rows: &Value, k: &str) -> Vec<Value> {
    rows.as_array().map_or_else(Vec::new, |a| a.iter().map(|r| r[k].clone()).collect())
}

/// `sorted((t["tag"], t["n"]) for t in tags)`.
fn tag_counts(tags: &Value) -> Vec<(String, i64)> {
    let mut v: Vec<(String, i64)> = tags
        .as_array()
        .map_or_else(Vec::new, |a| a.iter().map(|t| (t["tag"].as_str().unwrap_or("").to_owned(), t["n"].as_i64().unwrap_or(-1))).collect());
    v.sort();
    v
}

fn pairs(want: &[(&str, i64)]) -> Vec<(String, i64)> {
    want.iter().map(|(t, n)| ((*t).to_owned(), *n)).collect()
}

#[test]
fn daily() {
    let mut c = Checks::new("daily");
    let db = TestDb::migrated("daily");
    let core = Core::new(&db);
    let work = Tmp::new("daily");
    let conf = common::conf(&work, "engram.toml", &[("engram_actors", strs(&["mybot", "user", "other"])), ("owner_actor", s("user"))]);
    let log = File::create(work.join("api.log")).unwrap();
    let host = base().primary_host().to_owned();
    let api = start_api(&conf, &db.name, &[("ENGRAM_SELF_HOST", host.as_str())], Some(&log));
    let d = D { api: &api, seq: AtomicUsize::new(1) };
    let docs_of = |day: &str, t: &str| {
        core.call(&format!("select count(*) from core.documents where source_key = {}", lit_str(&format!("daily:{day}:{t}"))))
    };
    let docs = |day: &str| docs_of(day, "날씨");
    let w = weather();
    for (name, kind, props) in [("날씨", "note", w.clone()), ("구름", "note", json!([w[0]])), ("일감", "project", json!([]))] {
        let (st, _) = api.put("/type", &json!({"actor": "user", "name": name, "kind": kind, "props": props}));
        assert_eq!(st, 200, "{name}");
    }
    let today = core.call("select to_jsonb((now() at time zone core.tz())::date)").as_str().unwrap().to_owned();
    let day = |n: i64| ymd(&today).days(n).fmt("%Y-%m-%d");
    let fields = fields();

    let (st, out) = d.fill_as(None, json!({"오후": "비", "오전": "맑음"}), "mybot", "날씨", json!({}));
    let it = if out["item"].is_object() { out["item"].clone() } else { json!({}) };
    let made = db.rows(&format!(
        "select d.source_key, d.actor, d.said_by, d.text from core.documents d join core.items i on i.document_id = d.id where i.id = {}",
        it["id"].as_i64().unwrap_or(0)
    ));
    c.check_d(
        "D1 첫 채우기는 201, 날짜 없으면 DB 오늘, 제목·태그·day·틀 칸 차례 본문·props, 출처 키 daily:<날>:<틀>",
        st == 201
            && out["created"] == true
            && out["noop"] == false
            && out["was"] == json!({})
            && out["kept"] == json!([])
            && out["fields"] == fields
            && it["kind"] == "note"
            && it["type"] == "날씨"
            && it["title"] == format!("날씨 {today}")
            && it["tags"] == json!(["날씨"])
            && it["day"] == today
            && it["props"] == json!({"오전": "맑음", "오후": "비"})
            && it["body"] == "- 오전: 맑음\n- 오후: 비"
            && made == json!([{"source_key": format!("daily:{today}:날씨"), "actor": "mybot", "said_by": "user", "text": "말 1"}]),
        format!("{st} {out} {made}"),
    );

    let mut raced = Vec::new();
    for n in [10, 11, 12] {
        let dn = day(n);
        let pair = together(vec![
            Box::new(|| d.fill(&dn, json!({"오전": "맑음"}))) as Job<'_, (u16, Value)>,
            Box::new(|| d.fill_as(Some(&dn), json!({"밤": "흐림"}), "other", "날씨", json!({}))),
        ]);
        let rows = d.get(&format!("/daily?day={dn}")).1;
        let mut codes: Vec<u16> = pair.iter().map(|p| p.0).collect();
        codes.sort();
        raced.push((codes, col(&rows, "props"), docs(&dn)));
    }
    c.check_d(
        "D2 노트가 없는 날 mybot 의 오전과 other 의 밤을 함께 보내면 노트 하나에 두 칸, daily 원문 하나(사흘)",
        raced.iter().all(|(codes, props, n)| *codes == [200, 201] && *props == [json!({"오전": "맑음", "밤": "흐림"})] && *n == 1),
        format!("{raced:?}"),
    );

    d.fill(&day(3), json!({"오전": "맑음"}));
    let before = core.counts();
    let (st, out) = d.fill(&day(3), json!({"오전": "맑음"}));
    let rows = d.get(&format!("/daily?day={}", day(3))).1;
    c.check_d(
        "D3 같은 값을 새 출처 키로 보내면 200 noop, 버전·원문 수·변경 기록 수 그대로",
        st == 200
            && out["noop"] == true
            && out["created"] == false
            && out["item"]["version"] == 1
            && rows[0]["version"] == 1
            && core.counts() == before,
        format!("{st} {out} {} {before}", core.counts()),
    );

    d.fill(&day(4), json!({"오전": "맑음", "오후": "비"}));
    let (st, out) = d.fill(&day(4), json!({"오전": "흐림"}));
    let (s2, out2) = d.fill(&day(4), json!({"오후": ""}));
    c.check_d(
        "D4 다른 값은 덮고 was 에 옛 값, 빈 값은 그 칸과 본문 줄을 지운다",
        (st, s2) == (200, 200)
            && out["was"] == json!({"오전": "맑음"})
            && out["item"]["props"] == json!({"오전": "흐림", "오후": "비"})
            && out["item"]["body"] == "- 오전: 흐림\n- 오후: 비"
            && out2["was"] == json!({"오후": "비"})
            && out2["item"]["props"] == json!({"오전": "흐림"})
            && out2["item"]["body"] == "- 오전: 흐림",
        format!("{out} {out2}"),
    );

    let note = d.fill(&day(5), json!({"오전": "a0", "오후": "b0"})).1["item"].clone();
    let nid = note["id"].as_i64().unwrap();
    let d5 = day(5);
    let retitle = || {
        let mut done = Vec::new();
        for k in 1..=3 {
            loop {
                let v = d.get(&format!("/item?id={nid}")).1["version"].clone();
                let (st, _) = api
                    .put("/item", &json!({"actor": "user", "id": nid, "expected_version": v, "changes": {"title": format!("제목 {k}")}}));
                done.push(st);
                if st == 200 {
                    break;
                }
            }
        }
        done
    };
    let got = together(vec![
        Box::new(|| (1..=10).map(|i| d.fill(&d5, json!({"오전": format!("a{i}")})).0).collect::<Vec<u16>>()) as Job<'_, Vec<u16>>,
        Box::new(|| (1..=10).map(|i| d.fill_as(Some(&d5), json!({"오후": format!("b{i}")}), "other", "날씨", json!({})).0).collect()),
        Box::new(retitle),
    ]);
    let (am, pm, titles) = (&got[0], &got[1], &got[2]);
    let end = d.get(&format!("/item?id={nid}")).1;
    c.check_d(
        "D5 두 스레드가 오전·오후를 열 번씩, 셋째가 PUT /item 으로 제목을 세 번 바꿔도 채우기는 모두 200, 끝 값은 각자의 마지막",
        *am == [200; 10]
            && *pm == [200; 10]
            && titles.iter().filter(|s| **s == 200).count() == 3
            && end["props"] == json!({"오전": "a10", "오후": "b10"})
            && end["title"] == "제목 3"
            && end["body"] == "- 오전: a10\n- 오후: b10",
        format!("{am:?} {pm:?} {titles:?} {end}"),
    );

    let only_empty = json!({"only_empty": true});
    d.fill(&day(6), json!({"오전": "맑음"}));
    let (st, out) = d.fill_as(Some(&day(6)), json!({"오전": "비", "밤": "눈"}), "mybot", "날씨", only_empty.clone());
    let (s2, again) = d.fill_as(Some(&day(6)), json!({"오전": "비"}), "mybot", "날씨", only_empty.clone());
    c.check_d(
        "D6 only_empty 는 채운 칸을 두고 kept 에 적는다, 빈 칸은 채운다, 모두 지키면 noop",
        (st, s2) == (200, 200)
            && out["item"]["props"] == json!({"오전": "맑음", "밤": "눈"})
            && out["kept"] == json!(["오전"])
            && out["was"] == json!({})
            && again["noop"] == true
            && again["kept"] == json!(["오전"])
            && again["item"]["version"] == out["item"]["version"],
        format!("{out} {again}"),
    );

    let before = core.counts();
    let (st, out) = d.fill(&day(7), json!({"오전": "", "밤": "  "}));
    c.check_d(
        "D7 노트가 없고 값이 모두 비면 아무것도 쓰지 않는다",
        st == 200
            && out.get("item") == Some(&Value::Null)
            && out["noop"] == true
            && out["created"] == false
            && core.counts() == before
            && docs(&day(7)) == 0,
        format!("{st} {out}"),
    );

    let before = core.counts();
    let d8 = day(8);
    let base8 = json!({"actor": "mybot", "type": "날씨", "day": d8, "set": {"오전": "맑음"}, "source_key": "mybot:dm:x", "text": "말"});
    let sunny = || json!({"오전": "맑음"});
    let refused: Vec<(&str, (u16, Value), u16, &str)> = vec![
        ("틀에 없는 칸", d.fill(&d8, json!({"새벽": "안개"})), 400, "invalid_props"),
        ("없는 틀", d.fill_as(Some(&d8), sunny(), "mybot", "없는틀", json!({})), 400, "invalid_type"),
        ("프로젝트 틀", d.fill_as(Some(&d8), sunny(), "mybot", "일감", json!({})), 400, "invalid_type"),
        ("201자", d.fill(&d8, json!({"오전": "가".repeat(201)})), 400, "bad_request"),
        ("없는 날", d.fill("2026-02-30", sunny()), 400, "bad_request"),
        ("빈 set", d.fill(&d8, json!({})), 400, "bad_request"),
        ("출처 키 없음", api.post("/daily", &without(&base8, "source_key")), 400, "bad_request"),
        ("글 없음", api.post("/daily", &with(&base8, json!({"text": ""}))), 400, "bad_request"),
        ("모르는 이름표", d.fill_as(Some(&d8), sunny(), "mallory", "날씨", json!({})), 400, "unknown_actor"),
        ("비밀값", d.fill(&d8, json!({"오전": "password=x1"})), 422, "secret"),
    ];
    let wrong: Vec<_> = refused
        .iter()
        .filter(|(_, r, code, why)| !(r.0 == *code && r.1["error"] == *why))
        .map(|(k, r, ..)| format!("{k}: {r:?}"))
        .collect();
    c.check_d(
        "D8 틀에 없는 칸·없는 틀·프로젝트 틀·201자·없는 날·빈 set·출처 키나 글 없음·비밀값은 거절하고 아무것도 쓰지 않는다",
        wrong.is_empty() && core.counts() == before && docs(&d8) == 0,
        format!("{wrong:?}"),
    );

    d.fill(&day(9), json!({"오전": "비"}));
    d.fill_as(Some(&day(9)), json!({"오전": "맑음"}), "mybot", "구름", json!({}));
    let (st, rows) = d.get(&format!("/daily?day={}", day(9)));
    let (s2, only) = d.get(&format!("/daily?day={}&type={}", day(9), q("날씨")));
    let (s3, none) = d.get(&format!("/daily?day={}", day(30)));
    let (s4, bad) = d.get("/daily?day=2026-02-30");
    let rest = json!(rows.as_array().map_or(&[][..], |a| a.get(1..).unwrap_or(&[])));
    c.check_d(
        "D9 GET /daily 는 그날 노트를 틀 이름 차례로, type 으로 거르고, 없는 날은 [], 없는 날짜는 400",
        (st, s2, s3, s4) == (200, 200, 200, 400)
            && col(&rows, "type") == [json!("구름"), json!("날씨")]
            && keyset(&rows[1]) == ["id", "type", "title", "day", "version", "fields", "props"].map(String::from).into()
            && rows[1]["fields"] == fields
            && rows[0]["fields"] == json!([fields[0]])
            && rows[1]["props"] == json!({"오전": "비"})
            && rows[1]["day"] == day(9)
            && rows[1]["title"] == format!("날씨 {}", day(9))
            && only == rest
            && none == json!([])
            && bad["error"] == "bad_request",
        format!("{rows} {only} {none} {bad}"),
    );

    let asked = || {
        let groups = d.get("/activity?days=1&per_actor=200").1;
        groups.as_array().and_then(|a| a.iter().find(|g| g["actor"] == "mybot")).map_or(0, |g| g["asked"].as_i64().unwrap_or(0))
    };
    let n0 = asked();
    let made = d.fill(&day(20), json!({"오전": "맑음"})).1["item"].clone();
    let filled = d.fill(&day(20), json!({"오후": "비"}));
    let said = db.rows(&format!(
        "select d.said_by from core.item_events e join core.documents d on d.id = e.document_id where e.item_id = {} order by e.version",
        made["id"].as_i64().unwrap_or(0)
    ));
    let n1 = asked();
    c.check_d(
        "D10 만든 원문과 채운 원문의 said_by 가 user 이고 /activity 의 asked 가 원문과 변경 기록만큼(4) 는다",
        made["said_by"] == "user" && filled.0 == 200 && col(&said, "said_by") == [json!("user"), json!("user")] && n1 - n0 == 4,
        format!("{made} {said} {n0} {n1}"),
    );

    let types = || d.get("/types").1;
    let version_of =
        |name: &str| types().as_array().and_then(|a| a.iter().find(|t| t["name"] == name)).map(|t| t["version"].clone()).unwrap();
    let v = version_of("날씨");
    let labeled = json!([w[0], w[1], with(&w[2], json!({"label": "늦은 밤"}))]);
    let (s0, _) = api.put("/type", &json!({"actor": "user", "name": "날씨", "kind": "note", "props": labeled, "expected_version": v}));
    let (st, out) = d.fill(&day(21), json!({"밤": "눈"}));
    let (s2, by_label) = d.fill(&day(21), json!({"늦은 밤": "비"}));
    let rows = d.get(&format!("/daily?day={}", day(21))).1;
    c.check_d(
        "D11 label 이 있는 칸은 props 키가 name, 본문 줄과 fields 는 label, label 을 키로 보내면 400 invalid_props",
        (s0, st, s2) == (200, 201, 400)
            && out["item"]["props"] == json!({"밤": "눈"})
            && out["item"]["body"] == "- 늦은 밤: 눈"
            && out["fields"][2] == json!({"name": "밤", "label": "늦은 밤"})
            && rows[0]["fields"][2] == json!({"name": "밤", "label": "늦은 밤"})
            && by_label["error"] == "invalid_props",
        format!("{s0} {out} {by_label} {rows}"),
    );

    let frame = json!([{"name": "별점", "format": "number"}, {"name": "분류", "format": "select", "options": ["맛집", "티룸"]}, {"name": "메모", "format": "text"}]);
    let (s0, _) = api.put("/type", &json!({"actor": "user", "name": "규칙", "kind": "note", "props": frame}));
    let put = |props: Value| {
        api.put("/type", &json!({"actor": "user", "name": "규칙", "kind": "note", "props": props, "expected_version": version_of("규칙")}))
    };
    let (without_memo, rest) = (json!([frame[0], frame[1]]), [frame[1].clone(), frame[2].clone()]);
    let f1 = put(without_memo.clone());
    c.check_d(
        "F1 빈 틀이어도 칸을 지우면 거절하고 어느 칸인지 알려 준다",
        s0 == 200 && f1.0 == 400 && put(without_memo.clone()).1["key"] == "메모",
        format!("{f1:?}"),
    );
    c.check("F2 내부 이름을 바꾸면 거절한다", put(json!([{"name": "평점", "format": "number"}, rest[0], rest[1]])).0 == 400);
    c.check("F3 형식을 바꾸면 거절한다", put(json!([{"name": "별점", "format": "text"}, rest[0], rest[1]])).0 == 400);
    c.check("F4 선택지를 줄이면 거절한다", put(json!([frame[0], with(&frame[1], json!({"options": ["맛집"]})), frame[2]])).0 == 400);
    c.check(
        "F5 자유 글자 칸에 선택지를 씌우면 거절한다",
        put(json!([frame[0], frame[1], with(&frame[2], json!({"options": ["가"]}))])).0 == 400,
    );
    let grown = json!([
        with(&frame[0], json!({"label": "별 개수"})),
        with(&frame[1], json!({"options": ["맛집", "티룸", "카페"]})),
        frame[2],
        {"name": "지역", "format": "text"}
    ]);
    c.check("F6 칸 추가, 보이는 이름, 선택지 추가는 바로 된다", put(grown.clone()).0 == 200);
    let (s1, _) = d.fill_as(Some(&day(30)), json!({"메모": "남길 값"}), "mybot", "규칙", json!({}));
    let hide = |extra: Value| json!([grown[0], grown[1], with(&grown[2], extra), grown[3]]);
    let (s2, _) = put(hide(json!({"hidden": true})));
    let rule_rows = || d.get(&format!("/daily?day={}&type={}", day(30), q("규칙"))).1;
    let rows = rule_rows();
    let names = |rows: &Value| col(&rows[0]["fields"], "name");
    c.check_d(
        "F7 숨긴 칸은 화면 칸 목록에서 빠지고 값은 남는다",
        (s1, s2) == (201, 200) && names(&rows) == [json!("별점"), json!("분류"), json!("지역")] && rows[0]["props"]["메모"] == "남길 값",
        format!("{s1} {s2} {rows}"),
    );
    let (s3, _) = put(grown.clone());
    let rows = rule_rows();
    c.check_d(
        "F8 다시 보이면 값도 다시 보인다",
        s3 == 200 && names(&rows).contains(&json!("메모")) && rows[0]["props"]["메모"] == "남길 값",
        &rows,
    );
    c.check(
        "F9 hidden 은 참거짓만 받고 꼭 있어야 하는 칸은 숨길 수 없다",
        put(hide(json!({"hidden": "예"}))).0 == 400 && put(hide(json!({"hidden": true, "required": true}))).0 == 400,
    );
    c.check(
        "F10 처음 만드는 틀은 규칙에 걸리지 않는다",
        api.put("/type", &json!({"actor": "user", "name": "새 틀", "kind": "note", "props": []})).0 == 200
            && api.put("/type", &json!({"actor": "user", "name": "일감", "kind": "project", "props": [{"name": "칸", "format": "text"}], "expected_version": 1})).0
                == 200
            && api.put("/type", &json!({"actor": "user", "name": "일감", "kind": "project", "props": [], "expected_version": 2})).0 == 200,
    );

    let (st, out) =
        d.fill(&day(22), json!({"오전": "점심 김치찌개\n- 오후: 거짓", "오후": "맑음 뒤 비 👩\u{200d}💻", "밤": " a\r\n\t b "}));
    let before = core.counts();
    let bad: Vec<(u16, Value)> =
        ["\x1b", "\x08", "\u{202e}"].iter().map(|ch| d.fill(&day(23), json!({"오전": "맑음", "밤": format!("x{ch}[31m빨강")}))).collect();
    c.check_d(
        "D12 칸 값의 줄바꿈과 탭은 빈칸 하나로 접혀 본문 줄을 만들지 못하고, 제어 글자와 방향 제어 글자는 그 칸 이름과 함께 400",
        st == 201
            && out["item"]["props"] == json!({"오전": "점심 김치찌개 - 오후: 거짓", "오후": "맑음 뒤 비 👩\u{200d}💻", "밤": "a b"})
            && out["item"]["body"] == "- 오전: 점심 김치찌개 - 오후: 거짓\n- 오후: 맑음 뒤 비 👩\u{200d}💻\n- 늦은 밤: a b"
            && bad.iter().all(|r| r.0 == 400 && r.1["error"] == "bad_request" && r.1["detail"].as_str().unwrap_or("").contains('밤'))
            && core.counts() == before
            && docs(&day(23)) == 0,
        format!("{out} {bad:?}"),
    );

    let it = d.fill(&day(24), json!({"오전": "맑음", "오후": "비"})).1["item"].clone();
    let cancel = |it: &Value| {
        api.put("/item", &json!({"actor": "user", "id": it["id"], "expected_version": 1, "changes": {"status": "cancelled"}})).0
    };
    let s0 = cancel(&it);
    let (s1, cleared) = d.fill(&day(24), json!({"오후": ""}));
    let (s2, revived) = d.fill(&day(24), json!({"오전": "맑음"}));
    let rows = d.get(&format!("/daily?day={}", day(24))).1;
    let n = core.call(&format!(
        "select count(*) from core.items i, core.item(i.id) j where j ->> 'type' = '날씨' and j ->> 'day' = {}",
        lit_str(&day(24))
    ));
    c.check_d(
        "D13 취소한 그날 노트에 값을 채우면 같은 값이어도 그 쓰기 하나로 다시 살리고, 지우기만 하면 취소 그대로, 노트는 하나",
        (s0, s1, s2) == (200, 200, 200)
            && cleared["item"]["status"] == "cancelled"
            && cleared["item"]["version"] == 3
            && cleared["item"]["props"] == json!({"오전": "맑음"})
            && revived["noop"] == false
            && revived["item"]["id"] == it["id"]
            && revived["item"]["status"] == "active"
            && revived["item"]["version"] == 4
            && revived["item"]["props"] == json!({"오전": "맑음"})
            && revived["item"]["body"] == "- 오전: 맑음"
            && col(&rows, "id") == [it["id"].clone()]
            && docs(&day(24)) == 1
            && n == 1,
        format!("{s0} {cleared} {revived} {rows} {n}"),
    );

    let before = core.counts();
    let echoed: Vec<(u16, Value)> = ["\x1b[31m밤", "\u{202e}밤", "밤\u{2028}"]
        .iter()
        .map(|k| d.fill(&day(25), Value::Object([(k.to_string(), json!("x\x1b"))].into_iter().collect())))
        .collect();
    let echoes =
        |r: &(u16, Value)| r.1.get("detail").is_none_or(|x| x.as_str().unwrap_or("").chars().any(|ch| "\x1b\u{202e}\u{2028}".contains(ch)));
    c.check_d(
        "D14 칸 이름에 제어 글자가 있으면 그 이름을 되울리지 않는 400, 아무것도 쓰지 않는다",
        echoed.iter().all(|r| r.0 == 400 && r.1["error"] == "bad_request" && !echoes(r)) && core.counts() == before && docs(&day(25)) == 0,
        format!("{echoed:?}"),
    );

    let blank_then_clear = |dn: &str, blank: Value, made: Value, clear: Value| (d.fill(dn, blank), d.fill(dn, made), d.fill(dn, clear));
    let ((st, blank), (s2, made), (s3, cleared)) = blank_then_clear(
        &day(26),
        json!({"오전": "\u{200d}", "밤": "\u{200c} \u{200d}"}),
        json!({"오전": "맑음", "오후": "\u{200d}"}),
        json!({"오전": "\u{200c}"}),
    );
    c.check_d(
        "D15 ZWJ, ZWNJ, 빈칸뿐인 값은 빈 값이다. 노트가 없으면 아무것도 쓰지 않고, 있으면 그 칸을 지운다",
        (st, s2, s3) == (200, 201, 200)
            && blank.get("item") == Some(&Value::Null)
            && blank["noop"] == true
            && docs(&day(26)) == 1
            && made["item"]["props"] == json!({"오전": "맑음"})
            && cleared["was"] == json!({"오전": "맑음"})
            && cleared["item"]["props"] == json!({}),
        format!("{blank} {made} {cleared}"),
    );

    let it = d.fill(&day(27), json!({"오전": "맑음"})).1["item"].clone();
    let s0 = cancel(&it);
    let before = core.counts();
    let (st, kept) = d.fill_as(Some(&day(27)), json!({"오전": "비"}), "mybot", "날씨", only_empty.clone());
    let (s2, same) = d.fill_as(Some(&day(27)), json!({"오전": "맑음"}), "mybot", "날씨", only_empty.clone());
    let untouched = core.counts() == before;
    let (s3, filled) = d.fill_as(Some(&day(27)), json!({"밤": "눈"}), "mybot", "날씨", only_empty.clone());
    c.check_d(
        "D16 only_empty 가 모든 칸을 지키면 취소한 노트를 살리지 않고 아무것도 쓰지 않는다. 빈 칸을 채울 때만 살린다",
        (s0, st, s2, s3) == (200, 200, 200, 200)
            && kept["noop"] == true
            && kept["kept"] == json!(["오전"])
            && kept["item"]["status"] == "cancelled"
            && kept["item"]["version"] == 2
            && same["noop"] == true
            && same["item"]["status"] == "cancelled"
            && untouched
            && filled["noop"] == false
            && filled["item"]["status"] == "active"
            && filled["item"]["props"] == json!({"오전": "맑음", "밤": "눈"}),
        format!("{kept} {same} {filled}"),
    );

    let ((st, blank), (s2, made), (s3, cleared)) = blank_then_clear(
        &day(28),
        json!({"오전": "\u{3164}", "오후": "\u{115f}\u{1160}", "밤": "\u{ffa0} \u{2800}\u{200d}"}),
        json!({"오전": "맑음", "밤": "\u{2800}"}),
        json!({"오전": "\u{3164}\u{3164}"}),
    );
    c.check_d(
        "D17 한글 채움 글자와 빈 점자 같은 채움 글자뿐인 값은 빈 값이다. 노트가 없으면 아무것도 쓰지 않고, 있으면 그 칸을 지운다",
        (st, s2, s3) == (200, 201, 200)
            && blank.get("item") == Some(&Value::Null)
            && blank["noop"] == true
            && docs(&day(28)) == 1
            && made["item"]["props"] == json!({"오전": "맑음"})
            && cleared["was"] == json!({"오전": "맑음"})
            && cleared["item"]["props"] == json!({}),
        format!("{blank} {made} {cleared}"),
    );

    let (s0, first) = d.fill(&day(29), json!({"오전": "맑음"}));
    let again = json!({"actor": "mybot", "type": "날씨", "day": day(29), "set": {"오후": "비"}, "source_key": "mybot:dm:again", "text": "오후는 비"});
    let (s1, sent) = api.post("/daily", &again);
    let (s2, _) = d.fill_as(Some(&day(29)), json!({"오후": "흐림"}), "other", "날씨", json!({}));
    let one_row = || {
        let rows = d.get(&format!("/daily?day={}", day(29))).1;
        assert_eq!(rows.as_array().map(Vec::len), Some(1), "{rows}");
        rows[0].clone()
    };
    let (before, row) = (core.counts(), one_row());
    let (s3, replay) = api.post("/daily", &again);
    let (after, row2) = (core.counts(), one_row());
    let (s4, same) = d.fill(&day(29), json!({"오후": "흐림"}));
    c.check_d(
        "D18 같은 출처 키를 다시 보내면 쓰지 않고 replayed 가 참, 칸과 판은 그대로. 처음 만들기, 보통 채우기, 같은 값 noop 은 거짓",
        (s0, s1, s2, s3, s4) == (201, 200, 200, 200, 200)
            && replay["replayed"] == true
            && row2 == row
            && row2["props"] == json!({"오전": "맑음", "오후": "흐림"})
            && after == before
            && first["replayed"] == false
            && sent["replayed"] == false
            && same["noop"] == true
            && same["replayed"] == false,
        format!("{first} {sent} {replay} {same} {row} {row2} {before} {after}"),
    );

    let capture = |key: &str, said_by: &str, text: &str, item: Value| {
        api.post("/capture", &json!({"actor": "mybot", "source_key": key, "said_by": said_by, "text": text, "items": [item]}))
    };
    let notes = |tail: &str| d.get(&format!("/items?kind=note{tail}&limit=200")).1;
    let titles = |v: &Value| col(&v["items"], "title");
    capture("mybot:plain:1", "user", "보통 글", json!({"kind": "note", "title": "보통 노트", "body": "보통 글", "tags": ["메모"]}));
    let listed = notes("");
    let searched = notes(&format!("&q={}", q("맑음")));
    let picked = notes(&format!("&tag={}", q("날씨")));
    c.check_d(
        "D19 그날 틀 노트는 노트 목록·검색·태그 수에서 빠지고, 그 태그를 고르면 보인다",
        titles(&listed) == [json!("보통 노트")]
            && listed["total"] == 1
            && col(&listed["tags"], "tag") == [json!("메모")]
            && searched["total"] == 0
            && picked["total"].as_i64().unwrap_or(0) > 0
            && picked["items"]
                .as_array()
                .is_some_and(|a| a.iter().all(|it| it["tags"].as_array().is_some_and(|t| t.contains(&json!("날씨"))))),
        format!("{listed} {} {}", searched["total"], picked["total"]),
    );

    capture("mybot:board:1", "bot", "상황판 글", json!({"kind": "note", "title": "상황판", "body": "상황판 글", "tags": ["봇용", "인계"]}));
    let after = notes("");
    let hunted = notes(&format!("&q={}", q("상황판")));
    let board = notes(&format!("&tag={}", q("봇용")));
    c.check_d(
        "D20 봇용 노트는 노트 목록·검색에서 빠지고 그 안의 다른 태그도 세지 않으며, 봇용 칩을 고르면 보인다",
        titles(&after) == [json!("보통 노트")]
            && tag_counts(&after["tags"]) == pairs(&[("메모", 1), ("봇용", 1)])
            && hunted["total"] == 0
            && titles(&board) == [json!("상황판")],
        format!("{after} {hunted} {board}"),
    );

    capture(
        "mybot:work:1",
        "user",
        "거래처 글",
        json!({"kind": "note", "title": "거래처 글", "body": "거래처 글", "tags": ["업무", "리뷰 기록"]}),
    );
    let mine = notes("");
    let office = notes(&format!("&tag={}", q("업무")));
    c.check_d(
        "D22 업무 노트는 전체 목록에서 빠지고, 업무를 고르면 그 안의 노트와 태그만 보인다",
        titles(&mine) == [json!("보통 노트")]
            && tag_counts(&mine["tags"]) == pairs(&[("메모", 1), ("봇용", 1), ("업무", 1)])
            && titles(&office) == [json!("거래처 글")]
            && tag_counts(&office["tags"]) == pairs(&[("리뷰 기록", 1), ("봇용", 1), ("업무", 1)]),
        format!("{mine} {office}"),
    );

    for (key, title, tags) in [
        ("a", "제주 카페", json!(["카페", "제주"])),
        ("b", "서울 카페", json!(["카페", "서울"])),
        ("c", "제주 일 카페", json!(["업무", "카페", "제주"])),
    ] {
        capture(&format!("mybot:multi:{key}"), "user", title, json!({"kind": "note", "title": title, "body": title, "tags": tags}));
    }
    let tagged = |names: &[&str]| names.iter().map(|n| format!("&tag={}", q(n))).collect::<String>();
    let both = notes(&tagged(&["카페", "제주"]));
    let inside = notes(&tagged(&["업무", "카페"]));
    let set = |v: Vec<Value>| v.iter().map(|x| x.as_str().unwrap_or("").to_owned()).collect::<BTreeSet<_>>();
    c.check_d(
        "D23 태그를 여럿 고르면 모두 가진 노트만 나오고, 태그 수는 남은 노트 기준이며 봇용·업무 칩은 남는다",
        set(titles(&both)) == ["제주 카페", "제주 일 카페"].map(String::from).into()
            && both["total"] == 2
            && set(col(&both["tags"], "tag")) == ["카페", "제주", "봇용", "업무"].map(String::from).into()
            && titles(&inside) == [json!("제주 일 카페")],
        format!("{both} {inside}"),
    );

    let put = api
        .put("/type", &json!({"actor": "user", "name": "볼트 노트", "kind": "note", "props": [{"name": "가져온 제목", "format": "text"}]}));
    let when = day(40);
    let write = |key: &str, title: &str, kw: Value| {
        capture(key, "user", title, with(&json!({"kind": "note", "title": title, "body": title, "day": when}), kw))
    };
    let made = [
        write("mybot:day:1", "그날 메모", json!({"tags": ["메모"]})),
        write("mybot:day:2", "가져온 글", json!({"type": "볼트 노트"})),
        write("mybot:day:3", "봇 상황판", json!({"tags": ["봇용"]})),
    ];
    let today_view = d.get(&format!("/day?date={when}")).1;
    let period = d.get(&format!("/period?from={when}&to={when}")).1;
    c.check_d(
        "D21 그날 기록과 기간 보기는 가져온 볼트 노트와 봇용 노트를 빼고 사람이 쓴 메모만 낸다",
        put.0 == 200
            && made.iter().all(|m| m.0 == 201)
            && col(&today_view["notes"], "title") == [json!("그날 메모")]
            && col(&period["notes"], "title") == [json!("그날 메모")]
            && period["notes_total"] == 1
            && col(&period["note_tags"], "tag") == [json!("메모")],
        format!("{put:?} {made:?} {} {}", today_view["notes"], period["notes"]),
    );
}
