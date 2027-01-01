//! 시험 DB 와 빈 포트만 쓴다.

mod common;

use std::fs::File;
use std::sync::atomic::{AtomicUsize, Ordering};

use common::{Api, Core, ids, keyset, q, s, start_api, strs, together, truthy, with};
use engram_testkit::db::{TestDb, base};
use engram_testkit::{Checks, Tmp, Value, json};

struct W<'a> {
    api: &'a Api,
    core: &'a Core<'a>,
    seq: AtomicUsize,
}

impl W<'_> {
    /// `post(path, **body)`. 기본 actor mybot, session s1.
    fn post(&self, path: &str, body: Value) -> (u16, Value) {
        self.api.post(path, &with(&json!({"actor": "mybot", "session": "s1"}), body))
    }

    fn get(&self, path: &str) -> (u16, Value) {
        self.api.get(path)
    }

    fn next(&self) -> usize {
        self.seq.fetch_add(1, Ordering::SeqCst)
    }

    /// `make(c, project="A", **props)`.
    fn make(&self, project: &str, props: Value) -> i64 {
        let n = self.next();
        let mut row = json!({"kind": "task", "title": format!("일 {n}"), "project": project});
        if truthy(&props) {
            row["props"] = props;
        }
        self.core.capture(&json!([row]), &format!("api-{n}"))["items"][0]["id"].as_i64().unwrap()
    }

    fn journal(&self, item: i64) -> Value {
        self.get(&format!("/journal?id={item}")).1
    }
}

/// `b["item"]["assignee"] is None`. 칸이 있고 null 이어야 한다.
fn is_none(v: &Value, key: &str) -> bool {
    v.get(key) == Some(&Value::Null)
}

fn test_claim_race(c: &mut Checks, w: &W) {
    let t = w.make("A", json!({}));
    let got = together(
        ["a1", "a2"]
            .map(|sess| {
                Box::new(move || w.post("/work/claim", json!({"id": t, "session": sess}))) as Box<dyn FnOnce() -> (u16, Value) + Send>
            })
            .into(),
    );
    let mut codes: Vec<u16> = got.iter().map(|g| g.0).collect();
    codes.sort();
    let err = got.iter().find(|g| g.0 == 409).map(|g| g.1["error"].clone());
    c.check_d("API1 두 스레드가 같이 잡으면 하나만 된다", codes == [200, 409] && err == Some(json!("claimed")), format!("{got:?}"));
}

fn test_inputs(c: &mut Checks, w: &W) {
    let t = w.make("A", json!({}));
    c.check("API2 세션 글자 검사", w.post("/work/claim", json!({"id": t, "session": "a b"})).0 == 400);
    c.check("API2a 줄바꿈 세션도 거절", w.post("/work/claim", json!({"id": t, "session": "a\nb"})).0 == 400);
    c.check("API2b 읽기도 세션을 검사한다", w.get("/work/start?actor=mybot&session=a%20b").0 == 400);
    c.check(
        "API3 기한 범위",
        w.post("/work/claim", json!({"id": t, "ttl": 59})).0 == 400 && w.post("/work/claim", json!({"id": t, "ttl": 259201})).0 == 400,
    );
    let (st, b) = w.api.post("/work/claim", &json!({"actor": "stranger", "session": "", "id": t}));
    c.check_d("API4 없는 이름표", st == 400 && b["error"] == "unknown_actor", &b);
    let (st, b) = w.post("/work/claim", json!({"id": t, "force": "yes"}));
    c.check_d("API4a force 는 JSON true 만 받는다", st == 400, &b);
    let (st, b) = w.post("/work/post", json!({"id": t, "text": "password = hunter22"}));
    c.check_d("API6 비밀값은 422", st == 422 && b["error"] == "secret", &b);
    c.check("API6a 없는 일은 404", w.post("/work/claim", json!({"id": 99999999})).0 == 404);
    c.check("API6b 빈 증거는 400", w.post("/work/done", json!({"id": t, "evidence": " "})).0 == 400);
}

