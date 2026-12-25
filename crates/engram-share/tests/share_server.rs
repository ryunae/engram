//! 공유 링크 공개 쪽(`engram-share`)과 그 DB 역할(`engram/share-role.sql`). 시험 DB `rt_share_srv_*` 만 쓴다.
//! S: 서버를 띄워 글·그림·모양·없는 링크·끝난 링크·끊은 링크와 응답 머리글을 본다. 서버는 시험 DB 에 앱 계정으로 붙는다.
//! F: 받는 링크. DB 함수(받기·표에 넣기·한도)와, 서버를 띄워 폼 화면·보내기·거절을 본다.
//! C: 읽는 링크 끝의 의견 칸. 켜기 전에는 못 넣고, 켜면 받는 링크와 같은 길·같은 한도로 받고, 닫으면 글만 남는다. 화면은 1280·390 에서 잰다.
//! R: 역할 스크립트를 시험 DB 에 돌려, 그 역할이 세 함수만 부르고 표와 다른 스키마에는 못 닿는지 `set role` 로 본다.
//!    확장이 public 에 둔 함수와 앱 계정이 share 에 새로 만든 함수도 못 부른다.
//!    역할은 클러스터 전체라 이름을 `rt_share_<번호>` 로 짓고 끝나면 지운다. 로그인은 하지 않는다(접속 규칙이 기계마다 달라서).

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
        serde_json::from_str(&db.scalar(&format!("select share.create('{h}', {ep}, 'user', {note}, '{token}', {days})")).unwrap()).unwrap();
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
    let mut cmd = Command::new(cargo_bin("engram-share", "engram-share"));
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
    assert!(html.contains("<h1>공유 &lt;노트&gt;</h1>"), "{html}");
    // 글 끝의 한 줄: 「12/17 06:40 고침 | 12/24까지 열림」. 고친 때는 사본이 뜬 노트 판이 저장된 때(DB 가 준다)
    let end = html.split_once("</article><p class=\"until end\">").map(|(_, t)| t.split_once("</p>").map_or("", |(l, _)| l)).unwrap_or("");
    assert!(end.contains(" 고침 | ") && end.ends_with("까지 열림") && end.contains(':'), "{end:?}: {html}");
    assert!(html.contains(&format!("<img src=\"/s/{TOKEN}/img/1\" alt=\"그림\"")), "{html}");
    assert!(html.contains("다른 노트") && html.contains("파일") && html.contains("<table>"), "{html}");
    // 이 서버 안 주소 링크는 모양 파일과 탭 아이콘 둘뿐이다(첨부·다른 노트 링크는 글자만)
    assert_eq!(html.matches("href=\"/").count(), 2, "{html}");
    assert!(html.contains("href=\"/s/-/share.css\"") && html.contains("<link rel=\"icon\" href=\"/s/-/icon.png\""), "{html}");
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
    // 탭 아이콘: 페이지가 가리키는 주소는 그림을 준다. 브라우저가 스스로 찾는 /favicon.ico 는 여전히 없다
    let icon = get(port, "/s/-/icon.png");
    assert_eq!((icon.status, icon.header("Content-Type"), icon.body.starts_with(b"\x89PNG")), (200, Some("image/png"), true));
    assert_eq!(get(port, "/favicon.ico").status, 404);

    // ── 없는 링크·다른 경로·다른 방법
    let missing = get(port, &format!("/s/{OTHER}"));
    assert_eq!(missing.status, 404);
    assert!(missing.text().contains("없는 링크예요") && missing.header("X-Robots-Tag").is_some());
    for p in ["/", "/s/", "/api/items", "/item/1", "/img/1", "/file/1", "/s/../api/health"] {
        assert_eq!(get(port, p).status, 404, "{p}");
    }
    // 본문이 커도 답을 끝까지 읽는다(서버가 본문을 읽고 버린 뒤 닫는다. 안 읽고 닫으면 RST 로 답이 사라질 수 있다)
    let del = http::request(port, "DELETE", &format!("/s/{TOKEN}"), Some(&[b'x'; 32 * 1024]), &[]);
    assert_eq!((del.status, del.header("Allow")), (405, Some("GET, HEAD, POST")));
    // 읽는 링크는 보내기를 받지 않는다. 없는 링크와 같은 404
    let post = http::request(port, "POST", &format!("/s/{TOKEN}"), Some(b"f0=x"), &[("Content-Type", "application/x-www-form-urlencoded")]);
    assert_eq!(post.status, 404, "{}", post.text());
    assert_eq!(db.scalar("select count(*) from share.rows").unwrap(), "0");
    assert_eq!(http::request(port, "HEAD", &format!("/s/{TOKEN}"), None, &[]).status, 200);
    // 열어 본 횟수: 글을 내준 요청 셋(GET 둘, HEAD 하나)만 센다. 그림·모양·없는 링크·POST 는 아니다
    assert_eq!(db.scalar(&format!("select views from share.links where id = {id}")).unwrap(), "3");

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

