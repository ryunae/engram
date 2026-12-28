//! 권한 표. API 의 모든 (메서드, 길)이 토큰 범위마다 어떤 답(통과·401·403)을 내는지 한 표에 둔다.
//! 길 목록은 경로표 소스(`src/routes/*.rs`)와 `http.rs` 가 바로 받는 길에서 뽑는다. 표에 없는 길이 생기거나
//! 표의 길이 사라지면 실패한다. 새 길을 만들면 여기 한 줄을 더하고 범위마다 기대를 정한다.
//!
//! 표는 지금 동작을 적는다. 권한을 바꾸면 이 표도 같이 바꿔야 시험이 지난다(바꾼 것이 PR 에 드러나게).
#![cfg(all(feature = "manuscript", feature = "work", feature = "agent", feature = "ledger", feature = "rondo", feature = "libretto"))]

mod common;

use std::collections::BTreeSet;
use std::path::Path;

use common::{s, start_api, strs};
use engram_testkit::db::{TestDb, base};
use engram_testkit::{Tmp, json};
use sha2::{Digest, Sha256};

/// 열: 토큰 없음, read, write(read+write), owner(주인 이름표), remote, rondo. 글자: `P` 통과(401·403 이 아님), `1` 401, `3` 403.
/// rondo 열의 두 길(`/brief`, `/memories`)은 연결이 닫혀 있으면 404 connection_off 라 `P` 다. 열고 닫은 답은 `rondo_api` 시험이 본다.
const COLS: [&str; 6] = ["없음", "read", "write", "owner", "remote", "rondo"];

/// 바깥 문(remote)에도 열린 읽기.
const OPEN: &str = "PPPPP3";
/// 보통 읽기. 토큰이 없어도 된다(운영은 쓰기만 토큰 강제).
const READ: &str = "PPPP33";
/// 론도 토큰도 지나가는 읽기(시작 안내, 기억 목록). 시작 안내는 바깥 문에도 열려 있다.
const RONDO_OPEN: &str = "PPPPPP";
const RONDO_READ: &str = "PPPP3P";
/// 주인 범위가 있어야 하는 읽기(공유 목록, 장부, 연결 상태).
const OWNER_READ: &str = "133P33";
/// 보통 쓰기(write, 또는 write 가 품는 work).
const WRITE: &str = "13PP33";
/// 주인만 쓰기. 길의 범위(owner·장부)로 막든 처리기의 이름표 비교(`App::owner`)로 막든 답은 같다.
const OWNER_WRITE: &str = "133P33";