const ALIAS: &str = "grokbot(개발봇)";
const ALIAS_Q: &str = "grokbot%28%EA%B0%9C%EB%B0%9C%EB%B4%87%29";
/// 전각 괄호 `grokbot（개발봇）`. 설정에 없다.
const FULLWIDTH_Q: &str = "grokbot%EF%BC%88%EA%B0%9C%EB%B0%9C%EB%B4%87%EF%BC%89";

fn test_alias_actor(c: &mut Checks, w: &W) {
    let (st, b) = w.api.post(
        "/capture",
        &json!({"actor": ALIAS, "source_key": "alias:1", "said_by": "bot", "text": "별칭 시험", "items": [{"kind": "note", "title": "별칭 시험"}]}),
    );
    c.check_d("API12 설정의 별칭 이름표로 쓴다", st == 201 && b["items"][0]["created_by"] == ALIAS, &b);
    let (st, b) = w.get(&format!("/activity?days=1&per_actor=5&actor={ALIAS_Q}"));
    let groups = b.as_array().cloned().unwrap_or_default();
    c.check_d("API12a 별칭으로 활동을 거른다", st == 200 && !groups.is_empty() && groups.iter().all(|g| g["actor"] == ALIAS), &b);
    c.check("API12b 별칭으로 작업판을 시작한다", w.get(&format!("/work/start?actor={ALIAS_Q}&session=s1")).0 == 200);
    c.check("API12c 별칭으로 남길 말을 읽는다", w.get(&format!("/work/unsaid?actor={ALIAS_Q}&session=s1")).0 == 200);
    for path in ["/activity?days=1&actor=", "/work/start?session=s1&actor=", "/work/unsaid?session=s1&actor="] {
        c.check(format!("API12d 설정에 없는 별칭은 400 ({path})"), w.get(&format!("{path}{FULLWIDTH_Q}")).0 == 400);
    }
    c.check("API12e 영문 이름표는 그대로 시작한다", w.get("/work/start?actor=mybot&session=s1").0 == 200);
    c.check("API12f 설정에서 빠진 영문 이름표의 활동도 읽는다", w.get("/activity?days=1&actor=retired-bot").0 == 200);
    let mut want = Vec::new();
    for i in 0..9 {
        let (st, b) = w.post(
            "/work/add",
            json!({"project": "A", "source_key": format!("alias-q-{i}"), "items": [{"title": format!("별칭 일 {i}"), "for": ALIAS}]}),
        );
        c.check_d(format!("API12g 별칭에게 일을 맡긴다 ({i})"), st == 201, &b);
        want.push(b["items"][0]["id"].as_i64().unwrap_or(-1));
    }
    let (st, other) = w.post("/work/add", json!({"project": "A", "source_key": "alias-other", "items": [{"title": "남", "for": "codex"}]}));
    let other_id = other["items"][0]["id"].as_i64().unwrap_or(-1);
    let start = w.get(&format!("/work/start?actor={ALIAS_Q}&session=s1"));
    let (assigned, ready) = (ids(&start.1["assigned"]), ids(&start.1["ready"]));
    c.check_d(
        "API12h 한도를 안 주면 별칭 일 9개가 지정과 할 수 있음에 다 있다",
        st == 201 && start.0 == 200 && assigned == want && ready == want && !assigned.contains(&other_id),
        format!("assigned {assigned:?} ready {ready:?} want {want:?}"),
    );
    let cut = w.get(&format!("/work/start?actor={ALIAS_Q}&session=s1&limit=8"));
    c.check_d("API12i limit 8 은 앞 8개만 준다", cut.0 == 200 && ids(&cut.1["assigned"]) == want[..8], format!("{cut:?}"));
}

