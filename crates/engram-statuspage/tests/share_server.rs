//! 공유 링크 공개 쪽(`engram-share`)과 그 DB 역할(`engram/share-role.sql`). 시험 DB `rt_share_srv_*` 만 쓴다.
//! S: 서버를 띄워 글·그림·모양·없는 링크·끝난 링크·끊은 링크와 응답 머리글을 본다. 서버는 시험 DB 에 앱 계정으로 붙는다.
//! R: 역할 스크립트를 시험 DB 에 돌려, 그 역할이 두 함수만 부르고 표와 다른 스키마에는 못 닿는지 `set role` 로 본다.
//!    확장이 public 에 둔 함수와 앱 계정이 share 에 새로 만든 함수도 못 부른다.
//!    역할은 클러스터 전체라 이름을 `rt_share_<번호>` 로 짓고 끝나면 지운다. 로그인은 하지 않는다(접속 규칙이 기계마다 달라서).

mod common;

use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;

use engram_testkit::db::{TestDb, admin, base};
use engram_testkit::http;
use engram_testkit::proc::{Proc, cargo_bin, free_port, wait_port};
use engram_testkit::{Tmp, unique};
use sha2::{Digest, Sha256};

const TOKEN: &str = "abcdefghijklmnopqrstuvwxyzABCDEFGHIJ0123-_x";
const OTHER: &str = "ZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZ";
const PNG: &str = "89504e470d0a1a0a0000000d49484452";