/// 끼운 노트(`![[노트 이름]]`)는 공유 사본에서 펴지 않는다. 다른 노트의 글이 바깥으로 나가지 않고 글자 그대로 보인다.
#[test]
fn share_copy_keeps_note_embeds_as_text() {
    let db = TestDb::migrated("share_emb");
    let tmp = Tmp::new("share_emb");
    let (h, ep) = (base().primary_host().to_owned(), base().epoch());
    let note = |title: &str, body: &str| -> i64 {
        let items = format!("[{{\"kind\": \"note\", \"title\": \"{title}\", \"body\": \"{body}\"}}]");
        let cap: serde_json::Value = serde_json::from_str(
            &db.scalar(&format!("select core.capture('{h}', {ep}, 'user', '{}', 'user', '원문', '{items}'::jsonb, null)", unique()))
                .unwrap(),
        )
        .unwrap();
        cap["items"][0]["id"].as_i64().unwrap()
    };
    note("끼울 노트", "새면 안 되는 글");
    let shared = note("공유한 노트", "앞 글\\n\\n![[끼울 노트]]\\n\\n뒤 글");
    db.scalar(&format!("select share.create('{h}', {ep}, 'user', {shared}, '{TOKEN}', 7)")).unwrap();
    let (_p, port) = start(&tmp, &db);
    let html = get(port, &format!("/s/{TOKEN}")).text();
    assert!(html.contains("<p>![[끼울 노트]]</p>") && html.contains("뒤 글"), "{html}");
    assert!(!html.contains("새면 안 되는 글") && !html.contains("class=\"emb\""), "{html}");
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
fn share_role_reaches_only_three_functions() {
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
    // 받는 링크에 한 줄 넣기는 된다. 받은 줄을 읽거나 표에 넣지는 못한다
    let (_n, _v, link) = form_note(&db, OTHER, "");
    assert_eq!(as_role(&format!("select share.submit('{}', '[\"홍길동\"]'::jsonb) ->> 'ok'", sha(OTHER))).unwrap(), "true");
    assert_eq!(as_role("select has_function_privilege('share.submit(text, jsonb)', 'execute')").unwrap(), "t");
    assert_eq!(db.scalar("select count(*) from share.rows").unwrap(), "1");
    for sql in [
        "select count(*) from share.links".to_owned(),
        "select count(*) from share.images".to_owned(),
        "select count(*) from share.rows".to_owned(),
        "select count(*) from share.forms".to_owned(),
        "insert into share.rows (link_id, vals) values (1, '[]')".to_owned(),
        format!("select share.accept('h', 1, 'user', {link}, null, 1)"),
        format!("select share.form_create('h', 1, 'user', 1, '{TOKEN}', 7, '[]'::jsonb)"),
        "select share.comment_open('h', 1, 'user', 1)".to_owned(),
        format!("select share.form_create_for_type('h', 1, 'user', 1, '{TOKEN}', 7, '독서')"),
        "select share.close('h', 1, 'user', 1)".to_owned(),
        "select share.list(null)".to_owned(),
        "select share.revoke('h', 1, 'user', 1)".to_owned(),
        format!("select share.create('h', 1, 'user', 1, '{OTHER}', 7)"),
        "select share.refresh('h', 1, 'user', 1)".to_owned(),
        "select share.snap(1, 1)".to_owned(),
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
    assert_eq!(db.scalar("select jsonb_array_length(share.list(null))").unwrap(), "2");
    // 그 역할이 글을 한 번 읽었다. 표는 못 고쳐도 share.view 가 열어 본 횟수를 올린다
    assert_eq!(db.scalar("select views from share.links where kind = 'read'").unwrap(), "1");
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
    label: getComputedStyle(td, '::before').content, until: getComputedStyle(q('.until')).display,
    end: r(q('.until')).top >= r(q('.md')).bottom, links: all('.md a').map(a => a.target + ' ' + a.textContent)};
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
         | 이름 | 참석 | 한마디 |\n|---|---|---|\n| 홍길동 | 참석 | 조금 늦을 수 있어요. 길게 쓰면 이 칸 안에서 줄이 바뀌어요 |\n| 이두리 | 불참 |  |\n\n\
         참고 https://www.example.com/docs/guides/2026/very/long/path/to/a/page/that/keeps/going?utm_source=share&id=1234567890 와 https://example.com/ 와 [이름 단 링크](https://example.com/a)"
    );
    let items = json!([{"kind": "note", "title": "공유 모양", "body": body}]).to_string();
    let cap: serde_json::Value = serde_json::from_str(
        &db.scalar(&format!("select core.capture('{h}', {ep}, 'user', '{}', 'user', '원문', '{items}'::jsonb, null)", unique())).unwrap(),
    )
    .unwrap();
    db.scalar(&format!("select share.create('{h}', {ep}, 'user', {}, '{}', 7)", cap["items"][0]["id"], TOKEN)).unwrap();
    let (_p, port) = start(&tmp, &db);

    let mut c = engram_testkit::Checks::new("share_server.rs");
    let mut b = engram_testkit::browser::Browser::launch();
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
        a.eq(got["end"].clone(), json!(true), "기간 안내는 글 끝에 있다");
        a.eq(
            got["links"].clone(),
            json!(["_blank example.com/docs/guides/2026/very/lon...", "_blank example.com", "_blank 이름 단 링크"]),
            "바깥 링크는 새 탭으로 열고 맨 주소는 짧게 보인다",
        );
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

/// 노트를 넣고 `token` 으로 받는 링크를 만든다. `(노트 id, 판, 링크 id)`.
fn form_note(db: &TestDb, token: &str, body: &str) -> (i64, i64, i64) {
    let (h, ep) = (base().primary_host().to_owned(), base().epoch());
    let items = serde_json::json!([{"kind": "note", "title": "참석 조사", "body": body}]).to_string().replace('\'', "''");
    let cap: serde_json::Value = serde_json::from_str(
        &db.scalar(&format!("select core.capture('{h}', {ep}, 'user', '{}', 'user', '원문', '{items}'::jsonb, null)", unique())).unwrap(),
    )
    .unwrap();
    let (note, ver) = (cap["items"][0]["id"].as_i64().unwrap(), cap["items"][0]["version"].as_i64().unwrap());
    let fields = r#"[{"name": "이름", "format": "text", "required": true},
                     {"name": "참석", "format": "select", "options": ["참석", "불참"]},
                     {"name": "인원", "format": "number"}, {"name": "날짜", "format": "date"}, {"name": "한마디", "format": "longtext"}]"#;
    let made: serde_json::Value = serde_json::from_str(
        &db.scalar(&format!("select share.form_create('{h}', {ep}, 'user', {note}, '{token}', 7, '{fields}'::jsonb)")).unwrap(),
    )
    .unwrap();
    (note, ver, made["id"].as_i64().unwrap())
}