fn test_owner(c: &mut Checks, w: &W) {
    let t = w.make("A", json!({}));
    w.post("/work/claim", json!({"id": t, "actor": "codex", "session": "c1"}));
    let (st, b) = w.post("/work/claim", json!({"id": t, "force": true}));
    c.check_d("API5 소유자가 아닌 force 는 403", st == 403 && b["error"] == "not_owner", &b);
    let (st, b) = w.post("/work/release", json!({"id": t, "force": true}));
    c.check_d("API5a release force 도 403", st == 403 && b["error"] == "not_owner", &b);
    let (st, b) = w.post("/work/release", json!({"id": t, "actor": "user", "session": "", "force": true}));
    c.check_d("API5b 소유자는 잠금을 푼다", st == 200 && is_none(&b["item"], "assignee"), &b);
    let u = w.make("A", json!({}));
    w.post("/work/claim", json!({"id": u, "actor": "codex", "session": "c1"}));
    let (st, b) = w.post("/work/post", json!({"id": u, "actor": "user", "session": "", "text": "소유자 메모"}));
    c.check_d("API5c 소유자는 force 없이 기록한다", st == 200, &b);
    let (st, b) = w.post("/work/post", json!({"id": u, "text": "남의 일"}));
    c.check_d("API5d 남은 claimed", st == 409 && b["error"] == "claimed", &b);
    let (st, b) = w.post("/work/post", json!({"id": w.make("A", json!({})), "text": "잡지 않은 일"}));
    c.check_d("API5e 잡지 않은 일은 not_claimed", st == 409 && b["error"] == "not_claimed", &b);
    c.check_d("API5f 거절 답에 다음에 할 명령이 붙는다", b["next"].as_str().is_some_and(|n| n.contains("work claim")), &b);
}

fn test_retry(c: &mut Checks, w: &W) {
    let t = w.make("A", json!({}));
    w.post("/work/claim", json!({"id": t}));
    let once = || w.post("/work/post", json!({"id": t, "text": "한 번", "source_key": "r-1", "fields": {"branch": "b"}}));
    let (a, b) = (once(), once());
    c.check_d(
        "API7 같은 키 재시도는 같은 답이고 글이 늘지 않는다",
        a.0 == 200
            && b.0 == 200
            && a.1["item"]["id"] == b.1["item"]["id"]
            && a.1["document_id"] == b.1["document_id"]
            && b.1["replayed"] == true
            && w.journal(t).as_array().map(Vec::len) == Some(1),
        format!("{a:?} {b:?}"),
    );
    let (st, x) = w.post("/work/post", json!({"id": t, "text": "다른 글", "source_key": "r-1"}));
    c.check_d("API7a 같은 키 다른 글은 409", st == 409 && x["error"] == "source_key_reused", &x);
    let other = w.make("A", json!({}));
    w.post("/work/claim", json!({"id": other}));
    let (st, x) = w.post("/work/post", json!({"id": other, "text": "한 번", "source_key": "r-1"}));
    c.check_d("API7c 같은 키로 다른 일을 기록하면 409", st == 409 && x["error"] == "source_key_reused", &x);
    let (st, x) = w.post("/work/done", json!({"id": t, "evidence": "머지 abc", "source_key": "r-1", "text": "한 번"}));
    c.check_d("API7d 같은 키로 다른 연산을 하면 409", st == 409 && x["error"] == "source_key_reused", &x);
    let done = || w.post("/work/done", json!({"id": t, "evidence": "머지 abc", "source_key": "r-2", "text": "끝"}));
    let (f, g) = (done(), done());
    c.check_d(
        "API7b done 재시도도 같은 답이다",
        f.0 == 200 && g.0 == 200 && f.1["document_id"] == g.1["document_id"],
        format!("{f:?} {g:?}"),
    );
}