fn sha(t: &str) -> String {
    Sha256::digest(t.as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
}

/// 그림 하나가 든 노트를 넣고 `token` 으로 공유한다. `(노트 id, 공유 id)`.
fn shared_note(db: &TestDb, token: &str, title: &str, days: &str) -> (i64, i64) {
    let (h, ep) = (base().primary_host().to_owned(), base().epoch());
    let img: serde_json::Value =
        serde_json::from_str(&db.scalar(&format!("select core.image_add('{h}', {ep}, 'user', 'image/png', '{PNG}')")).unwrap()).unwrap();
    let body = format!("첫 줄 ![그림](/img/{}) [[다른 노트]] [파일](/file/3)\\n\\n| 가 | 나 |\\n|---|---|\\n| 1 | 2 |", img["id"]);
    let items = format!("[{{\"kind\": \"note\", \"title\": \"{title}\", \"body\": \"{body}\"}}]");
    let cap: serde_json::Value = serde_json::from_str(
        &db.scalar(&format!("select core.capture('{h}', {ep}, 'user', '{}', 'user', '원문', '{items}'::jsonb, null)", unique())).unwrap(),
    )
    .unwrap();
    let note = cap["items"][0]["id"].as_i64().unwrap();
    let made: serde_json::Value =
        serde_json::from_str(&db.scalar(&format!("select share.create('{h}', {ep}, 'user', {note}, '{}', {days})", sha(token))).unwrap())
            .unwrap();
    (note, made["id"].as_i64().unwrap())
}

fn start(tmp: &Tmp, db: &TestDb) -> (Proc, u16) {
    let port = free_port();
    let pw = base().db().get("password_file").and_then(toml::Value::as_str).unwrap().to_owned();
    let cfg = base().write(
        &tmp.join("engram.toml"),
        &[
            ("share_url", toml::Value::String(format!("http://127.0.0.1:{port}"))),
            ("share.user", toml::Value::String(base().db_user().to_owned())),
            ("share.password_file", toml::Value::String(pw)),
        ],
    );
    let mut cmd = Command::new(cargo_bin("engram-statuspage", "engram-share"));
    cmd.args(["--config", &cfg.to_string_lossy(), "--db", &db.name]).stdout(Stdio::null()).stderr(Stdio::null());
    let mut p = Proc::spawn(&mut cmd);
    wait_port(&mut p, port, Duration::from_secs(10));
    (p, port)
}

fn get(port: u16, path: &str) -> http::Resp {
    http::request(port, "GET", path, None, &[])
}

#[test]
fn share_server_serves_only_live_shares() {
    let db = TestDb::migrated("share_srv");
    let tmp = Tmp::new("share_srv");
    let (_note, id) = shared_note(&db, TOKEN, "공유 <노트>", "7");
    let (_p, port) = start(&tmp, &db);

    // ── 글
    let r = get(port, &format!("/s/{TOKEN}"));
    let html = r.text();
    assert_eq!(r.status, 200, "{html}");
    assert!(html.contains("<h1>공유 &lt;노트&gt;</h1>") && html.contains("까지 열리는 링크예요"), "{html}");
    assert!(html.contains(&format!("<img src=\"/s/{TOKEN}/img/1\" alt=\"그림\"")), "{html}");
    assert!(html.contains("다른 노트") && html.contains("파일") && html.contains("<table>"), "{html}");
    // 이 서버 안 주소 링크는 모양 파일 하나뿐이다(첨부·다른 노트 링크는 글자만)
    assert_eq!(html.matches("href=\"/").count(), 1, "{html}");
    assert!(html.contains("href=\"/s/-/share.css\""), "{html}");
    for (k, v) in [
        ("Content-Type", "text/html; charset=utf-8"),
        ("X-Robots-Tag", "noindex, nofollow, noarchive"),
        ("Referrer-Policy", "no-referrer"),
        ("Cache-Control", "no-store"),
        ("X-Content-Type-Options", "nosniff"),
        ("X-Frame-Options", "DENY"),
    ] {
        assert_eq!(r.header(k), Some(v), "{k}");
    }
    let csp = r.header("Content-Security-Policy").unwrap_or("");
    assert!(csp.starts_with("default-src 'none'") && csp.contains("img-src 'self'") && !csp.contains("script"), "{csp}");
    // Funnel 이 /s 를 떼고 넘겨도 같은 글
    assert_eq!(get(port, &format!("/{TOKEN}")).status, 200);

    // ── 그림과 모양
    let img = get(port, &format!("/s/{TOKEN}/img/1"));
    let hex: String = img.body.iter().map(|b| format!("{b:02x}")).collect();
    assert_eq!((img.status, img.header("Content-Type"), hex.as_str()), (200, Some("image/png"), PNG));
    assert_eq!(get(port, &format!("/s/{TOKEN}/img/2")).status, 404);
    let css = get(port, "/s/-/share.css");
    assert_eq!((css.status, css.header("Content-Type")), (200, Some("text/css; charset=utf-8")));

    // ── 없는 링크·다른 경로·다른 방법
    let missing = get(port, &format!("/s/{OTHER}"));
    assert_eq!(missing.status, 404);
    assert!(missing.text().contains("없는 링크예요") && missing.header("X-Robots-Tag").is_some());
    for p in ["/", "/s/", "/api/items", "/item/1", "/img/1", "/file/1", "/s/../api/health"] {
        assert_eq!(get(port, p).status, 404, "{p}");
    }
    // 본문이 커도 답을 끝까지 읽는다(서버가 본문을 읽고 버린 뒤 닫는다. 안 읽고 닫으면 RST 로 답이 사라질 수 있다)
    let post = http::request(port, "POST", &format!("/s/{TOKEN}"), Some(&[b'x'; 32 * 1024]), &[]);
    assert_eq!((post.status, post.header("Allow")), (405, Some("GET, HEAD")));
    assert_eq!(http::request(port, "HEAD", &format!("/s/{TOKEN}"), None, &[]).status, 200);

    // ── 끝난 링크는 같은 404
    db.scalar(&format!(
        "update share.links set created_at = now() - interval '9 days', expires_at = now() - interval '1 day' where id = {id}"
    ))
    .unwrap();
    assert_eq!(get(port, &format!("/s/{TOKEN}")).status, 404);
    assert_eq!(get(port, &format!("/s/{TOKEN}/img/1")).status, 404);
    db.scalar(&format!("update share.links set expires_at = null where id = {id}")).unwrap();
    assert_eq!(get(port, &format!("/s/{TOKEN}")).status, 200);

    // ── 끊으면 바로 404
    let (h, ep) = (base().primary_host().to_owned(), base().epoch());
    db.scalar(&format!("select share.revoke('{h}', {ep}, 'user', {id})")).unwrap();
    assert_eq!(get(port, &format!("/s/{TOKEN}")).status, 404);
    assert_eq!(get(port, &format!("/s/{TOKEN}/img/1")).status, 404);
}

/// 역할을 지운다. 시험 DB 를 먼저 지운 뒤(권한이 그 DB 에만 있다) 부른다.
struct Role(String);

impl Drop for Role {
    fn drop(&mut self) {
        let _ = admin("postgres", &format!("drop role if exists {}", self.0));
    }
}

fn role_script(db: &TestDb, role: &str) {
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../engram/share-role.sql");
    let out = Command::new(base().pg_bin().join("psql"))
        .args(["-X", "-At", "-v", "ON_ERROR_STOP=1", "-d", &db.name, "-v", &format!("role={role}"), "-v", "pw=", "-f"])
        .arg(&script)
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
}

#[test]
fn share_role_reaches_only_two_functions() {
    let role = Role(format!("rt_share_{}", unique()));
    let db = TestDb::migrated("share_role");
    shared_note(&db, TOKEN, "역할 시험", "null");
    role_script(&db, &role.0);
    role_script(&db, &role.0); // 다시 돌려도 된다
    // 관리자 연결에서 그 역할로 바꿔 돌린다. 답의 첫 줄은 `SET` 이다
    let as_role = |sql: &str| admin(&db.name, &format!("set role {}; {sql}", role.0)).map(|o| o.lines().last().unwrap_or("").to_owned());

    let seen = as_role(&format!("select share.view('{}') ->> 'title'", sha(TOKEN))).unwrap();
    assert_eq!(seen, "역할 시험");
    assert_eq!(as_role(&format!("select share.image('{}', 1) ->> 'mime'", sha(TOKEN))).unwrap(), "image/png");
    assert_eq!(as_role(&format!("select share.view('{}') is null", sha(OTHER))).unwrap(), "t");
    for sql in [
        "select count(*) from share.links".to_owned(),
        "select count(*) from share.images".to_owned(),
        "select share.list(null)".to_owned(),
        "select share.revoke('h', 1, 'user', 1)".to_owned(),
        format!("select share.create('h', 1, 'user', 1, '{}', 7)", sha(OTHER)),
        "select count(*) from core.items".to_owned(),
        "select core.image_get(1)".to_owned(),
        "select count(*) from auth.tokens".to_owned(),
        "select count(*) from public.schema_migrations".to_owned(),
        "create table public.x (a int)".to_owned(),
        // 확장(vector, pgroonga)이 public 에 둔 함수
        "select public.pgroonga_command('status')".to_owned(),
        "select public.vector_dims('[1]'::public.vector)".to_owned(),
    ] {
        let got = as_role(&sql);
        assert!(got.as_ref().is_err_and(|e| e.contains("permission denied")), "{sql}: {got:?}");
    }
    let flags = admin(
        &db.name,
        &format!(
            "select rolsuper::text || rolcreatedb::text || rolcreaterole::text || rolcanlogin::text || rolconnlimit from pg_roles where rolname = '{}'",
            role.0
        ),
    )
    .unwrap();
    assert_eq!(flags, "falsefalsefalsetrue8");
    // 앱 계정(표의 주인)은 그대로 모든 함수를 부른다
    assert_eq!(db.scalar("select jsonb_array_length(share.list(null))").unwrap(), "1");
    assert_eq!(db.scalar("select public.vector_dims('[1,2]'::public.vector)").unwrap(), "2");
    // 앱 계정이 share 에 새로 만든 함수도 그 역할은 못 부른다
    db.scalar("create function share.rt_new() returns int language sql as 'select 1'").unwrap();
    let got = as_role("select share.rt_new()");
    assert!(got.as_ref().is_err_and(|e| e.contains("permission denied")), "{got:?}");
    drop(db);
}

/// 1×1 PNG.
const DOT: &str = "89504e470d0a1a0a0000000d49484452000000010000000108060000001f15c4890000000d49444154789c6360f8cfc0f01f00050001ff89993d1d0000000049454e44ae426082";

/// `SHARE_SHOTS=<폴더>` 면 그 순간의 화면을 png 로 남긴다(PR 에 붙이는 캡처).
fn shot(p: &mut engram_testkit::browser::Page<'_>, name: &str) {
    let Ok(dir) = std::env::var("SHARE_SHOTS") else { return };
    use base64::Engine;
    let v = p.call("Page.captureScreenshot", serde_json::json!({"format": "png", "captureBeyondViewport": true}));
    let png = base64::engine::general_purpose::STANDARD.decode(v["data"].as_str().unwrap()).unwrap();
    std::fs::write(format!("{dir}/{name}.png"), png).unwrap();
}

const PAGE_LOOK: &str = r#"(() => {
  const q = s => document.querySelector(s), all = s => [...document.querySelectorAll(s)], r = e => e.getBoundingClientRect();
  const rows = es => new Set(es.map(e => Math.round(r(e).top))).size;
  const cover = q('.cover img'), td = q('.md table td');
  return {wide: document.documentElement.scrollWidth <= innerWidth,
    inside: all('.cover img, h1, .lead, .md *').filter(e => r(e).width > 0).every(e => r(e).left >= -0.5 && r(e).right <= innerWidth + 0.5),
    cover: cover.complete && cover.naturalWidth > 0 && r(cover).bottom <= r(q('h1')).top && r(cover).width >= innerWidth * 0.5,
    lead: r(q('.lead')).top >= r(q('h1')).bottom && r(q('.lead')).bottom <= r(q('.md')).top,
    lanes: rows(all('.bx-lane')), gallery_img: r(q('.bx-gallery li img')).width > 50,
    thead: getComputedStyle(q('.md thead')).display, tds: rows(all('.md table tr:nth-child(1) td')),
    label: getComputedStyle(td, '::before').content, until: getComputedStyle(q('.until')).display};
})()"#;

