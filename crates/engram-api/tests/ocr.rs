//! 첨부(PDF·그림) 글자 찾기. 도우미 `engram-ocr`(Swift, PDFKit·Vision)를 여기서 빌드해 견본 PNG·PDF 를 읽히고,
//! API 에 붙인 첨부가 그 글로 찾기(`/find`, 화면 찾기 `/items`)에 잡히는지 본다. 맥에서만 돈다.
#![cfg(target_os = "macos")]

mod common;

use std::fs::File;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use common::{s, start_api, strs};
use engram_testkit::db::{TestDb, base};
use engram_testkit::{Checks, Tmp, Value, json};

const DATA: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data");

/// 도우미를 한 번 빌드한다. 배포(`bin/engram-deploy`)와 같은 명령이다.
fn tool() -> &'static Path {
    static TOOL: OnceLock<PathBuf> = OnceLock::new();
    TOOL.get_or_init(|| {
        let out = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("engram-ocr-{}", std::process::id()));
        let o = Command::new("swiftc")
            .arg("-O")
            .arg(concat!(env!("CARGO_MANIFEST_DIR"), "/ocr/engram-ocr.swift"))
            .arg("-o")
            .arg(&out)
            .output()
            .expect("swiftc 를 못 띄움");
        assert!(o.status.success(), "swiftc: {}", String::from_utf8_lossy(&o.stderr));
        out
    })
}

/// Vision 은 여러 프로세스가 같이 쓰면 실패한다. 이 파일의 시험은 하나씩 돈다.
static VISION: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn read(name: &str) -> Value {
    let o = Command::new(tool()).arg(format!("{DATA}/{name}")).output().unwrap();
    assert!(o.status.success(), "{name}: {}", String::from_utf8_lossy(&o.stderr));
    serde_json::from_slice(&o.stdout).unwrap()
}

#[test]
fn helper_reads_text_layer_first_and_images_by_vision() {
    let _one = VISION.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let png = read("sample.png");
    let seen = png["pages"][0]["text"].as_str().unwrap();
    assert!(seen.contains("호두파이") && seen.contains("WALNUT 4821"), "그림의 한글과 영문: {png}");
    assert_eq!(png["pages"][0]["by"], "ocr");

    // 1쪽은 글자층, 2쪽은 그림만 든 쪽이다
    let pdf = read("sample.pdf");
    let pages = pdf["pages"].as_array().unwrap();
    assert_eq!(pages.len(), 2, "{pdf}");
    assert_eq!((&pages[0]["by"], &pages[1]["by"]), (&json!("pdf"), &json!("ocr")), "글자층이 없는 쪽만 그림으로 읽는다: {pdf}");
    assert!(pages[0]["text"].as_str().unwrap().contains("Maple contract 7305"), "{pdf}");
    let scanned = pages[1]["text"].as_str().unwrap();
    assert!(scanned.contains("단풍나무") && scanned.contains("SCANNED 9146"), "{pdf}");
    assert_eq!(pdf["cut"], false);

    // 시간이 0초면 그림으로 읽을 쪽 앞에서 멈추고 cut 을 알린다
    let o = Command::new(tool()).args([&format!("{DATA}/sample.pdf"), "0"]).output().unwrap();
    let cut: Value = serde_json::from_slice(&o.stdout).unwrap();
    assert!(cut["cut"] == true && cut["pages"].as_array().unwrap().len() == 1, "{cut}");

    let o = Command::new(tool()).arg(file!()).current_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/../..")).output().unwrap();
    assert!(!o.status.success() && String::from_utf8_lossy(&o.stderr).contains("unsupported"), "PDF 도 그림도 아니면 실패한다");
}