fn test_add(c: &mut Checks, w: &W) {
    let fresh = w.next();
    let (st, b) = w.post(
        "/work/add",
        json!({"repo": format!("o/new{fresh}"), "items": [{"title": "프로젝트 없음"}], "source_key": format!("add-{fresh}")}),
    );
    c.check_d(
        "API8 프로젝트도 저장소 기록도 없으면 409 이고 아무것도 안 만든다",
        st == 409 && b["error"] == "unknown_project" && w.get(&format!("/work?repo=o/new{fresh}")).1["items"] == json!([]),
        &b,
    );
    let (st, b) = w.post("/work/add", json!({"project": "A", "repo": "O/Learned", "items": [{"title": "처음"}], "source_key": "add-a"}));
    c.check_d("API8a 프로젝트를 주면 만든다", st == 201 && b["items"].as_array().map(Vec::len) == Some(1), &b);
    w.post("/work/add", json!({"project": "B", "repo": "o/learned", "items": [{"title": "다음"}], "source_key": "add-b"}));
    let (st, b) = w.post("/work/add", json!({"repo": "O/LEARNED", "items": [{"title": "이어서"}], "source_key": "add-c"}));
    let got = w.get("/work?repo=O/Learned").1["items"].clone();
    let row = common::pick(&got, b["items"][0]["id"].as_i64().unwrap_or(-1));
    c.check_d("API8b 프로젝트를 안 주면 그 저장소가 가장 최근에 쓴 프로젝트다", st == 201 && row["project"] == "B", &row);
    let (st, b) = w.post("/work/add", json!({"project": "없는 프로젝트", "items": [{"title": "x"}]}));
    c.check_d("API8c 모르는 프로젝트는 409", st == 409 && b["error"] == "unknown_project", &b);
    let detail = |b: &Value| b["detail"].as_str().unwrap_or("").to_owned();
    let (st, b) = w.post("/work/add", json!({"project": "A", "items": [{"key": "a", "title": "가"}, {"key": "a", "title": "나"}]}));
    c.check_d("API8d 겹친 key 는 400 이고 key 를 알린다", st == 400 && detail(&b).contains('a'), &b);
    let (st, b) = w.post("/work/add", json!({"project": "A", "items": [{"key": "a", "title": "가", "after": ["없음"]}]}));
    c.check_d("API8e 모르는 after 는 400 이고 값을 알린다", st == 400 && detail(&b).contains("없음"), &b);
    let (st, b) = w.post("/work/add", json!({"project": "A", "items": [{"title": "가", "for": "오타봇"}]}));
    c.check_d("API8f 없는 이름표에게 지정할 수 없다", st == 400 && b["error"] == "unknown_actor", &b);
    c.check("API8g 항목 없으면 400", w.post("/work/add", json!({"project": "A", "items": []})).0 == 400);
    c.check("API8j key 가 null 이면 400", w.post("/work/add", json!({"project": "A", "items": [{"key": null, "title": "x"}]})).0 == 400);
    let chain = || {
        w.post(
            "/work/add",
            json!({"project": "A", "repo": "o/chain", "ref": "D-9", "source_key": "add-chain",
                   "items": [{"key": "x", "title": "앞"}, {"key": "y", "title": "뒤", "after": ["x"], "for": "codex"}]}),
        )
    };
    let (_, b) = chain();
    let key_id =
        |k: &str| b["items"].as_array().and_then(|a| a.iter().find(|r| r["key"] == k)).map_or(-1, |r| r["id"].as_i64().unwrap_or(-1));
    let view = w.get("/work?repo=o/chain").1["items"].clone();
    let y = common::pick(&view, key_id("y"));
    c.check_d(
        "API8h 묶음 기본값과 선행",
        y["deps"] == json!([key_id("x")]) && y["props"]["ref"] == "D-9" && y["props"]["for"] == "codex",
        &view,
    );
    let (st, b2) = chain();
    c.check_d("API8i 묶음 재시도는 200 이고 같은 답이다", st == 200 && b2["items"] == b["items"], &b2);
}

