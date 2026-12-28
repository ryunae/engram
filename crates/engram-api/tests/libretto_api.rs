//! 리베레토 연결(마이그레이션 120). 주인이 고른 노트만 초안으로 보내고, 봇은 보내지도 보지도 못한다.
//! 받는 쪽은 이 시험이 127.0.0.1 에 띄우는 가짜 서버다(진짜 리베레토 주소로는 보내지 않는다).
//! - 연결이 닫혀 있으면 보내지 않는다. 확인 화면이 받은 지문과 다르면 보내지 않는다(send_changed).
//! - 민감 태그, 민감 프로젝트(가린 영역), 비밀값, 노트가 아닌 것은 막는다. 받은 글과 똑같으면 다시 보내지 않는다.
//! - 받은 노트를 고치면 달라진 곳(지난번에 보낸 글과 견줌)을 보고 다시 보낸다(같은 doc, 다음 rev). 태그만 바꾼 노트는 고친 노트로
//!   치지 않는다. 「이번에는 안 보냄」은 또 고칠 때까지 묻지 않는다. 리베레토에서 버린 글이면 같은 글도 간다.
//! - 나가는 글에 엔그램 안쪽 주소가 없고, 그림과 멘션은 표시와 이름으로 바뀐다. 토큰은 답과 로그에 남지 않는다.
//! - 잠시 끊기면(503) 켜진 동안 같은 id 로 다시 보낸다. 끄면 멈추고 다시 켜도 저절로 나가지 않는다(주인이 다시 누름).
//! - 거절(401)이나 리베레토 쪽 꺼짐(404 connection_off)은 멈추고, 기다림을 다 쓰면 gave_up 으로 멈춘다. 멈춘 것은 취소할 수 있다.
//!
//! 예시 자료는 지어낸 것이다.
#![cfg(feature = "libretto")]

mod common;

/// 가짜 API 부르기: (방법, 길, 몸, 토큰) -> (상태, 답)
type Call<'a> = dyn FnMut(&str, &str, Option<Value>, &str) -> (u16, Value) + 'a;

use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use common::{Core, poll, s, start_api, strs};
use engram_core::pg::lit_str;
use engram_testkit::db::{TestDb, base};
use engram_testkit::{Tmp, Value, json};
use sha2::{Digest, Sha256};

const TOKEN: &str = "fake-libretto-token-0123456789";