const TABLE: &[(&str, &str, &str)] = &[
    // http.rs 가 바로 받는 읽기
    ("GET", "/health", OPEN),
    ("GET", "/find", OPEN),
    ("GET", "/brief", RONDO_OPEN),
    // 코어 읽기
    ("GET", "/item", OPEN),
    ("GET", "/item/versions", READ),
    ("GET", "/item/version", READ),
    ("GET", "/item/version/compare", READ),
    ("GET", "/items", READ),
    ("GET", "/today", READ),
    ("GET", "/day", READ),
    ("GET", "/period", READ),
    ("GET", "/agenda", OPEN),
    ("GET", "/todos", OPEN),
    ("GET", "/projects", READ),
    ("GET", "/project", READ),
    ("GET", "/days", READ),
    ("GET", "/triage", READ),
    ("GET", "/proposals", READ),
    ("GET", "/proposal", READ),
    ("GET", "/sets", READ),
    ("GET", "/set", READ),
    ("GET", "/stars", READ),
    ("GET", "/star", READ),
    ("GET", "/stars/merge", READ),
    ("GET", "/memories", RONDO_READ),
    ("GET", "/resolve", READ),
    ("GET", "/links", READ),
    ("GET", "/names", READ),
    ("GET", "/unlinked", READ),
    ("GET", "/dangling", READ),
    ("GET", "/section_refs", READ),
    ("GET", "/highlights", READ),
    ("GET", "/journal", READ),
    ("GET", "/changes", READ),
    ("GET", "/activity", READ),
    ("GET", "/trend", READ),
    ("GET", "/progress", READ),
    ("GET", "/types", READ),
    ("GET", "/type/items", READ),
    ("GET", "/daily", READ),
    ("GET", "/routines", READ),
    ("GET", "/drift", READ),
    ("GET", "/board", READ),
    ("GET", "/tags", READ),
    ("GET", "/note_tree", READ),
    ("GET", "/prefs", READ),
    ("GET", "/recent", READ),
    ("GET", "/image", READ),
    ("GET", "/file", READ),
    ("GET", "/rejects", READ),
    ("GET", "/timings", READ),
    ("GET", "/brief/reads", READ),
    ("GET", "/shares", OWNER_READ),
    ("GET", "/band", OWNER_READ),
    ("GET", "/shares/rows", OWNER_READ),
    // 코어 쓰기
    ("POST", "/capture", WRITE),
    ("POST", "/remember", WRITE),
    ("POST", "/project", WRITE),
    ("POST", "/daily", WRITE),
    ("POST", "/routine", WRITE),
    ("POST", "/alias", WRITE),
    ("POST", "/alias/remove", WRITE),
    ("POST", "/tags", OWNER_WRITE),
    ("POST", "/tags/undo", OWNER_WRITE),
    ("POST", "/prefs", OWNER_WRITE),
    ("POST", "/recent", OWNER_WRITE),
    ("POST", "/type/view", WRITE),
    ("POST", "/type/body", WRITE),
    ("POST", "/image", WRITE),
    ("POST", "/image/sweep", OWNER_WRITE),
    ("POST", "/file", WRITE),
    ("POST", "/file/sweep", OWNER_WRITE),
    ("POST", "/link", WRITE),
    ("POST", "/link/remove", WRITE),
    ("POST", "/parent", WRITE),
    ("POST", "/board/spots", WRITE),
    ("POST", "/board/spots/patch", WRITE),
    ("POST", "/purge", OWNER_WRITE),
    ("POST", "/purge-item", OWNER_WRITE),
    ("POST", "/clear-history", OWNER_WRITE),
    ("POST", "/purge-switch", OWNER_WRITE),
    ("POST", "/share", OWNER_WRITE),
    ("POST", "/share/refresh", OWNER_WRITE),
    ("POST", "/share/auto", OWNER_WRITE),
    ("POST", "/share/revoke", OWNER_WRITE),
    ("POST", "/share/form", OWNER_WRITE),
    ("POST", "/share/accept", OWNER_WRITE),
    ("POST", "/share/discard", OWNER_WRITE),
    ("POST", "/share/close", OWNER_WRITE),
    ("POST", "/share/comments", OWNER_WRITE),
    ("POST", "/proposals", WRITE),
    ("POST", "/proposals/accept", OWNER_WRITE),
    ("POST", "/proposals/reject", OWNER_WRITE),
    ("POST", "/proposals/later", OWNER_WRITE),
    ("POST", "/sets/revert", WRITE),
    ("POST", "/sets/note", WRITE),
    ("POST", "/stars/split", OWNER_WRITE),
    ("POST", "/stars/skip", OWNER_WRITE),
    ("POST", "/stars/fix", OWNER_WRITE),
    ("POST", "/stars/rename", OWNER_WRITE),
    ("POST", "/stars/merge", OWNER_WRITE),
    ("PUT", "/item", WRITE),
    ("PUT", "/type", WRITE),
    // 작업판
    ("GET", "/work", READ),
    ("GET", "/work/start", READ),
    ("GET", "/work/now", READ),
    ("GET", "/work/overview", READ),
    ("GET", "/work/board", READ),
    ("GET", "/work/unsaid", READ),
    ("POST", "/work/add", WRITE),
    ("POST", "/work/touch", WRITE),
    ("POST", "/work/claim", WRITE),
    ("POST", "/work/post", WRITE),
    ("POST", "/work/done", WRITE),
    ("POST", "/work/release", WRITE),
    // 원고
    ("GET", "/ms/children", READ),
    ("GET", "/ms/scene", READ),
    ("GET", "/ms/words", READ),
    ("GET", "/ms/tree", READ),
    ("GET", "/ms/books", READ),
    ("GET", "/ms/daily", READ),
    ("GET", "/ms/library", READ),
    ("GET", "/ms/find", READ),
    ("GET", "/ms/find-exact", READ),
    ("GET", "/ms/context", READ),
    ("GET", "/ms/snapshots", READ),
    ("GET", "/ms/snapshot", READ),
    ("GET", "/ms/snapshot/compare", READ),
    ("GET", "/ms/proposals", READ),
    ("GET", "/ms/proposal", READ),
    ("GET", "/ms/findings", READ),
    ("GET", "/ms/spots", READ),
    ("POST", "/ms/init", WRITE),
    ("POST", "/ms/add", WRITE),
    ("POST", "/ms/move", WRITE),
    ("POST", "/ms/renumber", WRITE),
    ("POST", "/ms/snapshot", WRITE),
    ("POST", "/ms/snapshot/rename", WRITE),
    ("POST", "/ms/snapshot/restore", WRITE),
    ("POST", "/ms/proposal", WRITE),
    ("POST", "/ms/proposal/accept", WRITE),
    ("POST", "/ms/proposal/reject", WRITE),
    ("POST", "/ms/findings", WRITE),
    ("POST", "/ms/finding/set", WRITE),
    ("POST", "/ms/check", WRITE),
    ("POST", "/ms/spots", WRITE),
    ("POST", "/ms/shelve", WRITE),
    ("POST", "/ms/purge", OWNER_WRITE),
    ("POST", "/ms/purge-trash", OWNER_WRITE),
    ("POST", "/ms/replace", WRITE),
    ("POST", "/ms/replace/undo", WRITE),
    // AI 담당
    ("GET", "/agent/assign", READ),
    ("GET", "/agent/models", READ),
    ("GET", "/agent/runs", READ),
    ("GET", "/agent/spend", READ),
    ("GET", "/agent/reports", READ),
    ("GET", "/agent/jobs", READ),
    ("POST", "/agent/assign", OWNER_WRITE),
    ("POST", "/agent/report/read", OWNER_WRITE),
    ("POST", "/agent/job", OWNER_WRITE),
    // 장부. 장부 전용 범위(ledger·ledger_inbox·ledger_owner)의 열은 `ledger_api` 시험이 본다
    ("GET", "/ledger/txns", OWNER_READ),
    ("GET", "/ledger/txn", OWNER_READ),
    ("GET", "/ledger/find", OWNER_READ),
    ("GET", "/ledger/accounts", OWNER_READ),
    ("GET", "/ledger/entities", OWNER_READ),
    ("GET", "/ledger/periods", OWNER_READ),
    ("GET", "/ledger/lock-check", OWNER_READ),
    ("GET", "/ledger/trial", OWNER_READ),
    ("GET", "/ledger/pnl", OWNER_READ),
    ("GET", "/ledger/pnl/by", OWNER_READ),
    ("GET", "/ledger/vat", OWNER_READ),
    ("GET", "/ledger/integrity", OWNER_READ),
    ("GET", "/ledger/balances", OWNER_READ),
    ("GET", "/ledger/review-groups", OWNER_READ),
    ("GET", "/ledger/rules", OWNER_READ),
    ("GET", "/ledger/inbox", OWNER_READ),
    ("POST", "/ledger/draft", OWNER_WRITE),
    ("POST", "/ledger/draft/edit", OWNER_WRITE),
    ("POST", "/ledger/draft/discard", OWNER_WRITE),
    ("POST", "/ledger/receipt", OWNER_WRITE),
    ("POST", "/ledger/inbox", OWNER_WRITE),
    ("POST", "/ledger/post", OWNER_WRITE),
    ("POST", "/ledger/void", OWNER_WRITE),
    ("POST", "/ledger/review", OWNER_WRITE),
    ("POST", "/ledger/receipt/drop", OWNER_WRITE),
    ("POST", "/ledger/account", OWNER_WRITE),
    ("POST", "/ledger/entity", OWNER_WRITE),
    ("POST", "/ledger/balance", OWNER_WRITE),
    ("POST", "/ledger/lock", OWNER_WRITE),
    ("POST", "/ledger/unlock", OWNER_WRITE),
    ("POST", "/ledger/migrate", OWNER_WRITE),
    ("POST", "/ledger/redo", OWNER_WRITE),
    ("POST", "/ledger/opening", OWNER_WRITE),
    ("POST", "/ledger/reclass", OWNER_WRITE),
    ("POST", "/ledger/rule", OWNER_WRITE),
    ("POST", "/ledger/inbox/accept", OWNER_WRITE),
    ("POST", "/ledger/inbox/skip", OWNER_WRITE),
    ("POST", "/ledger/instrument", OWNER_WRITE),
    ("POST", "/ledger/inbox/auto", OWNER_WRITE),
    ("POST", "/ledger/inbox/undo", OWNER_WRITE),
    ("POST", "/ledger/category-map", OWNER_WRITE),
    // 론도 연결. 상태와 여닫기는 주인만
    ("GET", "/rondo", OWNER_READ),
    ("GET", "/rondo/memories", OWNER_READ),
    ("GET", "/rondo/board", OWNER_READ),
    ("GET", "/rondo/lines", OWNER_READ),
    ("POST", "/rondo/switch", OWNER_WRITE),
    // 리베레토로 보내기. 상태, 확인 글, 보낸 목록, 읽어 온 글 목록까지 주인만(나갈 글을 봇이 미리 보지 못하게)
    ("GET", "/libretto", OWNER_READ),
    ("GET", "/libretto/posts", OWNER_READ),
    ("GET", "/libretto/preview", OWNER_READ),
    ("GET", "/libretto/resends", OWNER_READ),
    ("GET", "/libretto/send", OWNER_READ),
    ("GET", "/libretto/sends", OWNER_READ),
    ("POST", "/libretto/again", OWNER_WRITE),
    ("POST", "/libretto/cancel", OWNER_WRITE),
    ("POST", "/libretto/send", OWNER_WRITE),
    ("POST", "/libretto/skip", OWNER_WRITE),
    ("POST", "/libretto/switch", OWNER_WRITE),
];