/// 봇이 capture 로 만든 개발 일에는 repo 가 채워져 개인 할 일 화면에 섞이지 않는다. 사람의 capture 는 그대로다.
fn test_bot_capture_repo(c: &mut Checks, w: &W) {
    // 앞 시험들이 프로젝트 A 에 저장소 일을 계속 더하므로 이 시험만 쓰는 프로젝트를 따로 둔다.
    w.core.seed_projects(&["BCR"]);
    let (st, b) =
        w.post("/work/add", json!({"project": "BCR", "repo": "o/learned", "items": [{"title": "저장소 기록"}], "source_key": "bcr-seed"}));
    c.check_d("API13s 시험용 프로젝트에 저장소 일을 만든다", st == 201, &b);
    let cap = |actor: &str, said_by: &str, key: &str, item: Value| {
        w.api.post("/capture", &json!({"actor": actor, "source_key": key, "said_by": said_by, "text": key, "items": [item]}))
    };
    let (st, b) = cap("mybot", "bot", "bcr-1", json!({"kind": "task", "title": "봇 개발 일", "project": "BCR"}));
    c.check_d(
        "API13 봇의 capture 는 프로젝트의 최근 저장소를 repo 로 채운다",
        st == 201 && b["items"][0]["props"]["repo"] == "o/learned",
        &b,
    );
    let id = b["items"][0]["id"].as_i64().unwrap_or(-1);
    let (st, today) = w.get("/today");
    let shown = today["tasks"].as_array().is_some_and(|t| t.iter().any(|x| x["id"] == id));
    c.check_d("API13a 채운 일은 개인 오늘 할 일에 없다", st == 200 && !shown, &today);
    let (st, b) =
        cap("mybot", "bot", "bcr-2", json!({"kind": "task", "title": "직접 지정", "project": "BCR", "props": {"repo": "o/other"}}));
    c.check_d("API13b 봇이 repo 를 주면 그대로 둔다", st == 201 && b["items"][0]["props"]["repo"] == "o/other", &b);
    let (st, b) = cap("mybot", "bot", "bcr-3", json!({"kind": "task", "title": "프로젝트 없음"}));
    c.check_d("API13c 프로젝트가 없으면 채우지 않는다", st == 201 && b["items"][0]["props"].get("repo").is_none(), &b);
    let (st, b) = cap("mybot", "bot", "bcr-4", json!({"kind": "note", "title": "메모", "project": "BCR"}));
    c.check_d("API13d 일이 아니면 채우지 않는다", st == 201 && b["items"][0]["props"].get("repo").is_none(), &b);
    let (st, b) = cap("user", "user", "bcr-5", json!({"kind": "task", "title": "사람 일", "project": "BCR"}));
    c.check_d("API13e 사람의 capture 는 채우지 않는다", st == 201 && b["items"][0]["props"].get("repo").is_none(), &b);
    let (st, b) = cap("user", "bot", "bcr-6", json!({"kind": "task", "title": "소유자 이름표", "project": "BCR"}));
    c.check_d("API13f 소유자 이름표는 채우지 않는다", st == 201 && b["items"][0]["props"].get("repo").is_none(), &b);
}

fn test_reads(c: &mut Checks, w: &W) {
    let t = w.make("B", json!({"repo": "o/read"}));
    c.check("API9 이름으로 읽는다", ids(&w.get(&format!("/work?name={}", q("B"))).1["items"]).contains(&t));
    let (st, b) = w.get(&format!("/work?name={}", q("없는 곳")));
    c.check_d("API9a 모르는 이름은 409", st == 409 && b["error"] == "unknown_project", &b);
    c.check("API9b 조건이 없으면 400", w.get("/work").0 == 400);
    c.check("API9c 잘못된 저장소는 400", w.get("/work?repo=not-a-repo").0 == 400);
    let start = w.get("/work/start?actor=mybot&session=s1&repo=O/Read&limit=8");
    c.check_d("API9d 시작 요약", start.0 == 200 && ids(&start.1["ready"]) == [t], format!("{start:?}"));
    let empty = w.get("/work/start?actor=mybot&session=s1&repo=o/none").1;
    let full = empty.as_object().is_some_and(|o| o.iter().any(|(k, v)| k != "mine" && truthy(v)));
    c.check_d("API9e 일 없는 저장소는 모두 비어 있다", empty.is_object() && !full, &empty);
    w.post("/work/claim", json!({"id": t, "session": "r1"}));
    let now = w.get("/work/now").1;
    c.check_d("API9f 지금 하는 일", ids(&now["now"]).contains(&t), &now);
    let un = w.get("/work/unsaid?actor=mybot&session=r1");
    c.check_d("API9g 글 없는 일", un.0 == 200 && ids(&un.1) == [t], format!("{un:?}"));
    let before = w.get("/work?repo=o/read").1["items"][0].clone();
    let (st, b) = w.post("/work/touch", json!({"session": "r1"}));
    let after = w.get("/work?repo=o/read").1["items"][0].clone();
    c.check_d("API9h touch 는 버전을 안 올린다", st == 200 && b["touched"] == 1 && after["version"] == before["version"], &b);
    let (st, b) = w.post("/work/touch", json!({"session": "r1", "end": true}));
    c.check_d("API9i 세션 끝", st == 200 && b["touched"] == 1, &b);
    let types = w.get("/types").1;
    c.check_d("API9j 기본 틀은 사용자 틀 목록에 없다", types.as_array().is_some_and(|a| a.iter().all(|t| t["name"] != "작업")), &types);
    let (st, o) = w.get("/work/overview");
    c.check_d(
        "API11 /work/overview 는 세 칸을 준다",
        st == 200 && keyset(&o) == ["lanes", "logs", "tasks"].map(String::from).into() && ids(&o["tasks"]).contains(&t),
        format!("{st} {o}"),
    );
}