/// 몸의 actor 를 바꾼 것.
fn with_actor(body: &Value, actor: &str) -> Value {
    let mut b = body.clone();
    b["actor"] = json!(actor);
    b
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn make(db: &TestDb, n: u8, actor: &str, scopes: &[&str]) -> String {
    let raw = format!("egt_{}", hex(&[n; 32]));
    let sha = hex(&Sha256::digest(raw.as_bytes()));
    let arr = scopes.iter().map(|x| format!("'{x}'")).collect::<Vec<_>>().join(",");
    db.scalar(&format!("select auth.token_new('{actor}', array[{arr}]::text[], 30, '시험', '{sha}', 'user')")).unwrap();
    format!("Bearer {raw}")
}

/// 받은 요청 하나.
#[derive(Clone, Debug)]
struct Got {
    method: String,
    path: String,
    auth: String,
    kind: String,
    body: Value,
}

type Answers = Arc<Mutex<VecDeque<(u16, String)>>>;

/// 가짜 리베레토. 답할 것을 차례로 꺼낸다. 보내기(POST)는 비면 200 accepted, 목록 읽기(GET)는 비면 404 connection_off 다.
struct Fake {
    port: u16,
    answers: Answers,
    lists: Answers,
    got: Arc<Mutex<Vec<Got>>>,
}

impl Fake {
    fn start() -> Fake {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let answers: Answers = Arc::default();
        let lists: Answers = Arc::default();
        let got: Arc<Mutex<Vec<Got>>> = Arc::default();
        let (a, l, g) = (answers.clone(), lists.clone(), got.clone());
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { continue };
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut first = String::new();
                if reader.read_line(&mut first).is_err() {
                    continue;
                }
                let method = first.split_whitespace().next().unwrap_or("").to_owned();
                let path = first.split_whitespace().nth(1).unwrap_or("").to_owned();
                let (mut len, mut auth, mut kind) = (0usize, String::new(), String::new());
                loop {
                    let mut line = String::new();
                    if reader.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
                        break;
                    }
                    let (k, v) = line.split_once(':').unwrap_or(("", ""));
                    match k.to_ascii_lowercase().as_str() {
                        "content-length" => len = v.trim().parse().unwrap_or(0),
                        "authorization" => auth = v.trim().to_owned(),
                        "content-type" => kind = v.trim().to_owned(),
                        _ => {}
                    }
                }
                let mut body = vec![0; len];
                let _ = reader.read_exact(&mut body);
                let body: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
                let read = method == "GET";
                g.lock().unwrap().push(Got { method, path, auth, kind, body });
                let (status, text) = if read {
                    l.lock().unwrap().pop_front().unwrap_or((404, r#"{"error":"connection_off","field":"","detail":""}"#.into()))
                } else {
                    a.lock().unwrap().pop_front().unwrap_or((200, r#"{"state":"accepted","url":"https://example.com/admin/x"}"#.into()))
                };
                let _ = write!(
                    stream,
                    "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{text}",
                    text.len()
                );
            }
        });
        Fake { port, answers, lists, got }
    }

    fn answer(&self, status: u16, body: &str) {
        self.answers.lock().unwrap().push_back((status, body.to_owned()));
    }

    fn list(&self, status: u16, body: &str) {
        self.lists.lock().unwrap().push_back((status, body.to_owned()));
    }

    /// 보내기(POST)만.
    fn got(&self) -> Vec<Got> {
        self.got.lock().unwrap().iter().filter(|g| g.method != "GET").cloned().collect()
    }

    /// 목록 읽기(GET)만.
    fn reads(&self) -> Vec<Got> {
        self.got.lock().unwrap().iter().filter(|g| g.method == "GET").cloned().collect()
    }

    fn for_doc(&self, doc: &str) -> Vec<Got> {
        self.got().into_iter().filter(|g| g.body["data"]["doc"] == doc).collect()
    }
}

#[test]
fn only_the_owner_sends_chosen_notes_and_short_drops_are_retried_while_on() {
    let db = TestDb::migrated("libretto_api");
    let tmp = Tmp::new("libretto_api");
    let fake = Fake::start();
    let token_file = tmp.join("libretto-token");
    std::fs::write(&token_file, format!("{TOKEN}\n")).unwrap();
    let mut lib = toml::Table::new();
    lib.insert("url".into(), s(&format!("http://127.0.0.1:{}/api/link/", fake.port)));
    lib.insert("token_file".into(), s(&token_file.to_string_lossy()));
    let conf = common::conf(
        &tmp,
        "engram.toml",
        &[
            ("engram_actors", strs(&["mybot", "user"])),
            ("owner_actor", s("user")),
            ("engram_require_token", toml::Value::Boolean(true)),
            ("engram_allowed_hosts", strs(&["mac-mini.example.org"])),
            ("libretto", toml::Value::Table(lib)),
        ],
    );
    let host = base().primary_host().to_owned();
    let log_path = tmp.join("api.log");
    let log = std::fs::File::create(&log_path).unwrap();
    let api = start_api(&conf, &db.name, &[("ENGRAM_SELF_HOST", host.as_str()), ("ENGRAM_LINK_EVERY", "1")], Some(&log));
    let owner = make(&db, 1, "user", &["read", "owner"]);
    let bot = make(&db, 2, "mybot", &["read", "write"]);
    let mut seen: Vec<Value> = Vec::new();
    let mut call = |method: &str, path: &str, body: Option<Value>, auth: &str| {
        let (st, out) = api.call(method, path, body.as_ref(), &[("Authorization", auth)]);
        seen.push(out.clone());
        (st, out)
    };

    // 노트들. 사람 한 명, 민감 프로젝트 하나
    let core = Core::new(&db);
    core.call(&format!(
        "select core.create_project({}, {}, 'admin', '김가람', 'person', null, null, null, null, null, null, null, null, null, null, 'p-who', null)",
        lit_str(&core.host),
        core.epoch
    ));
    core.seed_projects(&["숨긴 고객사"]);
    let id_of = |name: &str| -> i64 {
        db.scalar(&format!("select id from core.items where title = {} order by id limit 1", lit_str(name))).unwrap().parse().unwrap()
    };
    let who = id_of("김가람");
    let mut n = 0;
    let mut note = |title: &str, body: &str, extra: Value| -> i64 {
        n += 1;
        let mut row = json!({"kind": "note", "title": title, "body": body});
        row.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        let out = core.capture(&json!([row]), &format!("n{n}"));
        out["items"][0]["id"].as_i64().unwrap()
    };
    let tea = note(
        "보이차 노트",
        &format!(
            "# 보이차 노트\n\n[[#{who}|가람 님]] 과 마신 차. ![찻잔](/img/3)\n자세한 것은 [메모](/item/1) 와 http://127.0.0.1:8772/now 에.\n\
             바깥 [자료](https://example.com/tea) 는 남는다. <b>굵게</b>\n\n# 다음에\n\n## 살 것\n\n```\n# 코드 안\n```\n"
        ),
        json!({}),
    );
    let secret_tag = note("민감 노트", "보내면 안 되는 글", json!({}));
    let secret_area = note("고객사 노트", "고객사 글", json!({"project": "숨긴 고객사"}));
    let password = note("비밀번호 노트", &format!("{}=hunter2-example", "password"), json!({}));
    let retry = note("다시 보낼 노트", "잠시 끊겨도 간다", json!({}));
    let paused = note("멈출 노트", "끄면 멈춘다", json!({}));
    let refused = note("거절될 노트", "토큰이 틀리면 멈춘다", json!({}));
    let gave_up = note("포기할 노트", "끝까지 안 되면 멈춘다", json!({}));
    let lib_off = note("리베레토 꺼짐 노트", "리베레토에 토큰이 없으면 멈춘다", json!({}));
    let task = core.capture(&json!([{"kind": "task", "title": "할 일은 안 간다"}]), "t1")["items"][0]["id"].as_i64().unwrap();
    db.scalar(&format!(
        "select set_config('engram.owner', 'on', true); \
         update core.items set tags = tags || array['민감'] where id in ({secret_tag}, {}) returning 1",
        id_of("숨긴 고객사")
    ))
    .unwrap();

    // 상태: 주인만. 처음엔 닫힘, 받는 쪽과 토큰은 있음
    let (st, out) = call("GET", "/libretto", None, &bot);
    assert_eq!((st, out["error"].as_str()), (403, Some("token_scope")), "{out}");
    let (st, x) = call("GET", "/libretto", None, &owner);
    assert_eq!(st, 200, "{x}");
    assert_eq!(
        (x["module"].as_str(), x["on"].as_bool(), x["ready"].as_bool(), x["token"].as_bool()),
        (Some("libretto"), Some(false), Some(true), Some(true)),
        "{x}"
    );
    assert_eq!(x["site"].as_str(), Some(format!("http://127.0.0.1:{}", fake.port).as_str()));
    for path in [&*format!("/libretto/preview?id={tea}"), "/libretto/sends", "/libretto/send?id=1"] {
        let (st, out) = call("GET", path, None, &bot);
        assert_eq!((st, out["error"].as_str()), (403, Some("token_scope")), "{path} {out}");
    }

    // 미리보기: 나갈 글 그대로. 안쪽 주소 없음, 그림과 멘션은 표시와 이름, HTML 은 글자, 소제목은 ## 부터
    let preview = |call: &mut Call<'_>, id: i64| {
        let (st, p) = call("GET", &format!("/libretto/preview?id={id}"), None, &owner);
        assert_eq!(st, 200, "{p}");
        p
    };
    let p = preview(&mut call, tea);
    let body = p["body"].as_str().unwrap();
    assert_eq!(p["title"], "보이차 노트");
    assert!(!body.contains("127.0.0.1") && !body.contains("/item/1") && !body.contains("/img/3") && !body.starts_with('#'), "{body}");
    assert!(
        body.contains("가람 님") && body.contains("[주인 확인] 그림: 찻잔") && body.contains("[자료](https://example.com/tea)"),
        "{body}"
    );
    assert!(body.contains("\\<b>굵게"), "{body}");
    // 리베레토는 소제목을 ## 부터 받는다: 남은 # 소제목이 있으면 모두 한 단계씩, 코드 안은 그대로
    assert!(body.contains("\n## 다음에\n") && body.contains("\n### 살 것\n") && body.contains("\n# 코드 안\n"), "{body}");
    assert_eq!(p["lowered"], 2, "{p}");
    assert_eq!((p["people"].clone(), p["images"].clone(), p["links"].clone()), (json!(["가람 님"]), json!(["찻잔"]), json!(["메모"])));
    assert_eq!(p["inner"], 1, "{p}");
    assert_eq!(p["blocks"], json!(["link_off"]), "{p}");

    // 닫혀 있으면 못 보낸다
    let send = |call: &mut Call<'_>, p: &Value, auth: &str| {
        call(
            "POST",
            "/libretto/send",
            Some(json!({"item": p["item"]["id"], "version": p["item"]["version"], "print": p["print"], "actor": "user"})),
            auth,
        )
    };
    let (st, out) = send(&mut call, &p, &owner);
    assert_eq!((st, out["error"].as_str()), (409, Some("link_off")), "{out}");

    // 켜기도 주인만
    let (st, out) = call("POST", "/libretto/switch", Some(json!({"on": true, "actor": "mybot"})), &bot);
    assert_eq!((st, out["error"].as_str()), (403, Some("token_scope")), "{out}");
    let (st, out) = call("POST", "/libretto/switch", Some(json!({"on": true, "actor": "user"})), &owner);
    assert_eq!((st, out["on"].as_bool(), out["changed"].as_bool()), (200, Some(true), Some(true)), "{out}");

    // 봇은 못 보낸다. 지문이 다르면(그 사이 바뀜) 못 보낸다
    let (st, out) = send(&mut call, &p, &bot);
    assert_eq!((st, out["error"].as_str()), (403, Some("token_scope")), "{out}");
    let (st, out) = call(
        "POST",
        "/libretto/send",
        Some(json!({"item": tea, "version": p["item"]["version"], "print": "0".repeat(64), "actor": "user"})),
        &owner,
    );
    assert_eq!((st, out["error"].as_str()), (409, Some("send_changed")), "{out}");
    assert!(fake.got().is_empty());

    // 보낸다: 가짜 서버가 받은 것이 미리보기와 같다
    let (st, row) = send(&mut call, &p, &owner);
    assert_eq!((st, row["state"].as_str(), row["answer"].as_str()), (200, Some("done"), Some("accepted")), "{row}");
    assert!(row["url"].is_null(), "http 받는 쪽의 주소는 링크로 두지 않는다 {row}");
    let got = fake.got();
    assert_eq!(got.len(), 1);
    let g = &got[0];
    assert_eq!((g.path.as_str(), g.auth.as_str()), ("/api/link/", &*format!("Bearer {TOKEN}")));
    assert!(g.kind.starts_with("application/cloudevents+json"), "{}", g.kind);
    assert_eq!((g.body["source"].as_str(), g.body["type"].as_str()), (Some("/engram"), Some("draft.put.v1")), "{:?}", g.body);
    assert_eq!(g.body["id"], format!("engram-{tea}-1"));
    assert_eq!(g.body["data"], json!({"doc": format!("engram-{tea}"), "rev": 1, "title": "보이차 노트", "body": body}));

    // 받은 글과 똑같으면 다시 못 보낸다. 달라진 곳이 없다
    let p = preview(&mut call, tea);
    assert!(p["blocks"].as_array().unwrap().contains(&json!("already_sent")), "{p}");
    assert_eq!(
        (p["last"]["answer"].as_str(), p["same"].as_bool(), p["skipped"].as_bool(), p["diff"]["count"].as_i64()),
        (Some("accepted"), Some(true), Some(false), Some(0)),
        "{p}"
    );
    let (st, out) = send(&mut call, &p, &owner);
    assert_eq!((st, out["error"].as_str()), (409, Some("already_sent")), "{out}");

    // 막는 것: 민감 태그, 민감 프로젝트(가린 영역), 비밀값, 노트가 아님
    for (id, code) in [(secret_tag, "link_sensitive"), (secret_area, "link_sensitive"), (password, "link_secret"), (task, "link_not_note")]
    {
        let p = preview(&mut call, id);
        assert!(p["blocks"].as_array().unwrap().contains(&json!(code)), "{id} {p}");
        let (st, out) = send(&mut call, &p, &owner);
        assert_eq!((st, out["error"].as_str()), (409, Some(code)), "{id} {out}");
    }
    assert_eq!(fake.got().len(), 1, "막은 글은 나가지 않는다");

    // 고친 노트 다시 보내기. 고친 노트 목록도 주인만
    let resends = |call: &mut Call<'_>, q: &str| {
        let (st, out) = call("GET", &format!("/libretto/resends{q}"), None, &owner);
        assert_eq!(st, 200, "{out}");
        out
    };
    let (st, out) = call("GET", "/libretto/resends", None, &bot);
    assert_eq!((st, out["error"].as_str()), (403, Some("token_scope")), "{out}");
    assert_eq!(resends(&mut call, ""), json!([]));
    let edit = |changes: Value| {
        let v: i64 = db.scalar(&format!("select version from core.items where id = {tea}")).unwrap().parse().unwrap();
        core.call(&format!(
            "select core.update_item({}, {}, 'user', {tea}, {v}, {}::jsonb, null, null, null)",
            lit_str(&core.host),
            core.epoch,
            lit_str(&changes.to_string())
        ));
    };
    // 태그만 바꾸면 판은 커지지만 나갈 글이 같다: 목록에는 있되 changed 가 false 이고 확인 화면은 여전히 막는다
    edit(json!({"tags": ["차"]}));
    let r = resends(&mut call, "");
    assert_eq!((r.as_array().map(Vec::len), r[0]["item_id"].as_i64(), r[0]["changed"].as_bool()), (Some(1), Some(tea), Some(false)), "{r}");
    assert!(r[0].get("print").is_none(), "지문은 싣지 않는다 {r}");
    assert!(preview(&mut call, tea)["blocks"].as_array().unwrap().contains(&json!("already_sent")));
    // 본문을 고치면 막지 않는다. 달라진 곳은 지난번에 보낸 글과 견준 것이다
    let old = core.call(&format!("select to_jsonb(body) from core.items where id = {tea}")).as_str().unwrap().to_owned();
    edit(json!({"body": format!("{}\n덧붙인 문단.\n", old.replace("과 마신 차.", "과 함께 마신 차."))}));
    let p = preview(&mut call, tea);
    assert_eq!((p["same"].as_bool(), p["blocks"].clone(), p["diff"]["title"].is_null()), (Some(false), json!([]), true), "{p}");
    let parts: Vec<(String, String)> = p["diff"]["pieces"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|x| x["parts"].as_array().unwrap().clone())
        .map(|x| (x["k"].as_str().unwrap().to_owned(), x["t"].as_str().unwrap().to_owned()))
        .collect();
    assert!(parts.iter().any(|(k, t)| k == "ins" && t.contains("함께")), "{p}");
    assert!(parts.iter().any(|(k, t)| k == "ins" && t.contains("덧붙인 문단.")), "{p}");
    assert!(parts.iter().any(|(k, t)| k == "cx" && t.contains("가람 님")), "바뀌지 않은 글은 곁에 보인다 {p}");
    assert!(!parts.iter().any(|(_, t)| t.contains("127.0.0.1")), "달라진 곳도 나갈 글끼리 견준다 {p}");
    let r = resends(&mut call, "");
    assert_eq!((r[0]["changed"].as_bool(), r[0]["skipped"].as_bool(), r[0]["blocks"].clone()), (Some(true), Some(false), json!([])), "{r}");

    // 이번에는 안 보냄: 봇은 못 하고, 주인이 누르면 또 고칠 때까지 목록에서 빠진다(그 노트만 물으면 skipped 로 보인다)
    let skip = json!({"item": tea, "version": p["item"]["version"], "actor": "user"});
    let (st, out) = call("POST", "/libretto/skip", Some(with_actor(&skip, "mybot")), &bot);
    assert_eq!((st, out["error"].as_str()), (403, Some("token_scope")), "{out}");
    let (st, row) = call("POST", "/libretto/skip", Some(skip.clone()), &owner);
    assert_eq!((st, row["skip_version"].clone(), row["state"].as_str()), (200, p["item"]["version"].clone(), Some("done")), "{row}");
    assert_eq!(resends(&mut call, ""), json!([]));
    let one = resends(&mut call, &format!("?item={tea}"));
    assert_eq!((one[0]["skipped"].as_bool(), one[0]["changed"].as_bool()), (Some(true), Some(true)), "{one}");
    assert_eq!(preview(&mut call, tea)["skipped"], true);
    assert_eq!(fake.for_doc(&format!("engram-{tea}")).len(), 1, "안 보냄은 아무것도 보내지 않는다");
    for (body, code) in [
        (json!({"item": tea, "version": 999, "actor": "user"}), "version_conflict"),
        (json!({"item": retry, "version": 1, "actor": "user"}), "not_sent"),
        (json!({"item": task, "version": 1, "actor": "user"}), "not_found"),
    ] {
        let (st, out) = call("POST", "/libretto/skip", Some(body), &owner);
        assert_eq!(out["error"].as_str(), Some(code), "{st} {out}");
    }
    // 또 고치면 다시 나온다
    let old = core.call(&format!("select to_jsonb(body) from core.items where id = {tea}")).as_str().unwrap().to_owned();
    edit(json!({"body": format!("{old}하나 더.\n")}));
    assert_eq!(resends(&mut call, "")[0]["item_id"].as_i64(), Some(tea));

    // 고친 글 보내기: 같은 doc, 다음 rev, 새 id. 리베레토에서 고친 것이 있으면 덮지 않고 곁에 둔다(held)
    fake.answer(200, r#"{"state":"held","url":"https://example.com/admin/x"}"#);
    let p = preview(&mut call, tea);
    let (st, row) = send(&mut call, &p, &owner);
    assert_eq!(
        (st, row["state"].as_str(), row["answer"].as_str(), row["rev"].as_i64()),
        (200, Some("done"), Some("held"), Some(2)),
        "{row}"
    );
    let g = fake.for_doc(&format!("engram-{tea}"));
    assert_eq!((g.len(), g[1].body["id"].clone(), g[1].body["data"]["rev"].clone()), (2, json!(format!("engram-{tea}-2")), json!(2)));
    assert_eq!((g[1].body["type"].as_str(), &g[1].body["data"]["body"]), (Some("draft.put.v1"), &p["body"]));
    assert_eq!(resends(&mut call, ""), json!([]));
    // 또 똑같으면 막는다. 리베레토 글 목록에서 그 글(마지막 rev)을 버렸으면 같은 글도 간다
    let p = preview(&mut call, tea);
    assert!(p["blocks"].as_array().unwrap().contains(&json!("already_sent")), "{p}");
    let dropped = |rev: i64| {
        let list =
            json!({"from": "2026-12-21", "to": "2026-12-27", "posts": [{"doc": format!("engram-{tea}"), "rev": rev, "state": "dropped"}]});
        db.scalar(&format!(
            "insert into core.link_reads (module, kind, answer, read_at) values ('libretto', 'posts.read.v1', {}::jsonb, now()) \
             on conflict (module, kind) do update set answer = excluded.answer, read_at = excluded.read_at returning 1",
            lit_str(&list.to_string())
        ))
        .unwrap();
    };
    dropped(1);
    assert!(preview(&mut call, tea)["blocks"].as_array().unwrap().contains(&json!("already_sent")), "옛 rev 를 버린 것은 아니다");
    dropped(2);
    let p = preview(&mut call, tea);
    assert_eq!((p["same"].as_bool(), p["blocks"].clone()), (Some(false), json!([])), "{p}");
    let (st, row) = send(&mut call, &p, &owner);
    assert_eq!((st, row["state"].as_str(), row["rev"].as_i64()), (200, Some("done"), Some(3)), "{row}");

    // 잠시 끊김(503): 켜진 동안 같은 id 로 다시 보낸다
    fake.answer(503, r#"{"error":"store_down","field":"","detail":"잠시"}"#);
    fake.answer(200, r#"{"state":"held"}"#);
    let p = preview(&mut call, retry);
    let (st, row) = send(&mut call, &p, &owner);
    assert_eq!(
        (st, row["state"].as_str(), row["error"].as_str(), row["tries"].as_i64()),
        (200, Some("retry"), Some("store_down"), Some(1)),
        "{row}"
    );
    let sends = |call: &mut Call<'_>, id: i64| {
        let (st, out) = call("GET", &format!("/libretto/sends?item={id}"), None, &owner);
        assert_eq!(st, 200, "{out}");
        out[0].clone()
    };
    let row = poll(40, Duration::from_millis(500), || sends(&mut call, retry), |r| r["state"] == "done");
    assert_eq!((row["answer"].as_str(), row["tries"].as_i64()), (Some("held"), Some(2)), "{row}");
    let tries = fake.for_doc(&format!("engram-{retry}"));
    assert_eq!(tries.len(), 2);
    assert_eq!(tries[0].body["id"], tries[1].body["id"], "다시 보낼 때도 같은 id");

    // 끄면 멈추고, 다시 켜도 저절로 나가지 않는다. 주인이 다시 누르면 같은 글이 간다
    fake.answer(503, r#"{"error":"store_down"}"#);
    let p = preview(&mut call, paused);
    let (st, row) = send(&mut call, &p, &owner);
    assert_eq!((st, row["state"].as_str()), (200, Some("retry")), "{row}");
    let sid = row["id"].as_i64().unwrap();
    let (st, _) = call("POST", "/libretto/switch", Some(json!({"on": false, "actor": "user"})), &owner);
    assert_eq!(st, 200);
    assert_eq!(sends(&mut call, paused)["state"], "off");
    let (st, _) = call("POST", "/libretto/switch", Some(json!({"on": true, "actor": "user"})), &owner);
    assert_eq!(st, 200);
    std::thread::sleep(Duration::from_secs(8));
    assert_eq!(sends(&mut call, paused)["state"], "off", "다시 켜도 저절로 나가지 않는다");
    assert_eq!(fake.for_doc(&format!("engram-{paused}")).len(), 1);
    let (st, one) = call("GET", &format!("/libretto/send?id={sid}"), None, &owner);
    assert_eq!((st, one["body"].as_str()), (200, Some("끄면 멈춘다")), "{one}");
    fake.answer(200, r#"{"state":"same"}"#);
    let (st, row) = call("POST", "/libretto/again", Some(json!({"id": sid, "actor": "mybot"})), &bot);
    assert_eq!((st, row["error"].as_str()), (403, Some("token_scope")), "{row}");
    let (st, row) = call("POST", "/libretto/again", Some(json!({"id": sid, "actor": "user"})), &owner);
    assert_eq!((st, row["state"].as_str(), row["answer"].as_str()), (200, Some("done"), Some("same")), "{row}");

    // 거절(401)은 멈춘다. 상태에 보이고, 취소하면 다시 보낼 수 있다(rev 가 하나 커진다)
    fake.answer(401, r#"{"error":"bad_token","field":"","detail":"토큰이 다름"}"#);
    let p = preview(&mut call, refused);
    let (st, row) = send(&mut call, &p, &owner);
    assert_eq!(
        (st, row["state"].as_str(), row["error"].as_str(), row["status"].as_i64()),
        (200, Some("stopped"), Some("bad_token"), Some(401)),
        "{row}"
    );
    let sid = row["id"].as_i64().unwrap();
    let (st, x) = call("GET", "/libretto", None, &owner);
    assert_eq!((st, x["counts"]["stopped"].as_i64(), x["last_error"]["error"].as_str()), (200, Some(1), Some("bad_token")), "{x}");
    let p = preview(&mut call, refused);
    assert!(p["blocks"].as_array().unwrap().contains(&json!("send_open")), "{p}");
    let (st, open) = call("GET", "/libretto/sends?open=1", None, &owner);
    assert_eq!((st, open.as_array().map(Vec::len)), (200, Some(1)), "끝나지 않은 것은 멈춘 하나뿐 {open}");
    assert_eq!(open[0]["id"].as_i64(), Some(sid), "{open}");
    let (st, row) = call("POST", "/libretto/cancel", Some(json!({"id": sid, "actor": "user"})), &owner);
    assert_eq!((st, row["state"].as_str()), (200, Some("cancelled")), "{row}");
    let p = preview(&mut call, refused);
    let (st, row) = send(&mut call, &p, &owner);
    assert_eq!((st, row["state"].as_str(), row["rev"].as_i64()), (200, Some("done"), Some(2)), "{row}");
    assert_eq!(fake.for_doc(&format!("engram-{refused}")).last().unwrap().body["id"], format!("engram-{refused}-2"));

    // 리베레토 쪽이 꺼짐(404 connection_off)도 멈춘다
    fake.answer(404, r#"{"error":"connection_off","field":"","detail":""}"#);
    let p = preview(&mut call, lib_off);
    let (st, row) = send(&mut call, &p, &owner);
    assert_eq!((st, row["state"].as_str(), row["error"].as_str()), (200, Some("stopped"), Some("connection_off")), "{row}");

    // 기다림을 다 쓰면 gave_up 으로 멈춘다(열 번째 실패)
    fake.answer(503, r#"{"error":"store_down"}"#);
    let p = preview(&mut call, gave_up);
    let (st, row) = send(&mut call, &p, &owner);
    assert_eq!((st, row["state"].as_str()), (200, Some("retry")), "{row}");
    db.scalar(&format!("update core.link_sends set tries = 9, next_at = now() where id = {} returning 1", row["id"])).unwrap();
    fake.answer(503, r#"{"error":"store_down"}"#);
    let row = poll(40, Duration::from_millis(500), || sends(&mut call, gave_up), |r| r["state"] == "stopped");
    assert_eq!((row["error"].as_str(), row["tries"].as_i64()), (Some("gave_up"), Some(10)), "{row}");

    // 토큰은 답과 로그 어디에도 없다
    for out in &seen {
        assert!(!out.to_string().contains(TOKEN), "{out}");
    }
    let log = std::fs::read_to_string(&log_path).unwrap();
    assert!(!log.contains(TOKEN));
    assert!(log.contains("리베레토 보내기"), "실패한 보내기는 까닭 코드만 남긴다 {log}");
}

#[test]
fn without_settings_nothing_is_sent_and_the_module_can_be_left_out() {
    let db = TestDb::migrated("libretto_off");
    let tmp = Tmp::new("libretto_off");
    let host = base().primary_host().to_owned();
    let base_over =
        vec![("engram_actors", strs(&["mybot", "user"])), ("owner_actor", s("user")), ("engram_require_token", toml::Value::Boolean(true))];
    let conf = common::conf(&tmp, "engram.toml", &base_over);
    let api = start_api(&conf, &db.name, &[("ENGRAM_SELF_HOST", host.as_str())], None);
    let owner = make(&db, 1, "user", &["read", "owner"]);
    let (st, x) = api.call("GET", "/libretto", None, &[("Authorization", &owner)]);
    assert_eq!((st, x["ready"].as_bool(), x["token"].as_bool(), x["site"].is_null()), (200, Some(false), Some(false), true), "{x}");
    let (st, out) = api.call(
        "POST",
        "/libretto/send",
        Some(&json!({"item": 1, "version": 1, "print": "x", "actor": "user"})),
        &[("Authorization", &owner)],
    );
    assert_eq!((st, out["error"].as_str()), (409, Some("link_not_ready")), "{out}");

    // http 는 이 맥 안만, 사용자 정보가 든 주소는 받지 않는다
    for url in
        ["http://example.com/api/link/", "https://user@example.com/api/link/", "https://example.com/api/link", "https://example.com/a/?x=1"]
    {
        let mut lib = toml::Table::new();
        lib.insert("url".into(), s(url));
        let mut over = base_over.clone();
        over.push(("libretto", toml::Value::Table(lib)));
        let conf = common::conf(&tmp, "bad.toml", &over);
        let api = start_api(&conf, &db.name, &[("ENGRAM_SELF_HOST", host.as_str())], None);
        let (st, x) = api.call("GET", "/libretto", None, &[("Authorization", &owner)]);
        assert_eq!((st, x["site"].is_null()), (200, true), "{url} {x}");
    }

    // 설정에서 모듈을 빼면 길이 없다
    let mut t = toml::Table::new();
    t.insert("enabled".into(), strs(&["rondo"]));
    let mut over = base_over.clone();
    over.push(("modules", toml::Value::Table(t)));
    let conf = common::conf(&tmp, "nolib.toml", &over);
    let api = start_api(&conf, &db.name, &[("ENGRAM_SELF_HOST", host.as_str())], None);
    let (st, out) = api.call("GET", "/libretto", None, &[("Authorization", &owner)]);
    assert_eq!((st, out["error"].as_str()), (404, Some("no_route")), "{out}");
}

/// 리베레토의 글 목록 읽기(posts.read.v1, 마이그레이션 121). 연결이 열렸을 때만 묻고, 못 읽으면 마지막 목록을 둔다.
#[test]
fn posts_are_read_only_while_on_and_a_failed_read_keeps_the_last_list() {
    let db = TestDb::migrated("libretto_posts");
    let tmp = Tmp::new("libretto_posts");
    let fake = Fake::start();
    let token_file = tmp.join("libretto-token");
    std::fs::write(&token_file, format!("{TOKEN}\n")).unwrap();
    let mut lib = toml::Table::new();
    lib.insert("url".into(), s(&format!("http://127.0.0.1:{}/api/link/", fake.port)));
    lib.insert("token_file".into(), s(&token_file.to_string_lossy()));
    let conf = common::conf(
        &tmp,
        "engram.toml",
        &[
            ("engram_actors", strs(&["mybot", "user"])),
            ("owner_actor", s("user")),
            ("engram_require_token", toml::Value::Boolean(true)),
            ("libretto", toml::Value::Table(lib)),
        ],
    );
    let host = base().primary_host().to_owned();
    let log_path = tmp.join("api.log");
    let log = std::fs::File::create(&log_path).unwrap();
    let api = start_api(&conf, &db.name, &[("ENGRAM_SELF_HOST", host.as_str()), ("ENGRAM_LINK_EVERY", "1")], Some(&log));
    let owner = make(&db, 1, "user", &["read", "owner"]);
    let bot = make(&db, 2, "mybot", &["read", "write"]);
    let mut seen: Vec<Value> = Vec::new();
    let mut call = |method: &str, path: &str, body: Option<Value>, auth: &str| {
        let (st, out) = api.call(method, path, body.as_ref(), &[("Authorization", auth)]);
        seen.push(out.clone());
        (st, out)
    };
    let core = Core::new(&db);
    let tea =
        core.capture(&json!([{"kind": "note", "title": "보이차 노트", "body": "차 이야기"}]), "p1")["items"][0]["id"].as_i64().unwrap();

    // 주인만 읽는다. 닫혀 있으면 묻지 않는다(fresh=1 이어도)
    let (st, out) = call("GET", "/libretto/posts", None, &bot);
    assert_eq!((st, out["error"].as_str()), (403, Some("token_scope")), "{out}");
    let (st, out) = call("GET", "/libretto/posts?fresh=1", None, &owner);
    assert_eq!((st, out["read_at"].is_null(), out["answer"].is_null(), out["count"].as_i64()), (200, true, true, Some(0)), "{out}");
    let (st, out) = call("GET", "/libretto/posts?item=x", None, &owner);
    assert_eq!(st, 400, "{out}");
    std::thread::sleep(Duration::from_secs(3));
    assert!(fake.reads().is_empty(), "닫힌 동안은 묻지 않는다");

    // 켜면 뒤에서 도는 고리가 묻는다. 한 노트를 보내 두어 목록에 그 doc 이 있다
    let doc = format!("engram-{tea}");
    let site = format!("http://127.0.0.1:{}", fake.port);
    let list = json!({"from": "2026-12-21", "to": "2026-12-27", "posts": [
        {"doc": doc, "rev": 1, "state": "draft", "title": "보이차 노트", "page": null, "admin": format!("{site}/admin/drafts/7/"),
         "published": null, "edited": "2026-12-27T13:18:00+09:00", "held": false, "blanks": ["한 줄 설명"], "opens": null},
        {"doc": "engram-999", "rev": 2, "state": "editing", "title": "다른 노트", "page": format!("{site}/b/"), "admin": null,
         "published": "2026-12-20T10:00:00+09:00", "edited": "2026-12-26T10:00:00+09:00", "held": true, "blanks": [], "opens": 7},
        {"doc": null, "state": "published", "title": "", "page": format!("{site}/a/"), "published": "2026-12-25T09:00:00+09:00",
         "edited": null, "opens": 43, "extra": "모르는 칸은 읽지 않는다"}
    ]});
    fake.list(200, &list.to_string());
    let (st, _) = call("POST", "/libretto/switch", Some(json!({"on": true, "actor": "user"})), &owner);
    assert_eq!(st, 200);
    let got = poll(40, Duration::from_millis(250), || call("GET", "/libretto/posts", None, &owner).1, |v| !v["read_at"].is_null());
    let reads = fake.reads();
    assert_eq!(reads.len(), 1, "한 시간에 한 번만 묻는다");
    assert_eq!((reads[0].path.as_str(), reads[0].auth.as_str()), ("/api/link/", &*format!("Bearer {TOKEN}")));
    assert!(reads[0].body.is_null(), "묻는 쪽은 몸이 없다");
    assert_eq!((got["count"].as_i64(), got["held"].as_i64(), got["error"].is_null()), (Some(3), Some(1), true), "{got}");
    let posts = got["answer"]["posts"].as_array().unwrap();
    assert_eq!(got["answer"]["from"], "2026-12-21");
    // 고른 모양: 모든 칸이 있고, 이 맥 안(http) 받는 쪽의 주소는 링크로 두지 않는다
    assert_eq!(
        posts[2],
        json!({"doc": null, "rev": null, "state": "published", "title": "", "page": null, "admin": null,
        "published": "2026-12-25T09:00:00+09:00", "edited": null, "held": false, "blanks": [], "opens": 43})
    );
    assert!(posts.iter().all(|p| p["page"].is_null() && p["admin"].is_null()), "{got}");
    let (st, x) = call("GET", "/libretto", None, &owner);
    let head = &x["reads"]["posts.read.v1"];
    assert_eq!((st, head["count"].as_i64(), head["answer"].is_null(), head["error"].is_null()), (200, Some(3), true, true), "{x}");

    // 노트 하나에서 보낸 글만(노트 칸)
    let (_, p) = call("GET", &format!("/libretto/preview?id={tea}"), None, &owner);
    let press = json!({"item": tea, "version": p["item"]["version"], "print": p["print"], "actor": "user"});
    // 받으면 바로 다시 묻는다(1분을 기다리지 않는다): 노트로 돌아왔을 때 그 글의 새 상태가 보인다
    db.scalar("update core.link_reads set tried_at = now() - interval '2 seconds' returning 1").unwrap();
    let mut after = list.clone();
    after["posts"][0]["held"] = json!(true);
    fake.list(200, &after.to_string());
    let (st, row) = call("POST", "/libretto/send", Some(press), &owner);
    assert_eq!((st, row["state"].as_str()), (200, Some("done")), "{row}");
    let (st, one) = call("GET", &format!("/libretto/posts?item={tea}"), None, &owner);
    let mine = one["answer"]["posts"].as_array().unwrap();
    assert_eq!((st, mine.len(), mine[0]["doc"].as_str()), (200, 1, Some(doc.as_str())), "{one}");
    assert_eq!((fake.reads().len(), mine[0]["held"].as_bool()), (2, Some(true)), "{one}");
    assert_eq!(one["count"].as_i64(), Some(3), "머리의 수는 목록 전체");
    let got = call("GET", "/libretto/posts", None, &owner).1;

    // 화면을 열 때(fresh=1)는 1분 안에 다시 묻지 않는다
    let (st, _) = call("GET", "/libretto/posts?fresh=1", None, &owner);
    assert_eq!((st, fake.reads().len()), (200, 2));

    // 못 읽으면 실패만 적고 마지막 목록을 둔다: 배포 전(503 HTML), 틀린 답(모르는 상태), 리베레토 쪽 꺼짐, 너무 큰 답
    let wrong = json!({"from": "2026-12-21", "to": "2026-12-27", "posts": [{"doc": null, "state": "gone", "title": "x"}]}).to_string();
    let huge = format!(r#"{{"from":"2026-12-21","to":"2026-12-27","posts":[],"pad":"{}"}}"#, "x".repeat(1024 * 1024));
    let fails: [(u16, &str, &str); 4] = [
        (503, "<html><body>준비 중</body></html>", "status_503"),
        (200, &wrong, "bad_data"),
        (404, r#"{"error":"connection_off","field":"","detail":"토큰 없음"}"#, "connection_off"),
        (200, &huge, "too_large"),
    ];
    for (i, (status, body, code)) in fails.iter().enumerate() {
        db.scalar("update core.link_reads set tried_at = now() - interval '2 minutes' returning 1").unwrap();
        fake.list(*status, body);
        let (st, _) = call("GET", "/libretto/posts?fresh=1", None, &owner);
        assert_eq!(st, 200);
        let out = poll(20, Duration::from_millis(250), || call("GET", "/libretto/posts", None, &owner).1, |v| v["reading"] == false);
        assert_eq!(fake.reads().len(), i + 3, "{code}");
        assert_eq!((out["error"].as_str(), out["count"].as_i64()), (Some(*code), Some(3)), "{code} {out}");
        assert_eq!(out["read_at"], got["read_at"], "마지막으로 다 읽은 때는 그대로 {out}");
        assert_eq!(out["answer"], got["answer"], "마지막 목록을 둔다");
    }

    // 다시 다 읽으면 바뀌고 실패가 지워진다
    db.scalar("update core.link_reads set tried_at = now() - interval '2 minutes' returning 1").unwrap();
    fake.list(200, r#"{"from":"2026-12-27","to":"2026-12-27","posts":[]}"#);
    let (st, _) = call("GET", "/libretto/posts?fresh=1", None, &owner);
    let out = poll(20, Duration::from_millis(250), || call("GET", "/libretto/posts", None, &owner).1, |v| v["count"] == 0);
    assert_eq!((st, out["error"].is_null(), out["answer"]["posts"].as_array().map(Vec::len)), (200, true, Some(0)), "{out}");

    // 끄면 묻지 않는다(화면을 열어도, 한 시간이 지나도). 읽어 둔 것은 남는다
    let (st, _) = call("POST", "/libretto/switch", Some(json!({"on": false, "actor": "user"})), &owner);
    assert_eq!(st, 200);
    db.scalar("update core.link_reads set tried_at = now() - interval '2 hours' returning 1").unwrap();
    let n = fake.reads().len();
    let (st, out) = call("GET", "/libretto/posts?fresh=1", None, &owner);
    std::thread::sleep(Duration::from_secs(3));
    assert_eq!((st, fake.reads().len(), out["answer"]["to"].as_str()), (200, n, Some("2026-12-27")), "{out}");

    // 토큰은 답과 로그 어디에도 없다. 실패는 까닭 코드만 남는다
    for out in &seen {
        assert!(!out.to_string().contains(TOKEN), "{out}");
    }
    let log = std::fs::read_to_string(&log_path).unwrap();
    assert!(!log.contains(TOKEN));
    assert!(log.contains("리베레토 글 목록 못 읽음 503 status_503"), "{log}");
}