fn submit(db: &TestDb, token: &str, vals: serde_json::Value) -> serde_json::Value {
    let out = db.scalar(&format!("select share.submit('{}', '{}'::jsonb)", sha(token), vals.to_string().replace('\'', "''"))).unwrap();
    if out.is_empty() { serde_json::Value::Null } else { serde_json::from_str(&out).unwrap() }
}

#[test]
fn form_rows_wait_until_the_owner_accepts() {
    let db = TestDb::migrated("share_form");
    let (h, ep) = (base().primary_host().to_owned(), base().epoch());
    let (note, ver, link) = form_note(
        &db,
        TOKEN,
        "앞글\n\n| 이름 | 참석 | 인원 | 날짜 | 한마디 |\n|---|---|---|---|---|\n| 김하나 | 참석 | 1 |  | 케이크 |\n\n뒷글",
    );
    let (_read_note, _) = shared_note(&db, OTHER, "읽는 링크", "7");

    // ── 보이는 것: 제목과 칸뿐. 본문(남이 넣은 줄이 든 표)은 없다
    let view: serde_json::Value = serde_json::from_str(&db.scalar(&format!("select share.view('{}')", sha(TOKEN))).unwrap()).unwrap();
    assert_eq!((view["kind"].as_str(), view["body"].as_str(), view["open"].as_bool()), (Some("form"), Some(""), Some(true)), "{view}");
    assert_eq!(view["fields"].as_array().unwrap().len(), 5);
    assert!(view.get("item_id").is_none() && view.get("id").is_none(), "{view}");

    // ── 넣기: 읽는 링크와 없는 링크는 null, 안 맞는 값은 bad
    assert!(submit(&db, OTHER, serde_json::json!(["a"])).is_null());
    assert!(submit(&db, &TOKEN.replace('a', "b"), serde_json::json!(["a"])).is_null());
    for bad in [
        serde_json::json!(["", "참석"]),                     // 꼭 받는 칸이 빔
        serde_json::json!(["홍", "모름"]),                   // 고르기에 없는 값
        serde_json::json!(["홍", "참석", "둘"]),             // 숫자가 아님
        serde_json::json!(["홍", "참석", "2", "12월 21일"]), // 날짜가 아님
        serde_json::json!(["홍", "참석", "2", "", "x", "칸이 넘침"]),
        serde_json::json!(["홍", 1]),
        serde_json::json!({"이름": "홍", "주소": "없는 칸"}),
        serde_json::json!({"이름": ["홍"]}),
        serde_json::json!(["가".repeat(501)]),
        serde_json::json!(["홍", "", "", "", "가".repeat(2001)]),
    ] {
        assert_eq!(submit(&db, TOKEN, bad.clone())["error"].as_str(), Some("bad"), "{bad}");
    }
    assert_eq!(db.scalar("select count(*) from share.rows").unwrap(), "0");
    let evil = "늦어요 | [[다른 노트]] @봇 ![그림](/img/1) <b> https://a.b/c\n둘째 줄 **굵게**";
    assert_eq!(submit(&db, TOKEN, serde_json::json!(["  홍길동\n", "참석", "2", "2026-12-21", evil]))["ok"].as_bool(), Some(true));
    assert_eq!(submit(&db, TOKEN, serde_json::json!(["이두리"]))["ok"].as_bool(), Some(true));
    // 받은 줄은 함에만 있다. 노트는 그대로다
    assert_eq!(db.scalar(&format!("select version from core.items where id = {note}")).unwrap(), ver.to_string());
    assert_eq!(db.scalar("select vals ->> 0 from share.rows order by id limit 1").unwrap(), "홍길동");
    let list: serde_json::Value = serde_json::from_str(&db.scalar(&format!("select share.list({note})")).unwrap()).unwrap();
    assert_eq!(
        (list[0]["kind"].as_str(), list[0]["received"].as_i64(), list[0]["pending"].as_i64()),
        (Some("form"), Some(2), Some(2)),
        "{list}"
    );

    // ── 표에 넣기: 판 번호가 다르면 아무것도 안 바뀐다
    let stale = db.scalar(&format!("select share.accept('{h}', {ep}, 'user', {link}, null, {})", ver + 5));
    assert!(stale.as_ref().is_err_and(|e| format!("{e:?}").contains("version_conflict")), "{stale:?}");
    assert_eq!(db.scalar("select count(*) from share.rows").unwrap(), "2");
    let first = db.scalar("select min(id) from share.rows").unwrap();
    let done: serde_json::Value = serde_json::from_str(
        &db.scalar(&format!("select share.accept('{h}', {ep}, 'user', {link}, array[{first}]::bigint[], {ver})")).unwrap(),
    )
    .unwrap();
    assert_eq!(done["accepted"].as_i64(), Some(1), "{done}");
    let body = db.scalar(&format!("select replace(body, E'\\n', '⏎') from core.items where id = {note}")).unwrap();
    let want = "| 김하나 | 참석 | 1 |  | 케이크 |⏎| 홍길동 | 참석 | 2 | 2026-12-21 | 늦어요 \\| \\[\\[다른 노트\\]\\] \\@봇 \\!\\[그림\\](/img/1) \\<b> https:\\//a.b/c 둘째 줄 \\*\\*굵게\\*\\* |⏎⏎뒷글";
    assert!(body.contains(want), "{body}");
    assert_eq!(db.scalar(&format!("select '바깥에서 받음' = any (tags) from core.items where id = {note}")).unwrap(), "t");
    // 바깥 글이 연결로 살아나지 않는다
    assert_eq!(db.scalar(&format!("select count(*) from core.links where from_id = {note}")).unwrap(), "0");
    assert_eq!(db.scalar(&format!("select cardinality(core.body_refs(body)) from core.items where id = {note}")).unwrap(), "0");
    assert_eq!(db.scalar("select count(*) from share.rows").unwrap(), "1");
    // 남은 줄 전부. 맞는 표가 없어졌으면 본문 끝에 새 표
    db.scalar(&format!("update core.items set body = '표 없는 글' where id = {note}")).unwrap();
    db.scalar(&format!("select share.accept('{h}', {ep}, 'user', {link}, null, {})", ver + 1)).unwrap();
    let body = db.scalar(&format!("select replace(body, E'\\n', '⏎') from core.items where id = {note}")).unwrap();
    assert!(
        body.ends_with("표 없는 글⏎⏎| 이름 | 참석 | 인원 | 날짜 | 한마디 |⏎| --- | --- | --- | --- | --- |⏎| 이두리 |  |  |  |  |"),
        "{body}"
    );
    let none = db.scalar(&format!("select share.accept('{h}', {ep}, 'user', {link}, null, {})", ver + 2));
    assert!(none.as_ref().is_err_and(|e| format!("{e:?}").contains("share_no_rows")), "{none:?}");

    // ── 한도: 링크 하나 분당 10줄, 받을 줄 수, 마감
    for i in 0..8 {
        assert_eq!(submit(&db, TOKEN, serde_json::json!([format!("사람{i}")]))["ok"].as_bool(), Some(true), "{i}");
    }
    db.scalar("insert into share.rows (link_id, vals) select link_id, '[\"x\"]' from share.forms, generate_series(1, 2)").unwrap();
    assert_eq!(submit(&db, TOKEN, serde_json::json!(["넘침"]))["error"].as_str(), Some("busy"));
    db.scalar("update share.rows set received_at = now() - interval '2 minutes'").unwrap();
    db.scalar("update share.forms set max_rows = received + 1").unwrap();
    assert_eq!(submit(&db, TOKEN, serde_json::json!(["마지막"]))["ok"].as_bool(), Some(true));
    assert_eq!(submit(&db, TOKEN, serde_json::json!(["넘침"]))["error"].as_str(), Some("full"));
    assert_eq!(db.scalar(&format!("select share.view('{}') ->> 'open'", sha(TOKEN))).unwrap(), "false");
    db.scalar("update share.forms set max_rows = 200; update share.links set closed_at = now() where kind = 'form'").unwrap();
    assert_eq!(submit(&db, TOKEN, serde_json::json!(["늦음"]))["error"].as_str(), Some("closed"));
    // 끊으면 받은 줄째 사라진다
    db.scalar(&format!("select share.revoke('{h}', {ep}, 'user', {link})")).unwrap();
    assert_eq!(db.scalar("select (select count(*) from share.rows) + (select count(*) from share.forms)").unwrap(), "0");
    assert!(submit(&db, TOKEN, serde_json::json!(["없음"])).is_null());
}

