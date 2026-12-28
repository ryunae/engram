//! 노트 파일 가져오기(옛 화면 노트 목록의 「파일 가져오기」에서 옮김, 2026-12-29): 새 노트 화면에서 가는 길, 여러 파일을 노트로,
//! 같은 파일은 한 번만, 건너뛰는 파일과 까닭, API 가 멈출 때, 양식째 거절. 사람은 serve 문의 사람 기기, 봇은 토큰으로 보낸다.
//! 글은 모두 지어낸 것이다.

mod common;

use common::import::{B, import_api, multipart, trash};
use common::*;
use engram_testkit::http::{Resp, request};
use serde_json::Value;

fn upload(port: u16, body: &[u8], accept: &str) -> Resp {
    let ctype = format!("multipart/form-data; boundary={B}");
    let mut h = served_headers();
    h.push(("Origin", "https://mac.example:8769"));
    h.push(("Content-Type", ctype.as_str()));
    h.push(("Accept", accept));
    request(port, "POST", "/notes/import", Some(body), &h)
}

fn block(doc: &Value) -> Value {
    doc["blocks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|b| b["role"] == "note-import")
        .cloned()
        .unwrap_or_else(|| panic!("가져오기 칸 없음: {doc}"))
}

fn captures(calls: &Calls) -> Vec<Value> {
    calls.lock().unwrap().iter().filter(|(m, p, _, _)| m == "POST" && p == "/capture").map(|(_, _, _, b)| b.clone()).collect()
}

fn states(b: &Value) -> Vec<String> {
    b["files"].as_array().unwrap().iter().map(|f| format!("{} {}", f["name"].as_str().unwrap(), f["state"].as_str().unwrap())).collect()
}

const MEETING: &str = "---\ntags: [회의]\nday: 2026-01-05\n---\n# 주간 회의\r\n\r\n- 예시 안건 하나\r\n- 예시 안건 둘\r\n";

#[test]
fn import_is_reached_from_the_new_note_page() {
    let (api, calls, _) = import_api();
    let s = site(&api.url(), "");
    let html = request(s.served, "GET", "/notes/new", None, &served_headers()).text();
    assert!(html.contains("href=\"/notes/import\" data-role=\"note-import\""), "{html}");
    let html = request(s.served, "GET", "/notes/import", None, &served_headers()).text();
    assert!(html.contains("action=\"/notes/import\" enctype=\"multipart/form-data\" data-role=\"note-import-form\""), "{html}");
    assert!(
        html.contains("type=\"file\" name=\"files\" accept=\".md,.markdown,.txt,text/markdown,text/plain\" multiple required"),
        "{html}"
    );
    assert!(html.contains("name=\"tags\"") && html.contains(".md, .txt 50개까지, 한 파일 40000자까지"), "{html}");
    assert!(!html.contains("data-role=\"import-got\"") && !html.contains("data-role=\"import-left\""), "{html}");
    // 옛 화면 목록에서 빠졌다
    let old = request(s.served, "GET", "/old", None, &served_headers()).text();
    assert!(!old.contains("파일 가져오기"), "{old}");
    // .md 와 .json 도 같은 양식을 알린다
    let mut h = served_headers();
    h.push(("Accept", "application/json"));
    let b = block(&request(s.served, "GET", "/notes/import", None, &h).json());
    assert_eq!(
        (b["action"]["path"].as_str(), b["files_max"].as_i64(), b["chars_max"].as_i64()),
        (Some("/notes/import"), Some(50), Some(40000))
    );
    let md = request(s.served, "GET", "/notes/import.md", None, &served_headers()).text();
    assert!(md.contains("## 파일 가져오기\n") && md.contains("POST /notes/import"), "{md}");

    // 봇은 양식이 없고 보내도 403
    let auth = format!("Bearer {BOT_TOKEN}");
    let bot = [("Authorization", auth.as_str()), ("Accept", "application/json")];
    let b = block(&request(s.local, "GET", "/notes/import", None, &bot).json());
    assert!(b["action"].is_null(), "{b}");
    let ctype = format!("multipart/form-data; boundary={B}");
    let bot_post = [("Authorization", auth.as_str()), ("Accept", "application/json"), ("Content-Type", ctype.as_str())];
    let body = multipart(&[("a.md", "text/markdown", b"# a")], "");
    let r = request(s.local, "POST", "/notes/import", Some(&body), &bot_post);
    assert_eq!((r.status, r.json()["error"].as_str()), (403, Some("human_only")), "{}", r.text());
    assert!(captures(&calls).is_empty());
}

#[test]
fn files_become_notes_once() {
    let (api, calls, store) = import_api();
    let s = site(&api.url(), "");
    let (memo, _, bad) = encoding_rs::EUC_KR.encode("메모장 글\r\n둘째 줄");
    assert!(!bad);
    let files: Vec<(&str, &str, &[u8])> = vec![
        ("회의.md", "text/markdown", MEETING.as_bytes()),
        ("메모.TXT", "", &memo),
        ("그림.png", "image/png", &[137, 80, 78, 71]),
        ("열쇠.md", "text/markdown", "# 열쇠\n비밀표시 예시".as_bytes()),
        ("빈칸.md", "text/markdown", b""),
    ];
    let body = multipart(&files, "#가져옴 메모");
    let r = upload(s.served, &body, "text/html");
    assert_eq!(r.status, 200, "{}", r.text());
    let html = r.text();
    // 가져온 노트 둘(누르면 그 노트), 건너뛴 파일 둘(까닭), 빈 파일은 고르지 않은 것과 같다
    assert!(html.contains("data-role=\"toast\"") && html.contains("data-code=\"note_imported\""), "{html}");
    assert!(html.contains("2개를 노트로 만들었습니다. 2개는 건너뛰었습니다."), "{html}");
    assert_eq!(html.matches("data-role=\"import-file\" data-state=\"made\"").count(), 2, "{html}");
    assert!(html.contains("href=\"/items/5000\"") && html.contains("href=\"/items/5001\""), "{html}");
    assert!(html.contains("<b>그림.png</b>") && html.contains("글 파일 아님"), "{html}");
    assert!(html.contains("<b>열쇠.md</b>") && html.contains("비밀번호처럼 보이는 글"), "{html}");
    assert!(!html.contains("빈칸.md"), "{html}");
    // 다시 고르는 양식은 고른 태그를 그대로 둔다
    assert!(html.contains("name=\"tags\" value=\"#가져옴 메모\""), "{html}");

    let sent = captures(&calls);
    assert_eq!(sent.len(), 3, "그림은 보내지 않는다");
    let it = &sent[0]["items"][0];
    assert_eq!(it["title"], "주간 회의");
    assert_eq!(it["body"], "- 예시 안건 하나\n- 예시 안건 둘\n\n> [!note]- 원래 속성\n> tags: [회의]\n> day: 2026-01-05");
    assert_eq!(sent[0]["text"], "주간 회의\n- 예시 안건 하나\n- 예시 안건 둘\n\n> [!note]- 원래 속성\n> tags: [회의]\n> day: 2026-01-05");
    assert_eq!(it["tags"], serde_json::json!(["가져옴", "메모"]));
    assert_eq!((&sent[0]["said_by"], &sent[0]["actor"]), (&serde_json::json!("user"), &serde_json::json!("user")));
    // 열쇠와 보낸 글은 옛 화면(edit.js 와 statuspage)이 같은 파일과 태그로 보내던 것과 같다(크로미움에서 옛 코드로 셈)
    assert_eq!(sent[0]["source_key"], "dashboard:a80e10d2e47c00fc12ef9ff51bda9a48");
    // EUC-KR 파일은 그 글로 읽고, 첫 줄이 # 제목이 아니면 파일 이름이 제목이다
    assert_eq!(sent[1]["items"][0]["title"], "메모");
    assert_eq!(sent[1]["items"][0]["body"], "메모장 글\n둘째 줄");
    assert_eq!(sent[1]["source_key"], "dashboard:8c2b14e524af55b0387d9138fdc806a1");

    // 같은 파일을 다시 가져오면 새로 만들지 않는다. 휴지통에 보낸 노트는 그렇다고 알린다
    trash(&store, "메모");
    let r = upload(s.served, &body, "application/json");
    assert_eq!(r.status, 200, "{}", r.text());
    let b = block(&r.json());
    assert_eq!(states(&b), ["회의.md had", "메모.TXT gone", "그림.png skipped", "열쇠.md skipped"]);
    assert_eq!((b["made"].as_i64(), b["had"].as_i64(), b["gone"].as_i64(), b["left"].as_i64()), (Some(0), Some(1), Some(1), Some(2)));
    assert_eq!((b["files"][0]["href"].as_str(), b["files"][2]["why"].as_str()), (Some("/items/5000"), Some("not_text")));
    assert_eq!(store.lock().unwrap().items.len(), 2);
    let html = upload(s.served, &body, "text/html").text();
    assert!(html.contains("1개는 이미 있어 그대로 뒀습니다. 1개는 휴지통에 있어 다시 만들지 않았습니다."), "{html}");
    assert!(html.contains("data-code=\"note_import_none\"") && html.contains("이미 있음") && html.contains("휴지통에 있음"), "{html}");
    // 태그가 다르면 다른 노트다
    let r = upload(s.served, &multipart(&files[..1], "다른태그"), "application/json");
    assert_eq!(states(&block(&r.json())), ["회의.md made"]);
    // .md 답은 결과 줄이다
    let md = upload(s.served, &body, "text/markdown").text();
    assert!(md.contains("- [주간 회의](/items/5000) | 회의.md | 이미 있음\n") && md.contains("- 그림.png | 글 파일 아님\n"), "{md}");
}

#[test]
fn a_stopped_api_and_bad_forms() {
    let (api, calls, _) = import_api();
    let s = site(&api.url(), "");
    // API 가 멈추면 거기서 멈추고 남은 파일은 보내지 않는다
    let files: Vec<(&str, &str, &[u8])> = vec![
        ("하나.md", "text/markdown", "# 하나\n글".as_bytes()),
        ("둘.md", "text/markdown", "# 둘\nAPI멈춤".as_bytes()),
        ("셋.md", "text/markdown", "# 셋\n글".as_bytes()),
    ];
    let r = upload(s.served, &multipart(&files, ""), "application/json");
    assert_eq!(r.status, 200, "{}", r.text());
    let b = block(&r.json());
    assert_eq!(states(&b), ["하나.md made", "둘.md unsent", "셋.md unsent"]);
    assert_eq!(b["stop"].as_str(), Some("api_refused"));
    assert_eq!(captures(&calls).len(), 2);
    let html = upload(s.served, &multipart(&files, ""), "text/html").text();
    assert!(html.contains("data-state=\"unsent\"") && html.contains("보내지 못함"), "{html}");
    assert!(html.contains("2개는 건너뛰었습니다."), "{html}");
    let before = captures(&calls).len();

    // 양식째 거절: 파일 없음, 50개 넘음, 태그가 틀림. 화면은 양식을 다시 그리고 태그 칸을 그대로 둔다
    let none = upload(s.served, &multipart(&[], "메모"), "text/html");
    assert_eq!(none.status, 400);
    assert!(none.text().contains("data-code=\"files_none\"") && none.text().contains("가져올 파일을 골라 주세요."), "{}", none.text());
    let many: Vec<(String, Vec<u8>)> = (0..51).map(|i| (format!("{i}.md"), format!("# {i}").into_bytes())).collect();
    let many: Vec<(&str, &str, &[u8])> = many.iter().map(|(n, b)| (n.as_str(), "text/markdown", b.as_slice())).collect();
    let r = upload(s.served, &multipart(&many, ""), "application/json");
    assert_eq!((r.status, r.json()["error"].as_str()), (422, Some("files_many")), "{}", r.text());
    let tags: String = (0..21).map(|i| format!("t{i} ")).collect();
    let r = upload(s.served, &multipart(&files[..1], &tags), "text/html");
    assert_eq!(r.status, 422);
    assert!(r.text().contains("data-code=\"too_many_tags\"") && r.text().contains(&format!("value=\"{}\"", tags)), "{}", r.text());
    let r = request(s.served, "POST", "/notes/import", Some(b"tags=a"), &served_form());
    assert_eq!(r.status, 400, "multipart 가 아니면 거절");
    assert_eq!(captures(&calls).len(), before, "거절한 양식은 아무것도 보내지 않는다");
}