#[test]
fn attachments_are_found_by_their_text() {
    let _one = VISION.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut c = Checks::new("ocr");
    let db = TestDb::migrated("ocr");
    let tmp = Tmp::new("ocr");
    let conf = common::conf(&tmp, "engram.toml", &[("engram_actors", strs(&["mybot", "user"])), ("owner_actor", s("user"))]);
    let log = File::create(tmp.join("api.log")).unwrap();
    let host = base().primary_host().to_owned();
    let env = [("ENGRAM_SELF_HOST", host.as_str()), ("ENGRAM_OCR", tool().to_str().unwrap())];
    let api = start_api(&conf, &db.name, &env, Some(&log));

    let bytes = |name: &str| hex(&std::fs::read(format!("{DATA}/{name}")).unwrap());
    let (st, img) = api.post("/image", &json!({"actor": "user", "mime": "image/png", "hex": bytes("sample.png")}));
    assert_eq!(st, 200, "{img}");
    let file = |name: &str| {
        let (st, got) = api.post("/file", &json!({"actor": "user", "name": name, "mime": "application/pdf", "hex": bytes("sample.pdf")}));
        assert_eq!(st, 200, "{got}");
        got["id"].as_i64().unwrap()
    };
    let pdf = file("계약서.pdf");
    let capture = |key: &str, item: Value| {
        let (st, got) =
            api.post("/capture", &json!({"actor": "mybot", "source_key": key, "said_by": "user", "text": key, "items": [item]}));
        assert_eq!(st, 201, "{got}");
        got["items"][0]["id"].as_i64().unwrap()
    };
    let note = capture("n1", json!({"kind": "note", "title": "받은 견적", "body": format!("![견적](/img/{})", img["id"])}));
    let task = capture("t1", json!({"kind": "task", "title": "서류 검토", "body": format!("[계약서](/file/{pdf})")}));
    let plain = capture("n2", json!({"kind": "note", "title": "첨부 없는 메모", "body": "글만 있다"}));

    let texts = || db.scalar("select count(*) from search.file_texts").unwrap();
    let wait = |want: &str| {
        let end = Instant::now() + Duration::from_secs(90);
        while texts() != want && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(200));
        }
        texts() == want
    };
    c.check_d("O1 쓰기 뒤에 첨부 둘의 글이 뽑힌다", wait("2"), std::fs::read_to_string(tmp.join("api.log")).unwrap_or_default());

    let found = |path: &str, key: &str| -> Vec<i64> {
        let (st, got) = api.get(path);
        assert_eq!(st, 200, "{path}: {got}");
        let rows = if got.is_array() { &got } else { &got["rows"] };
        rows.as_array().unwrap().iter().map(|r| r[key].as_i64().unwrap()).collect()
    };
    let find = |word: &str| found(&format!("/find?q={word}"), "item_id");
    let screen = |word: &str| found(&format!("/items?kind=all&q={word}"), "id");
    c.check_d(
        "O2 그림에서 읽은 한글로 그 그림을 붙인 노트가 나온다",
        find("%ED%98%B8%EB%91%90%ED%8C%8C%EC%9D%B4") == [note] && screen("%ED%98%B8%EB%91%90%ED%8C%8C%EC%9D%B4") == [note],
        format!("{:?} {:?}", find("%ED%98%B8%EB%91%90%ED%8C%8C%EC%9D%B4"), screen("%ED%98%B8%EB%91%90%ED%8C%8C%EC%9D%B4")),
    );
    c.check_d(
        "O3 PDF 의 글자층(Maple)과 스캔한 쪽(SCANNED)으로 그 파일을 붙인 할 일이 나온다",
        find("Maple") == [task] && find("SCANNED") == [task] && screen("SCANNED") == [task],
        format!("{:?} {:?} {:?}", find("Maple"), find("SCANNED"), screen("SCANNED")),
    );
    let (_, hit) = api.get("/find?q=WALNUT");
    c.check_d(
        "O4 노트의 발췌와 벡터 글(search.note_text)에 첨부 글이 붙는다",
        hit["rows"][0]["excerpt"].as_str().is_some_and(|e| e.contains("WALNUT"))
            && db
                .scalar(&format!("select search.note_text(title, body) like '%호두파이%WALNUT 4821' from core.items where id = {note}"))
                .unwrap()
                == "t"
            && db.scalar(&format!("select search.attached_text(body) from core.items where id = {plain}")).unwrap().is_empty(),
        &hit,
    );
    // 본문과 첨부에 같은 말이 있어도 한 줄이다
    let both = capture("n3", json!({"kind": "note", "title": "WALNUT 메모", "body": format!("![견적](/img/{})", img["id"])}));
    c.check_d(
        "O5 제목과 첨부가 함께 맞아도 항목은 한 번만 나온다",
        find("WALNUT").iter().filter(|i| **i == both).count() == 1,
        format!("{:?}", find("WALNUT")),
    );

    // 같은 바이트를 다른 이름으로 또 붙여도 다시 뽑지 않는다. 글자가 없는 그림도 한 번 보고 적어 둔다
    file("사본.pdf");
    let dot = "89504e470d0a1a0a0000000d49484452000000010000000108060000001f15c4890000000d49444154789c6360f8cfc0f01f00050001ff89993d1d0000000049454e44ae426082";
    let (st, _) = api.post("/image", &json!({"actor": "user", "mime": "image/png", "hex": dot}));
    assert_eq!(st, 200);
    c.check("O6 같은 바이트는 한 번만 뽑고, 글자 없는 그림은 빈 글로 적는다", wait("3"));
    c.check_d(
        "O7 뽑은 줄: PDF 는 2쪽, 실패 없음",
        db.scalar("select string_agg(pages::text, ',' order by pages) || ' ' || count(failed) from search.file_texts").unwrap()
            == "1,1,2 0",
        db.scalar("select jsonb_agg(to_jsonb(t) - 'text') from search.file_texts t").unwrap(),
    );

    // 모듈이 꽂은 파일(장부 영수증)은 본문에 번호를 적어도 찾기로 나오지 않고, 뽑을 목록에도 없다
    db.scalar(&format!("select core.file_pin({}, {}, {pdf}, 'ledger')", engram_core::pg::lit_str(&host), base().epoch())).unwrap();
    c.check_d(
        "O8 꽂힌 파일의 글은 찾기와 노트 글에 나오지 않는다",
        find("SCANNED").is_empty()
            && db.scalar(&format!("select search.attached_text(body) from core.items where id = {task}")).unwrap().is_empty(),
        format!("{:?}", find("SCANNED")),
    );
    let said = std::fs::read_to_string(tmp.join("api.log")).unwrap_or_default();
    c.check_d(
        "O9 로그에 뽑은 수가 남고 실패는 없다",
        said.contains("첨부 글 뽑음") && !said.contains("못 뽑음") && !said.contains("멈춤"),
        &said,
    );
    assert!(c.count() >= 9);
}