#[test]
fn share_server_takes_one_row_per_post() {
    let db = TestDb::migrated("share_post");
    let tmp = Tmp::new("share_post");
    let (note, ver, _link) = form_note(&db, TOKEN, "| 이름 |\n|---|\n| 남이 넣은 줄 |");
    let (_p, port) = start(&tmp, &db);
    let path = format!("/s/{TOKEN}");
    let form = [("Content-Type", "application/x-www-form-urlencoded; charset=UTF-8")];
    let send = |body: &[u8], extra: &[(&str, &str)]| {
        let h: Vec<(&str, &str)> = form.iter().chain(extra).copied().collect();
        http::request(port, "POST", &path, Some(body), &h)
    };

    // ── 폼 화면: 제목과 칸만. 노트의 표(남이 넣은 줄)는 없다. 스크립트도 없다
    let r = get(port, &path);
    let html = r.text();
    assert_eq!(r.status, 200, "{html}");
    assert!(html.contains("<h1>참석 조사</h1>") && html.contains("까지 받는 링크예요"), "{html}");
    assert!(html.contains(&format!("<form class=\"form\" method=\"post\" action=\"/s/{TOKEN}\"")), "{html}");
    assert!(html.contains("<input name=\"f0\" type=\"text\" maxlength=\"500\" required>"), "{html}");
    assert!(
        html.contains("<select name=\"f1\"><option value=\"\">고르기</option><option>참석</option><option>불참</option></select>"),
        "{html}"
    );
    assert!(
        html.contains("name=\"f2\" type=\"number\"")
            && html.contains("name=\"f3\" type=\"date\"")
            && html.contains("<textarea name=\"f4\""),
        "{html}"
    );
    assert!(!html.contains("남이 넣은 줄") && !html.contains("<script") && !html.contains("<table"), "{html}");
    let csp = r.header("Content-Security-Policy").unwrap_or("");
    assert!(csp.contains("form-action 'self'") && csp.starts_with("default-src 'none'") && !csp.contains("script"), "{csp}");

    // ── 거절: 다른 사이트, 다른 본문 종류, 너무 긴 본문, 안 맞는 값. 아무것도 안 들어간다
    let ok =
        "f0=%ED%99%8D%EA%B8%B8%EB%8F%99&f1=%EC%B0%B8%EC%84%9D&f2=2&f3=2026-12-21&f4=%EC%A1%B0%EA%B8%88+%EB%8A%A6%EC%96%B4%EC%9A%94&x=1";
    assert_eq!(send(ok.as_bytes(), &[("Sec-Fetch-Site", "cross-site")]).status, 403);
    assert_eq!(send(ok.as_bytes(), &[("Origin", "https://evil.example")]).status, 403);
    assert_eq!(http::request(port, "POST", &path, Some(b"f0=a"), &[("Content-Type", "text/plain")]).status, 415);
    // 본문 종류가 없으면 시험 도구가 JSON 이라고 붙인다. 폼 글은 JSON 으로 읽히지 않는다
    assert_eq!(http::request(port, "POST", &path, Some(ok.as_bytes()), &[]).status, 422);
    let long = format!("f0=a&f4={}", "a".repeat(17 * 1024));
    assert_eq!(send(long.as_bytes(), &[]).status, 413);
    assert_eq!(send(&[b'x'; 80 * 1024], &[]).status, 413);
    assert_eq!(send(b"f0=%FF", &[]).status, 422);
    let bad = send(b"f0=&f1=%EC%B0%B8%EC%84%9D", &[]);
    assert_eq!(bad.status, 422);
    assert!(bad.text().contains("칸에 맞지 않는 값") && bad.text().contains(&format!("href=\"/s/{TOKEN}\"")), "{}", bad.text());
    assert_eq!(db.scalar("select count(*) from share.rows").unwrap(), "0");
    assert_eq!(http::request(port, "POST", &format!("/s/{OTHER}"), Some(ok.as_bytes()), &form).status, 404);
    assert_eq!(http::request(port, "POST", "/s/-/share.css", Some(ok.as_bytes()), &form).status, 404);

    // ── 받기: 303 으로 돌려보내고, 돌아간 화면은 「보냈어요」뿐이다
    let host = format!("127.0.0.1:{port}");
    let r = send(ok.as_bytes(), &[("Sec-Fetch-Site", "same-origin"), ("Origin", "https://other.example")]);
    assert_eq!((r.status, r.header("Location")), (303, Some(format!("/s/{TOKEN}?sent").as_str())), "{}", r.text());
    assert_eq!(send(b"f0=%EC%9D%B4%EB%91%90%EB%A6%AC", &[("Origin", &format!("http://{host}")), ("Host", &host)]).status, 303);
    // 돌아간 화면과 그 새로 고침은 열어 본 횟수로 세지 않고, 폼이 없으니 보내기를 푸는 CSP 도 없다
    let views = || db.scalar("select views from share.links where kind = 'form'").unwrap();
    let before = views();
    let back = get(port, &format!("/s/{TOKEN}?sent"));
    let sent = get(port, &format!("/s/{TOKEN}?sent")).text();
    assert!(sent.contains("보냈어요") && !sent.contains("홍길동") && !sent.contains("<form"), "{sent}");
    assert_eq!(views(), before);
    assert!(!back.header("Content-Security-Policy").unwrap().contains("form-action 'self'"));
    assert_eq!(
        db.scalar("select string_agg(vals::text, ' ' order by id) from share.rows").unwrap(),
        r#"["홍길동", "참석", "2", "2026-12-21", "조금 늦어요"] ["이두리", "", "", "", ""]"#
    );
    // 노트는 그대로다. 받은 줄은 주인이 넣을 때까지 함에만 있다
    assert_eq!(db.scalar(&format!("select version from core.items where id = {note}")).unwrap(), ver.to_string());

    // ── JSON: 칸 이름을 키로 한 객체 하나. 칸 차례로 들어가고 답도 JSON 이다. 거절 규칙과 한도는 폼과 같다
    let json_h = [("Content-Type", "application/json; charset=utf-8")];
    let post = |body: &str, extra: &[(&str, &str)]| {
        let h: Vec<(&str, &str)> = json_h.iter().chain(extra).copied().collect();
        http::request(port, "POST", &path, Some(body.as_bytes()), &h)
    };
    let r = post(r#"{"한마디": "제이슨\n둘째 줄", "인원": 3, "이름": "삼순이", "참석": "불참"}"#, &[]);
    assert_eq!((r.status, r.header("Content-Type"), r.text().as_str()), (200, Some("application/json"), r#"{"ok": true}"#));
    let bad = |body: &str, extra: &[(&str, &str)], code: u16, error: &str| {
        let r = post(body, extra);
        assert_eq!((r.status, r.text()), (code, format!(r#"{{"ok": false, "error": "{error}"}}"#)), "{body}");
    };
    bad(r#"{"이름": "남의 사이트"}"#, &[("Sec-Fetch-Site", "cross-site")], 403, "cross_site");
    bad(r#"{"이름": "없는 칸", "주소": "x"}"#, &[], 422, "bad");
    bad(r#"{"참석": "참석"}"#, &[], 422, "bad"); // 꼭 적을 칸이 빔
    bad(r#"["배열은", "안 받음"]"#, &[], 422, "bad");
    bad(r#"{"이름": true}"#, &[], 422, "bad");
    bad(&format!(r#"{{"이름": "{}"}}"#, "a".repeat(17 * 1024)), &[], 413, "too_long");
    let gone = http::request(port, "POST", &format!("/s/{OTHER}"), Some(r#"{"이름": "x"}"#.as_bytes()), &json_h);
    assert_eq!((gone.status, gone.text()), (404, r#"{"ok": false, "error": "not_found"}"#.to_owned()));
    // 다른 사이트의 브라우저 스크립트가 JSON 을 보내기 전에 묻는 요청은 허락하지 않는다(CORS 헤더 없음)
    let pre = http::request(port, "OPTIONS", &path, None, &[("Origin", "https://evil.example"), ("Access-Control-Request-Method", "POST")]);
    assert_eq!((pre.status, pre.header("Access-Control-Allow-Origin")), (405, None));
    assert_eq!(
        db.scalar("select vals::text from share.rows order by id desc limit 1").unwrap(),
        r#"["삼순이", "불참", "3", "", "제이슨\n둘째 줄"]"#
    );
    db.scalar("delete from share.rows where vals ->> 0 = '삼순이'; update share.forms set received = received - 1").unwrap();

    // ── 한도와 마감
    db.scalar("insert into share.rows (link_id, vals) select link_id, '[\"x\"]' from share.forms, generate_series(1, 8)").unwrap();
    let busy = send(ok.as_bytes(), &[]);
    assert_eq!(busy.status, 429, "{}", busy.text());
    db.scalar(
        "update share.rows set received_at = now() - interval '2 minutes'; update share.links set closed_at = now() where kind = 'form'",
    )
    .unwrap();
    assert_eq!(send(ok.as_bytes(), &[]).status, 409);
    let shut = get(port, &path);
    let closed = shut.text();
    assert!(closed.contains("마감했어요") && !closed.contains("<form"), "{closed}");
    assert!(!shut.header("Content-Security-Policy").unwrap().contains("form-action 'self'"));
    assert_eq!(db.scalar("select count(*) from share.rows").unwrap(), "10");
}

const SAY_LOOK: &str = r#"(() => {
  const q = s => document.querySelector(s), r = e => e.getBoundingClientRect();
  const say = q('.say'), ta = q('.say textarea'), btn = q('.say button'), md = q('.md');
  return {wide: document.documentElement.scrollWidth <= innerWidth,
    inside: [say, ta, btn, q('.say h2')].every(e => r(e).left >= -0.5 && r(e).right <= innerWidth + 0.5),
    after: r(say).top >= r(md).bottom, tap: Math.round(Math.min(r(ta).height, r(btn).height)),
    font: parseFloat(getComputedStyle(ta).fontSize), ta_w: Math.round(r(ta).width), col: Math.round(r(md).width),
    scripts: document.scripts.length};
})()"#;

/// 읽는 링크 끝의 의견 칸. DB 함수로 길과 한도를 보고, 진짜 engram-share 를 띄워 보내기와 화면(1280·390)을 본다.
#[test]
fn read_link_takes_comments_at_the_end() {
    use engram_testkit::browser::{Answer, Asserts, Reply, Req, View};
    use serde_json::json;
    let db = TestDb::migrated("share_say");
    let tmp = Tmp::new("share_say");
    let (h, ep) = (base().primary_host().to_owned(), base().epoch());
    let (note, link) = shared_note(&db, TOKEN, "의견 받는 글", "7");
    let ver = db.scalar(&format!("select version from core.items where id = {note}")).unwrap().parse::<i64>().unwrap();
    let (_n, _v, form) = form_note(&db, OTHER, "");
    let view =
        || -> serde_json::Value { serde_json::from_str(&db.scalar(&format!("select share.view('{}')", sha(TOKEN))).unwrap()).unwrap() };
    let call = |f: &str, id: i64| db.scalar(&format!("select share.{f}('{h}', {ep}, 'user', {id})"));

    // ── 켜기 전: 칸이 없고 넣을 수도 없다. 닫을 것도 없다
    assert!(view().get("fields").is_none() && view().get("open").is_none(), "{}", view());
    assert!(submit(&db, TOKEN, json!(["몰래"])).is_null());
    assert_eq!(call("close", link).unwrap(), format!(r#"{{"id": {link}, "closed": false}}"#));
    // 받는 링크와 없는 링크에는 못 켠다
    for id in [form, 999_999] {
        let got = call("comment_open", id);
        assert!(got.as_ref().is_err_and(|e| format!("{e:?}").contains("not_found")), "{got:?}");
    }

    // 끝난 링크에도 못 켠다(칸 정의가 생기지 않는다)
    db.scalar(&format!(
        "update share.links set created_at = now() - interval '9 days', expires_at = now() - interval '1 day' where id = {link}"
    ))
    .unwrap();
    let got = call("comment_open", link);
    assert!(got.as_ref().is_err_and(|e| format!("{e:?}").contains("not_found")), "{got:?}");
    assert_eq!(db.scalar("select count(*) from share.forms f join share.links l on l.id = f.link_id where l.kind = 'read'").unwrap(), "0");
    db.scalar(&format!("update share.links set expires_at = now() + interval '7 days' where id = {link}")).unwrap();

    // ── 켜기: 「의견」 긴 글 한 칸. 글은 그대로 보인다
    assert_eq!(call("comment_open", link).unwrap(), format!(r#"{{"id": {link}, "open": true}}"#));
    call("comment_open", link).unwrap(); // 다시 눌러도 같다
    let v = view();
    assert_eq!((v["kind"].as_str(), v["open"].as_bool()), (Some("read"), Some(true)), "{v}");
    assert_eq!(v["fields"], json!([{"name": "의견", "format": "longtext", "required": true}]));
    assert!(v["body"].as_str().unwrap().contains("첫 줄"), "{v}");
    // 값 검사는 받는 링크와 같다: 빈 글, 2,000자 넘는 글, 칸이 넘치는 것
    for bad in [json!([""]), json!(["  \n "]), json!(["가".repeat(2001)]), json!(["a", "b"]), json!("a")] {
        assert_eq!(submit(&db, TOKEN, bad.clone())["error"].as_str(), Some("bad"), "{bad}");
    }

    // ── 화면: 글 끝에 의견 칸. 1280·390 에서 넘치지 않는다. 스크립트는 없고 보내기는 이 서버로만 풀린다
    let (_p, port) = start(&tmp, &db);
    let path = format!("/s/{TOKEN}");
    let r = get(port, &path);
    let html = r.text();
    assert!(html.contains("<article class=\"md\">") && html.contains("<section class=\"say\"><h2>의견 남기기</h2>"), "{html}");
    assert!(html.contains("<textarea name=\"f0\" rows=\"4\" maxlength=\"2000\" required>") && !html.contains("<script"), "{html}");
    assert!(r.header("Content-Security-Policy").unwrap().contains("form-action 'self'"));
    let mut c = engram_testkit::Checks::new("share_server.rs");
    let mut b = engram_testkit::browser::Browser::launch();
    for (view, at) in [(View::new(1280, 800), "1280"), (View::new(390, 760).phone(), "390")] {
        let mut p = b.page(view, |r: &Req| {
            let got = get(port, r.pathname());
            let kind = got.header("Content-Type").unwrap_or("text/plain").to_owned();
            Answer::Reply(Reply::bytes(got.status, &kind, got.body))
        });
        p.goto(&format!("http://engram.test/s/{TOKEN}"));
        p.wait_for("!!document.querySelector('.say button')");
        let got = p.eval(SAY_LOOK);
        let mut a = Asserts::default();
        a.eq(got["wide"].clone(), json!(true), "가로로 넘치지 않는다");
        a.eq(got["inside"].clone(), json!(true), "의견 칸이 화면 안");
        a.eq(got["after"].clone(), json!(true), "의견 칸은 글 아래");
        a.ok(got["tap"].as_i64().unwrap_or(0) >= 44, format!("누르는 곳 44px 이상 {}", got["tap"]));
        a.ok(got["font"].as_f64().unwrap_or(0.0) >= 16.0, format!("칸 글자 16px 이상 {}", got["font"]));
        a.ok(got["ta_w"].as_i64().unwrap_or(0) <= got["col"].as_i64().unwrap_or(0), format!("칸이 글 폭을 넘지 않는다 {got}"));
        a.eq(got["scripts"].clone(), json!(0), "스크립트 없음");
        a.check(&mut c, format!("{at}: 읽는 링크 끝 의견 칸"));
        p.eval("document.querySelector('.say').scrollIntoView({block: 'center'})");
        shot(&mut p, &format!("sharesay-{at}"));
    }

    // ── 보내기: 받는 링크와 같은 길. 다른 사이트는 거절, 받으면 303, 돌아간 화면에서 글로 돌아간다
    let form_h = [("Content-Type", "application/x-www-form-urlencoded")];
    let send = |body: &str, extra: &[(&str, &str)]| {
        let hs: Vec<(&str, &str)> = form_h.iter().chain(extra).copied().collect();
        http::request(port, "POST", &path, Some(body.as_bytes()), &hs)
    };
    assert_eq!(send("f0=x", &[("Sec-Fetch-Site", "cross-site")]).status, 403);
    assert_eq!(send("f0=", &[]).status, 422);
    assert_eq!(send(&format!("f0={}", "a".repeat(17 * 1024)), &[]).status, 413);
    assert_eq!(db.scalar("select count(*) from share.rows").unwrap(), "0");
    // 늦어요 | [[다른 노트]] @봇 ![그림](/img/1) <b>(줄 바꿈)둘째 줄
    let evil = "f0=%EB%8A%A6%EC%96%B4%EC%9A%94+%7C+%5B%5B%EB%8B%A4%EB%A5%B8+%EB%85%B8%ED%8A%B8%5D%5D+%40%EB%B4%87+%21%5B%EA%B7%B8%EB%A6%BC%5D%28%2Fimg%2F1%29+%3Cb%3E%0D%0A%EB%91%98%EC%A7%B8+%EC%A4%84";
    let r = send(evil, &[("Sec-Fetch-Site", "same-origin")]);
    assert_eq!((r.status, r.header("Location")), (303, Some(format!("/s/{TOKEN}?sent").as_str())), "{}", r.text());
    let sent = get(port, &format!("/s/{TOKEN}?sent")).text();
    assert!(sent.contains("보냈어요") && sent.contains(&format!("href=\"/s/{TOKEN}\"")) && !sent.contains("늦어요"), "{sent}");
    // 남이 보낸 의견은 글에 보이지 않고, 노트도 그대로다
    assert!(!get(port, &path).text().contains("늦어요"));
    assert_eq!(db.scalar(&format!("select version from core.items where id = {note}")).unwrap(), ver.to_string());

    // ── 받은 줄 함과 표에 넣기: 받는 링크의 것 그대로. 힘을 뺀 한 칸짜리 표가 본문 끝에 생긴다
    let inbox: serde_json::Value = serde_json::from_str(&db.scalar(&format!("select share.inbox({note}, null)")).unwrap()).unwrap();
    assert_eq!((inbox[0]["kind"].as_str(), inbox[0]["rows"].as_array().unwrap().len()), (Some("read"), 1), "{inbox}");
    let list: serde_json::Value = serde_json::from_str(&db.scalar(&format!("select share.list({note})")).unwrap()).unwrap();
    assert_eq!((list[0]["kind"].as_str(), list[0]["received"].as_i64(), list[0]["pending"].as_i64()), (Some("read"), Some(1), Some(1)));
    db.scalar(&format!("select share.accept('{h}', {ep}, 'user', {link}, null, {ver})")).unwrap();
    let body = db.scalar(&format!("select replace(body, E'\\n', '⏎') from core.items where id = {note}")).unwrap();
    let want = "| 1 | 2 |⏎⏎| 의견 |⏎| --- |⏎| 늦어요 \\| \\[\\[다른 노트\\]\\] \\@봇 \\!\\[그림\\](/img/1) \\<b> 둘째 줄 |";
    assert!(body.ends_with(want), "{body}");
    assert_eq!(db.scalar(&format!("select '바깥에서 받음' = any (tags) from core.items where id = {note}")).unwrap(), "t");
    assert_eq!(db.scalar("select count(*) from share.rows").unwrap(), "0");
    // 넣은 의견은 주인이 다시 내보내기 전에는 링크의 글에 없다
    assert!(!view()["body"].as_str().unwrap().contains("늦어요"));

    // ── 한도: 링크 하나 분당 10줄, 200줄
    for i in 0..10 {
        assert_eq!(submit(&db, TOKEN, json!([format!("의견 {i}")]))["ok"].as_bool(), Some(true), "{i}");
    }
    assert_eq!(send("f0=x", &[]).status, 429);
    db.scalar(&format!(
        "update share.rows set received_at = now() - interval '2 minutes'; update share.forms set received = 200 where link_id = {link}"
    ))
    .unwrap();
    assert_eq!(submit(&db, TOKEN, json!(["넘침"]))["error"].as_str(), Some("full"));
    db.scalar(&format!("update share.forms set received = 11 where link_id = {link}")).unwrap();

    // ── 닫기: 의견 칸만 사라지고 글은 열려 있다. 받은 의견은 남는다. 다시 켜면 이어서 받는다
    assert_eq!(call("close", link).unwrap(), format!(r#"{{"id": {link}, "closed": true}}"#));
    assert_eq!(submit(&db, TOKEN, json!(["늦음"]))["error"].as_str(), Some("closed"));
    assert_eq!(send("f0=x", &[]).status, 409);
    let shut = get(port, &path);
    assert!(shut.status == 200 && shut.text().contains("첫 줄") && !shut.text().contains("<form") && !shut.text().contains("의견 남기기"));
    assert!(!shut.header("Content-Security-Policy").unwrap().contains("form-action 'self'"));
    assert_eq!(db.scalar("select count(*) from share.rows").unwrap(), "10");
    call("comment_open", link).unwrap();
    assert_eq!(submit(&db, TOKEN, json!(["다시"]))["ok"].as_bool(), Some(true));
    assert_eq!(db.scalar(&format!("select received from share.forms where link_id = {link}")).unwrap(), "12");
    // 다시 내보내도 의견 칸과 받은 의견은 그대로다. 끊으면 함께 사라진다
    db.scalar(&format!("select share.refresh('{h}', {ep}, 'user', {link})")).unwrap();
    assert!(view()["open"].as_bool() == Some(true) && view()["body"].as_str().unwrap().contains("늦어요"));
    db.scalar(&format!("select share.revoke('{h}', {ep}, 'user', {link})")).unwrap();
    assert_eq!(
        db.scalar(&format!("select count(*) from share.rows r join share.forms f using (link_id) where link_id = {link}")).unwrap(),
        "0"
    );
    assert_eq!(get(port, &path).status, 404);
}