fn test_refusals(c: &mut Checks, w: &W) {
    let (a, b) = (w.make("A", json!({})), w.make("A", json!({})));
    w.api.post("/link", &json!({"actor": "mybot", "from": b, "to": a, "kind": "depends_on"}));
    let (st, r) = w.post("/work/claim", json!({"id": b}));
    c.check_d("API10 waiting 은 409", st == 409 && r["error"] == "waiting", &r);
    let kept = w.make("A", json!({"for": "codex"}));
    let (st, r) = w.post("/work/claim", json!({"id": kept}));
    c.check_d("API10a reserved 는 409", st == 409 && r["error"] == "reserved", &r);
    let blk = w.make("A", json!({}));
    w.post("/work/claim", json!({"id": blk}));
    w.post("/work/post", json!({"id": blk, "text": "막힘", "fields": {"blocked_on": "키"}}));
    let (st, r) = w.post("/work/claim", json!({"id": blk, "session": "s9"}));
    c.check_d("API10b blocked 는 409", st == 409 && r["error"] == "blocked", &r);
    // 057: 막힌 일은 담당이 아닌 이름표도 푼다. 살아 있는 남의 잡기가 있으면 claimed 다.
    let (st, r) = w.post("/work/post", json!({"id": blk, "actor": "codex", "session": "c1", "text": "풀림", "fields": {"unblock": true}}));
    c.check_d("API10d 잡기가 살아 있는 막힌 일은 다른 이름표가 못 푼다", st == 409 && r["error"] == "claimed", &r);
    let free = w.make("A", json!({}));
    w.post("/work/claim", json!({"id": free}));
    w.post("/work/post", json!({"id": free, "text": "막힘", "fields": {"blocked_on": "키"}}));
    w.core.scalar(&format!("update core.claims set until = now() - interval '1 minute' where item_id = {free} returning 1"));
    let (st, r) = w.post("/work/claim", json!({"id": free, "actor": "codex", "session": "c1"}));
    c.check_d("API10e 기한이 지나도 막힌 일은 못 잡는다", st == 409 && r["error"] == "blocked", &r);
    let (st, r) = w.post("/work/post", json!({"id": free, "actor": "codex", "session": "c1", "text": "풀림", "fields": {"unblock": true}}));
    c.check_d(
        "API10f 잡기가 없는 막힌 일은 다른 이름표가 푼다",
        st == 200 && r["item"]["status"] == "todo" && r["item"]["stage"] == "expired",
        &r,
    );
    w.post("/work/done", json!({"id": blk, "evidence": "끝"}));
    let (st, r) = w.post("/work/claim", json!({"id": blk}));
    c.check_d("API10c done 은 409", st == 409 && r["error"] == "done", &r);
}