/// 공유 화면(진짜 engram-share 가 그린 것)을 브라우저로 연다. 커버와 한 줄 소개, 보드와 카드로 보는 표,
/// 좁은 화면에서 줄마다 카드가 되는 표, 인쇄 모양을 1280·390 에서 잰다.
#[test]
fn share_page_shows_cover_lead_table_views_and_print() {
    use engram_testkit::browser::{Answer, Asserts, Reply, Req, View};
    use serde_json::json;
    let db = TestDb::migrated("share_look");
    let tmp = Tmp::new("share_look");
    let (h, ep) = (base().primary_host().to_owned(), base().epoch());
    let img: serde_json::Value =
        serde_json::from_str(&db.scalar(&format!("select core.image_add('{h}', {ep}, 'user', 'image/png', '{DOT}')")).unwrap()).unwrap();
    let pic = format!("![표지](/img/{})", img["id"]);
    let body = format!(
        "{pic}\n\n> 올해 메뉴를 한 장에 모았어요\n\n> [!board] 상태\n> | 할 일 | 상태 |\n> |---|---|\n> | 견적서 보내기 | 할 일 |\n> | 시안 확인 | 진행 |\n> | 킥오프 | 완료 |\n\n\
         > [!gallery]\n> | 사진 | 이름 | 값 |\n> |---|---|---|\n> | {pic} | 라떼 | 5,000 |\n> |  | 아메리카노 | 4,500 |\n\n\
         | 이름 | 참석 | 한마디 |\n|---|---|---|\n| 홍길동 | 참석 | 조금 늦을 수 있어요. 길게 쓰면 이 칸 안에서 줄이 바뀌어요 |\n| 이두리 | 불참 |  |"
    );
    let items = json!([{"kind": "note", "title": "공유 모양", "body": body}]).to_string();
    let cap: serde_json::Value = serde_json::from_str(
        &db.scalar(&format!("select core.capture('{h}', {ep}, 'user', '{}', 'user', '원문', '{items}'::jsonb, null)", unique())).unwrap(),
    )
    .unwrap();
    db.scalar(&format!("select share.create('{h}', {ep}, 'user', {}, '{}', 7)", cap["items"][0]["id"], sha(TOKEN))).unwrap();
    let (_p, port) = start(&tmp, &db);

    let mut c = engram_testkit::Checks::new("share_server.rs");
    let mut b = common::browser();
    for (view, at, phone) in [(View::new(1280, 800), "1280", false), (View::new(390, 760).phone(), "390", true)] {
        // 브라우저의 요청을 그대로 진짜 서버에 넘긴다(글, 모양, 그림)
        let mut p = b.page(view, |r: &Req| {
            let got = get(port, r.pathname());
            let kind = got.header("Content-Type").unwrap_or("text/plain").to_owned();
            Answer::Reply(Reply::bytes(got.status, &kind, got.body))
        });
        p.goto(&format!("http://engram.test/s/{TOKEN}"));
        p.wait_for("document.querySelector('.cover img')?.complete === true && !!document.querySelector('.bx-gallery li img')?.complete");
        let got = p.eval(PAGE_LOOK);
        let mut a = Asserts::default();
        a.eq(got["wide"].clone(), json!(true), "가로로 넘치지 않는다");
        a.eq(got["inside"].clone(), json!(true), "모든 것이 화면 안");
        a.eq(got["cover"].clone(), json!(true), "맨 위 그림은 제목 위 커버");
        a.eq(got["lead"].clone(), json!(true), "한 줄 인용은 제목 아래 소개");
        a.eq(got["lanes"].clone(), json!(if phone { 2 } else { 1 }), "보드 줄기는 넓으면 나란히");
        a.eq(got["gallery_img"].clone(), json!(true), "카드로 보는 표의 그림 칸은 카드 표지");
        a.eq(got["thead"].clone(), json!(if phone { "none" } else { "table-header-group" }), "좁으면 표 머리를 숨긴다");
        a.eq(got["tds"].clone(), json!(if phone { 3 } else { 1 }), "좁으면 칸이 위아래로 쌓여 줄마다 카드");
        a.eq(got["label"].clone(), json!(if phone { "\"이름\"" } else { "none" }), "좁으면 칸마다 머리 이름");
        a.eq(got["until"].clone(), json!("block"), "화면에는 기간 안내가 보인다");
        a.check(&mut c, format!("{at}: 공유 화면"));
        shot(&mut p, &format!("sharepage-{at}"));
        p.call("Emulation.setEmulatedMedia", json!({"media": "print"}));
        let mut a = Asserts::default();
        a.eq(p.eval("getComputedStyle(document.querySelector('.until')).display"), json!("none"), "인쇄에는 기간 안내가 없다");
        a.eq(
            p.eval("getComputedStyle(document.querySelector('.bx-lane')).breakInside"),
            json!("avoid"),
            "인쇄에서 줄기가 쪽 사이에서 잘리지 않는다",
        );
        a.check(&mut c, format!("{at}: 인쇄 모양"));
    }
}
