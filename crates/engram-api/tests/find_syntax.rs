//! 검색어 안 거르기(마이그레이션 113): `tag:` `area:` `kind:` `before:` `after:` `-낱말`.
//! `/find` 와 화면 검색이 쓰는 `/items?kind=all&q=` 가 같은 문법을 읽고, 바깥 문(remote)의 가리기는 그대로다.

mod common;

use std::time::Duration;

use common::{form, ids, s, start_api, strs};
use engram_testkit::db::{TestDb, base};
use engram_testkit::fake::{Fake, Reply};
use engram_testkit::{Tmp, Value, json};
use sha2::{Digest, Sha256};

fn make(db: &TestDb, n: u8, scope: &str) -> String {
    let hex = |b: &[u8]| b.iter().map(|x| format!("{x:02x}")).collect::<String>();
    let raw = format!("egt_{}", hex(&[n; 32]));
    let sha = hex(&Sha256::digest(raw.as_bytes()));
    db.scalar(&format!("select auth.token_new('mybot', array['{scope}']::text[], 30, '시험', '{sha}', 'user')")).unwrap();
    format!("Bearer {raw}")
}

#[test]
fn query_filters_narrow_find_and_items() {
    let db = TestDb::migrated("find_syntax");
    let tmp = Tmp::new("find_syntax");
    let actors = ("engram_actors", strs(&["mybot", "user"]));
    let conf = common::conf(&tmp, "engram.toml", &[actors.clone(), ("owner_actor", s("user"))]);
    let host = base().primary_host().to_owned();
    let api = start_api(&conf, &db.name, &[("ENGRAM_SELF_HOST", host.as_str())], None);
    let (remote, read) = (make(&db, 1, "remote"), make(&db, 2, "read"));
    let mut n = 0;
    let mut area = |name: &str| {
        n += 1;
        let (st, out) = api.post("/project", &json!({"actor": "mybot", "name": name, "source_key": format!("p{n}"), "subkind": "area"}));
        assert!(st == 200 || st == 201, "{out}");
        out["project"]["id"].as_i64().unwrap_or_else(|| out["id"].as_i64().unwrap())
    };
    let (home, shut) = (area("집안일"), area("가린 영역"));
    db.scalar(&format!(
        "select set_config('engram.owner', 'on', true); update core.items set tags = array['민감'] where id = {shut} returning 1"
    ))
    .unwrap();
    let mut m = 0;
    let mut leave = |text: &str, item: Value| {
        m += 1;
        let body = json!({"actor": "mybot", "source_key": format!("k{m}"), "said_by": "user", "text": text, "items": [item]});
        let (st, out) = api.post("/capture", &body);
        assert_eq!(st, 201, "{out}");
        ids(&out["items"])[0]
    };
    // 할 일과 일정은 원문으로, 노트는 제목·본문으로 찾는다. 모두 qxsyn 으로 나온다
    let t_work =
        leave("qxsyn 주간 회의 잡아 줘", json!({"kind": "task", "title": "qxsyn 주간 회의", "tags": ["업무"], "day": "2031-03-10"}));
    let t_home = leave(
        "qxsyn 장보기 qxorig",
        json!({"kind": "task", "title": "qxsyn 장보기", "tags": ["집"], "day": "2031-04-05", "areas": ["집안일"]}),
    );
    let party = leave("qxsyn 송년회", json!({"kind": "event", "title": "qxsyn 송년회", "day": "2031-03-31"}));
    let n_work = leave("말", json!({"kind": "note", "title": "qxsyn 회의록", "body": "월간 정리", "tags": ["업무", "회의"]}));
    let n_plain = leave("말", json!({"kind": "note", "title": "qxsyn 메모"}));
    let secret = leave("말", json!({"kind": "note", "title": "qxsyn 비밀", "tags": ["민감", "업무"]}));
    let mut all = vec![t_work, t_home, party, n_work, n_plain, secret];
    all.sort_unstable();
    let sorted = |mut v: Vec<i64>| {
        v.sort_unstable();
        v
    };

    let call = |auth: &str, path: &str, q: &str| api.call("GET", &format!("{path}{}", form(&[("q", q)])), None, &[("Authorization", auth)]);
    let find = |auth: &str, q: &str| {
        let (st, out) = call(auth, "/find?limit=50&", q);
        assert_eq!(st, 200, "{q} {out}");
        sorted(out["rows"].as_array().unwrap().iter().map(|r| r["item_id"].as_i64().unwrap()).collect())
    };
    let items = |q: &str| {
        let (st, out) = call(&read, "/items?kind=all&", q);
        assert_eq!(st, 200, "{q} {out}");
        sorted(ids(&out))
    };
    let both = |q: &str, want: &[i64]| {
        let want = sorted(want.to_vec());
        assert_eq!(find(&read, q), want, "/find {q}");
        assert_eq!(items(q), want, "/items {q}");
    };

    both("qxsyn", &all);
    // 태그는 모두 붙은 것, 종류는 그중 하나
    both("qxsyn tag:업무", &[t_work, n_work, secret]);
    both("tag:업무 qxsyn tag:회의", &[n_work]);
    both("qxsyn kind:task", &[t_work, t_home]);
    both("qxsyn kind:노트 kind:event", &[party, n_work, n_plain, secret]);
    // after 는 그날부터, before 는 그날 전까지. 날짜 없는 노트는 만든 날(오늘)이다
    both("qxsyn after:2031-03-10 before:2031-03-31", &[t_work]);
    both("qxsyn after:2031-03-31", &[t_home, party]);
    both("qxsyn before:2031-01-01", &[n_work, n_plain, secret]);
    both(&format!("qxsyn after:{} kind:note tag:회의", common::today_kst()), &[n_work]);
    // 빼기: 제목, 본문, 할 일의 원문
    both("qxsyn -회의", &[t_home, party, n_plain, secret]);
    both("qxsyn -월간 -QXORIG", &[t_work, party, n_plain, secret]);
    both("qxsyn area:집안일", &[t_home]);
    both(&format!("qxsyn area:{home} -장보기"), &[]);
    // 찾을 글 없이 거르기만
    both("tag:업무", &[t_work, n_work, secret]);
    both("kind:event", &[party]);
    both("area:집안일", &[t_home]);
    both("tag:업무 -회의", &[secret]);
    // 중첩 태그(노트 3-1): 윗가지로 거르면 아랫가지도 잡힌다. 글자가 앞에서 같기만 한 태그와 아랫가지 이름만으로는 안 잡힌다
    // (노트로 넣지 않는다. 아래 벡터 시험이 노트 수를 센다. 노트 목록의 태그 거르기는 engram-ops 의 tags 시험이 본다)
    let nest = leave("qxnest 파스타", json!({"kind": "task", "title": "qxnest 파스타", "tags": ["qx요리/메인/면"]}));
    let side = leave("qxnest 장보기", json!({"kind": "event", "title": "qxnest 장보기", "tags": ["qx요리"], "day": "2031-05-01"}));
    leave("qxnest 요리책", json!({"kind": "task", "title": "qxnest 요리책", "tags": ["qx요리책"]}));
    both("tag:qx요리", &[nest, side]);
    both("tag:qx요리/메인", &[nest]);
    both("tag:qx요리/메인/면 qxnest", &[nest]);
    both("tag:qx요리 tag:qx요리/메인", &[nest]);
    both("tag:메인", &[]);
    both("tag:qx요리/", &[]);
    // 첨부(PDF·그림)에서 뽑은 글로 잡힌 항목에도 같은 거르기가 걸린다(search.attached_hits 갈래). 빼기는 첨부 글도 본다
    let sha = "a".repeat(64);
    let img = db
        .scalar(&format!(
            "insert into core.images (sha256, mime, bytes, created_by) values ('{sha}', 'image/png', '\\x01', 'user') returning id"
        ))
        .unwrap();
    db.scalar(&format!("insert into search.file_texts (sha256, text, pages) values ('{sha}', 'qxattach 견적서', 1) returning 1")).unwrap();
    let mut pinned = |title: &str, tags: Value| {
        leave("말", json!({"kind": "note", "title": title, "body": format!("![견적](/img/{img})"), "tags": tags}))
    };
    let (a_tag, a_plain) = (pinned("붙임 하나", json!(["첨부표"])), pinned("붙임 둘", json!([])));
    both("qxattach", &[a_tag, a_plain]);
    both("qxattach tag:첨부표", &[a_tag]);
    both("qxattach kind:task", &[]);
    both("qxattach before:2031-01-01 -둘", &[a_tag]);
    both("붙임 -qxattach", &[]);
    // 따옴표 구절 안은 거르기가 아니다
    assert_ne!(find(&read, r#""tag:업무""#), [t_work, n_work, secret]);
    let (_, out) = call(&read, "/find?", "area:집안일 qxsyn");
    assert_eq!(out["area"]["id"].as_i64(), Some(home), "{out}");

    // 바깥 문: 같은 문법이고 가린 것은 그대로 가린다. 가린 태그나 가린 영역으로 거르지 못한다
    assert_eq!(find(&remote, "qxsyn tag:업무"), sorted(vec![t_work, n_work]));
    assert_eq!(find(&remote, "tag:업무"), sorted(vec![t_work, n_work]));
    assert_eq!(find(&remote, "tag:민감"), [0i64; 0]);
    assert_eq!(find(&remote, "qxsyn -회의"), sorted(vec![t_home, party, n_plain]));
    for (who, want) in [(&remote, (409, Some("unknown_area"))), (&read, (200, None))] {
        let (st, out) = call(who, "/find?", "qxsyn area:\"가린 영역\"");
        assert_eq!((st, out["error"].as_str()), want, "{out}");
    }

    // 잘못 쓴 값은 400, 없는 영역은 409
    for path in ["/find?", "/items?kind=all&"] {
        for q in ["qxsyn kind:project", "qxsyn before:어제", "after:2031-02-30"] {
            assert_eq!(call(&read, path, q).0, 400, "{path} {q}");
        }
        let (st, out) = call(&read, path, "qxsyn area:없는영역");
        assert_eq!((st, out["error"].as_str()), (409, Some("unknown_area")), "{out}");
    }
    // 화면의 종류 칩(only)과 같이 쓰면 둘 다 맞아야 한다
    let (st, out) = api.get(&format!("/items?kind=all&only=note&{}", form(&[("q", "qxsyn kind:task")])));
    assert_eq!((st, ids(&out)), (200, vec![]), "{out}");
    // 함수: 거르기가 null 이면 빈 글은 여전히 empty_query, 거르기가 있으면 고르기 전에 거른다
    assert!(db.scalar("select count(*) from search.find_items('', 20)").is_err());
    let n = db.scalar(r#"select count(*) from search.find_items('qxsyn', 1, '{}', null, '{"tags": ["회의"]}')"#).unwrap();
    assert_eq!(n, "1");
    drop(api);

    // 뜻으로 찾기(벡터)도 같은 거르기를 지난다. 모든 글이 질의와 같은 벡터라, 거르지 않으면 다 나온다
    let models = Fake::start(move |r| {
        if r.method == "GET" {
            return Some(Reply::json(200, &json!({"ok": true, "embed": true, "rerank": true})));
        }
        let texts = r.json()["texts"].as_array().unwrap().clone();
        let mut one = vec![0.0; 1024];
        one[0] = 1.0;
        Some(if r.path == "/embed" {
            Reply::json(200, &json!({"vectors": vec![one; texts.len()]}))
        } else {
            Reply::json(200, &json!({"scores": vec![1.0; texts.len()]}))
        })
    });
    let mconf = common::conf(
        &tmp,
        "models.toml",
        &[actors, ("owner_actor", s("user")), ("models", toml::Value::Boolean(true)), ("models_url", s(&models.url()))],
    );
    let api = start_api(&mconf, &db.name, &[("ENGRAM_SELF_HOST", host.as_str()), ("ENGRAM_MODELS", "1")], None);
    let filled = || db.scalar("select count(distinct item_id) from search.note_embeddings").unwrap();
    assert_eq!(common::poll(150, Duration::from_millis(200), filled, |n| n == "5"), "5");
    let near = |auth: &str, q: &str| {
        let (st, out) = api.call("GET", &format!("/find?limit=50&{}", form(&[("q", q)])), None, &[("Authorization", auth)]);
        assert_eq!(st, 200, "{q} {out}");
        let got: Vec<i64> = out["rows"].as_array().unwrap().iter().map(|r| r["item_id"].as_i64().unwrap()).collect();
        got
    };
    for id in [n_work, n_plain, secret] {
        assert!(near(&read, "qxnothing").contains(&id), "거르지 않으면 뜻으로 나온다");
    }
    assert_eq!(near(&read, "qxnothing tag:회의"), [n_work]);
    assert_eq!(sorted(near(&read, "qxnothing kind:note -월간 -붙임")), sorted(vec![n_plain, secret]));
    assert_eq!(near(&remote, "qxnothing kind:note -월간 -붙임"), [n_plain]);
}