/// 저장소 보드 재료: 단계별 개수는 저장소 전체, 작업일지는 일마다 마지막 하나, 취소한 일은 없다.
fn test_board(c: &mut Checks, w: &W) {
    let repo = json!({"repo": "o/board"});
    let todo = w.make("A", repo.clone());
    let doing = w.make("A", repo.clone());
    w.post("/work/claim", json!({"id": doing, "session": "sb"}));
    w.post("/work/post", json!({"id": doing, "session": "sb", "text": "먼저 한 일"}));
    w.post("/work/post", json!({"id": doing, "session": "sb", "text": "나중 한 일"}));
    let done = w.make("A", repo.clone());
    w.post("/work/claim", json!({"id": done, "session": "sb"}));
    w.post("/work/done", json!({"id": done, "session": "sb", "evidence": "머지 abc"}));
    let gone = w.make("A", repo.clone());
    w.core.update(gone, 1, &json!({"status": "cancelled"}));
    let (st, b) = w.get("/work/board?repo=o/board");
    c.check_d(
        "API20 보드 개수는 단계를 다섯 칸으로 센다",
        st == 200 && b["counts"] == json!({"todo": 1, "doing": 1, "review": 0, "blocked": 0, "done": 1}),
        &b,
    );
    let mine: Vec<&Value> = b["logs"].as_array().map(|l| l.iter().filter(|x| x["task"] == json!(doing)).collect()).unwrap_or_default();
    c.check_d(
        "API21 작업일지는 일마다 마지막 하나",
        mine.len() == 1
            && mine[0]["text"] == "나중 한 일"
            && mine[0]["by"] == "mybot"
            && mine[0]["title"].as_str().is_some_and(|t| t.starts_with("일 ")), // 300개 밖 일도 제목이 보이게
        &b["logs"],
    );
    let shown = ids(&b["items"]);
    c.check_d("API22 취소한 일은 보드에 없다", shown.contains(&todo) && !shown.contains(&gone), &b["items"]);
    c.check("API23 틀린 저장소 이름은 400", w.get("/work/board?repo=%3Cb%3E").0 == 400);
    c.check_d(
        "API24 일마다 마지막으로 바뀐 시각",
        b["changed"][todo.to_string()].is_string() && b["changed"][doing.to_string()].is_string(),
        &b["changed"],
    );
}