/// 경로표 소스에서 (메서드, 길)을 뽑는다. `pub fn posts|puts|reads` 안의 `"/길" =>` 줄과 `http.rs` 의 `line.path == "/길"`(모두 GET).
/// ponytail: 소스 글자를 읽는다. 경로표가 선언형 표가 되면 그 표를 바로 읽는다.
fn router() -> BTreeSet<(String, String)> {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut out = BTreeSet::new();
    let quoted = |line: &str, after: &str| -> Option<String> {
        let rest = &line[line.find(after)? + after.len()..];
        Some(rest[..rest.find('"')?].to_owned())
    };
    for entry in std::fs::read_dir(src.join("routes")).unwrap() {
        let text = std::fs::read_to_string(entry.unwrap().path()).unwrap();
        let mut method = None;
        for line in text.lines() {
            let t = line.trim_start();
            if t.starts_with("#[cfg(test)]") {
                break;
            }
            for (head, m) in [("pub fn posts", "POST"), ("pub fn puts", "PUT"), ("pub fn reads", "GET")] {
                if t.starts_with(head) {
                    method = Some(m);
                }
            }
            if let (Some(m), Some(p)) = (method, t.starts_with("\"/").then(|| quoted(t, "\"")).flatten())
                && t.contains("=>")
            {
                out.insert((m.to_owned(), p));
            }
        }
    }
    let http = std::fs::read_to_string(src.join("http.rs")).unwrap();
    for line in http.lines() {
        if let Some(p) = quoted(line, "line.path == \"") {
            out.insert(("GET".to_owned(), p));
        }
    }
    out
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn make(db: &TestDb, n: u8, actor: &str, scopes: &[&str]) -> String {
    let raw = format!("egt_{}", hex(&[n; 32]));
    let sha = hex(&Sha256::digest(raw.as_bytes()));
    let arr = scopes.iter().map(|x| format!("'{x}'")).collect::<Vec<_>>().join(",");
    db.scalar(&format!("select auth.token_new('{actor}', array[{arr}]::text[], 30, '시험', '{sha}', 'user')")).unwrap();
    raw
}

#[test]
fn table_lists_every_route() {
    let ours: BTreeSet<(String, String)> = TABLE.iter().map(|(m, p, _)| ((*m).to_owned(), (*p).to_owned())).collect();
    assert_eq!(ours.len(), TABLE.len(), "표에 같은 길이 두 번 있다");
    let routes = router();
    assert!(routes.len() > 100, "경로표를 못 읽었다: {}", routes.len());
    let missing: Vec<_> = routes.difference(&ours).collect();
    let stale: Vec<_> = ours.difference(&routes).collect();
    assert!(missing.is_empty(), "권한 표에 없는 길(auth_table.rs 의 TABLE 에 기대를 적는다): {missing:?}");
    assert!(stale.is_empty(), "경로표에 없는 길이 권한 표에 있다: {stale:?}");
}

#[test]
fn every_route_answers_as_the_table_says() {
    let db = TestDb::migrated("auth_table");
    let tmp = Tmp::new("auth_table");
    // 운영처럼 토큰 없는 쓰기를 막는다
    let conf = common::conf(
        &tmp,
        "engram.toml",
        &[("engram_actors", strs(&["mybot", "user"])), ("owner_actor", s("user")), ("engram_require_token", toml::Value::Boolean(true))],
    );
    let host = base().primary_host().to_owned();
    let api = start_api(&conf, &db.name, &[("ENGRAM_SELF_HOST", host.as_str())], None);
    let tokens = [
        None,
        Some(make(&db, 1, "mybot", &["read"])),
        Some(make(&db, 2, "mybot", &["read", "write"])),
        Some(make(&db, 3, "user", &["read", "owner"])),
        Some(make(&db, 4, "mybot", &["remote"])),
        Some(make(&db, 5, "mybot", &["rondo"])),
    ];
    let mut wrong = Vec::new();
    for (method, path, want) in TABLE {
        assert_eq!(want.len(), COLS.len(), "{method} {path}");
        for ((col, token), want) in COLS.iter().zip(&tokens).zip(want.chars()) {
            let auth = token.as_ref().map(|t| format!("Bearer {t}"));
            let headers: Vec<(&str, &str)> = auth.iter().map(|a| ("Authorization", a.as_str())).collect();
            // 토큰 없는 쓰기는 본문 이름표로 온다. 토큰이 있으면 서버가 토큰의 이름표를 넣는다
            let body = match (*method, token) {
                ("GET", _) => None,
                (_, None) => Some(json!({"actor": "mybot"})),
                (_, Some(_)) => Some(json!({})),
            };
            let (st, out) = api.call(method, path, body.as_ref(), &headers);
            assert!(!(st == 404 && out["error"] == "no_route"), "{method} {path} 가 경로표에 없다");
            let got = match st {
                401 => '1',
                403 => '3',
                _ => 'P',
            };
            if got != want {
                wrong.push(format!("{method} {path} [{col}] 표 {want} 실제 {got} {st} {out}"));
            }
        }
    }
    assert!(wrong.is_empty(), "표와 다른 답 {}개:\n{}", wrong.len(), wrong.join("\n"));
}