/// 노션 「봇 규칙」의 끝 모양: 끝낼 때 보고는 본문 맨 위, 결과 주소는 result 칸, 날은 끝낸 날이고 전의 날은 작업일지 끝 줄.
/// 사용자가 쓴 할 일에는 보고만 넣고 상태·날·담당은 그대로다. 작업판 일에는 보고만 넣을 수 없다.
fn test_notion_shape(c: &mut Checks, w: &W) {
    let n = w.next();
    let made = w.core.capture(
        &json!([{"kind": "task", "title": format!("보고 일 {n}"), "project": "A", "day": "2026-01-05", "body": "원래 본문",
                 "props": {"repo": "o/shape"}}]),
        &format!("shape-{n}"),
    );
    let t = made["items"][0]["id"].as_i64().unwrap();
    let today = w.core.scalar("select (now() at time zone core.tz())::date");
    let item = |id: i64| w.get(&format!("/item?id={id}")).1;
    w.post("/work/claim", json!({"id": t}));
    let report = "**결론: 됐어요**\n### 된 일\n- ✅ 하나";
    let (st, b) =
        w.post("/work/done", json!({"id": t, "evidence": "머지 abc", "text": "끝", "report": report, "result": "https://docs.example/a"}));
    let got = item(t);
    c.check_d(
        "API30 끝낼 때 보고는 본문 맨 위, 결과 주소는 result, 날은 끝낸 날",
        st == 200
            && got["body"] == format!("{report}\n\n원래 본문")
            && got["props"]["result"] == "https://docs.example/a"
            && got["props"]["evidence"] == "머지 abc"
            && got["day"] == today.as_str()
            && got["status"] == "done",
        format!("{b} {got}"),
    );
    let logs = w.journal(t);
    let last = logs.as_array().and_then(|a| a.first()).cloned().unwrap_or_default();
    c.check_d(
        "API30a 전에 적힌 날은 작업일지 끝 줄에 남고 제목은 봇의 글이다",
        last["title"] == "끝" && last["excerpt"].as_str().is_some_and(|x| x.contains("원래 날: 2026-01-05")),
        &logs,
    );
    let t2 = w.make("A", json!({}));
    w.post("/work/claim", json!({"id": t2}));
    let (st, b) = w.post("/work/done", json!({"id": t2, "evidence": "x", "result": "docs.example/a"}));
    c.check_d("API30b 결과 주소가 주소 모양이 아니면 거절하고 끝내지 않는다", st == 400 && item(t2)["status"] == "todo", &b);
    let (st, b) = w.post("/work/done", json!({"id": t2, "evidence": "x"}));
    let got = item(t2);
    c.check_d(
        "API30c 보고 없이 끝내면 본문은 그대로이고 날만 채운다",
        st == 200 && !truthy(&got["body"]) && got["day"] == today.as_str() && got["props"].get("result").is_none(),
        format!("{b} {got}"),
    );

    // 사용자가 쓴 할 일: 잡지 않고 보고만 넣는다
    let mine = w.core.capture(
        &json!([{"kind": "task", "title": format!("내 일 {n}"), "project": "A", "day": "2026-01-09", "body": "내가 쓴 글"}]),
        &format!("mine-{n}"),
    )["items"][0]["id"]
        .as_i64()
        .unwrap();
    let before = item(mine);
    let (st, b) = w.post("/work/report", json!({"id": mine, "report": report}));
    let got = item(mine);
    c.check_d(
        "API31 사용자 할 일에는 보고만 맨 위에 넣고 상태·날·담당은 그대로다",
        st == 200
            && got["body"] == format!("{report}\n\n내가 쓴 글")
            && got["status"] == before["status"]
            && got["day"] == "2026-01-09"
            && got["assignee"] == before["assignee"],
        format!("{b} {got}"),
    );
    let (st, b) = w.post("/work/report", json!({"id": mine, "report": report}));
    c.check_d(
        "API31a 같은 보고를 다시 보내면 한 번만 들어간다",
        st == 200 && b["replayed"] == true && item(mine)["body"] == format!("{report}\n\n내가 쓴 글"),
        &b,
    );
    let (st, b) = w.post("/work/report", json!({"id": t, "report": "x"}));
    c.check_d("API31b 작업판 일에는 보고만 넣을 수 없다(work_done 으로 끝낸다)", st == 400 && b["error"] == "invalid_change", &b);
    c.check("API31c 빈 보고는 400", w.post("/work/report", json!({"id": mine, "report": " "})).0 == 400);
    w.post("/work/claim", json!({"id": mine, "session": "other"}));
    let (st, b) = w.post("/work/report", json!({"id": mine, "report": "다른 보고"}));
    c.check_d("API31d 다른 세션이 잡고 있으면 409", st == 409 && b["error"] == "claimed", &b);
}

#[test]
fn work_api() {
    let mut c = Checks::new("work_api");
    let db = TestDb::migrated("work_api");
    let core = Core::new(&db);
    core.seed_projects(&["A", "B"]);
    let tmp = Tmp::new("work-api");
    let conf = common::conf(
        &tmp,
        "engram.toml",
        &[("engram_actors", strs(&["mybot", "codex", "user", "admin", ALIAS])), ("owner_actor", s("user"))],
    );
    let log = File::create(tmp.join("api.log")).unwrap();
    let host = base().primary_host().to_owned();
    let api = start_api(&conf, &db.name, &[("ENGRAM_SELF_HOST", host.as_str())], Some(&log));
    let w = W { api: &api, core: &core, seq: AtomicUsize::new(0) };
    test_claim_race(&mut c, &w);
    test_inputs(&mut c, &w);
    test_owner(&mut c, &w);
    test_retry(&mut c, &w);
    test_add(&mut c, &w);
    test_bot_capture_repo(&mut c, &w);
    test_reads(&mut c, &w);
    test_refusals(&mut c, &w);
    test_alias_actor(&mut c, &w);
    test_board(&mut c, &w);
    test_notion_shape(&mut c, &w);
}
