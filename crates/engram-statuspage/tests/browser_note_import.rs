//! 노트 파일 가져오기와 인쇄 단추(2026-11-29). 노트 페이지의 「파일 가져오기」로 .md·.txt 여러 개를 고르면 하나씩 「노트 남기기」로 보낸다:
//! 첫 줄 「# 제목」이 제목이고, 없으면 파일 이름이 제목이다. 머리말(--- … ---)은 본문 끝 접는 문단으로 옮기고, UTF-8 이 아니면 EUC-KR 로 읽는다.
//! 글 파일이 아니면 건너뛰고 끝에 몇 개를 만들었는지 알린다. 같은 파일을 다시 가져오면 요청 번호가 같아 서버가 새로 만들지 않는다.
//! 노트 한 건의 「⋯」 메뉴에는 「인쇄」가 있어 홈 화면 웹 앱에서도 인쇄할 수 있다(인쇄 모양은 `browser_print.rs`).

mod common;

use std::cell::RefCell;

use common::board::*;
use common::with;
use engram_testkit::browser::{Answer, Asserts, Page, Req, View};
use engram_testkit::{Checks, Value, json};

/// `NOTE_IMPORT_SHOTS=<폴더>` 면 그 순간의 화면을 png 로 남긴다(PR 에 붙이는 캡처).
fn shot(p: &mut Page<'_>, name: &str) {
    let Ok(dir) = std::env::var("NOTE_IMPORT_SHOTS") else { return };
    use base64::Engine;
    let v = p.call("Page.captureScreenshot", json!({"format": "png"}));
    let png = base64::engine::general_purpose::STANDARD.decode(v["data"].as_str().unwrap()).unwrap();
    std::fs::write(format!("{dir}/{name}.png"), png).unwrap();
}

/// 파일 셋(머리말 있는 md, EUC-KR txt, 그림)을 가져오기 칸에 넣는다.
const PICK: &str = r#"(() => {
  const dt = new DataTransfer();
  dt.items.add(new File(["---\ntags: [회의]\n---\n\n# 회의 메모\r\n\r\n결정 셋\u200b\r\n"], "meeting.md", {type: "text/markdown"}));
  dt.items.add(new File([new Uint8Array([0xc0, 0xe5, 0xba, 0xb8, 0xb1, 0xe2, 0x0a, 0x31])], "장보기.txt", {type: "text/plain"}));
  dt.items.add(new File([new Uint8Array([0x89, 0x50, 0x4e, 0x47])], "사진.png", {type: "image/png"}));
  const i = document.querySelector('form.note input.nimp');
  i.files = dt.files;
  i.dispatchEvent(new Event('change', {bubbles: true}));
})()"#;

#[test]
fn notes_import_files_and_print_button() {
    let w = Web::start(board());
    let list = w.body("/notes");
    let note = with(&said(), json!({"project_id": null, "body_parts": 1, "body_part": 1, "body": "본문"}));
    let item = Web::start(board().set("/item?id=42", note).set("/links?id=42", no_links())).body("/item/42");
    let sent: RefCell<Vec<Value>> = RefCell::new(Vec::new());
    let mut c = Checks::new("browser_note_import.rs");
    let mut b = common::browser();
    for (view, at) in [(View::new(1280, 800), "pc"), (View::new(390, 760).phone(), "phone")] {
        sent.borrow_mut().clear();
        let mut p = b.page(view, |r: &Req| match r.pathname() {
            "/notes" => Answer::html(&list, ""),
            "/item/42" => Answer::html(&item, ""),
            "/edit" if r.method == "POST" => {
                let got = r.json();
                let again = sent.borrow().iter().any(|s| s["request_id"] == got["request_id"]);
                sent.borrow_mut().push(got);
                let mut a = json!({"ok": true, "item": {"id": 90, "version": 1, "status": "open"}});
                if again {
                    a["replayed"] = json!(true);
                }
                Answer::json(200, &a)
            }
            _ => Answer::Abort,
        });
        // 요청 번호를 글에서 만드는 crypto.subtle 은 HTTPS 에서만 있다(화면도 HTTPS 로 연다)
        p.goto("https://engram.test/notes");
        // 폰은 쓰는 칸이 접혀 있어 [+] 로 연다(노트 1-7)
        common::note_line(&mut p);
        p.wait_shown("form.note button.nimp");
        let mut a = Asserts::default();
        a.eq(p.eval("isSecureContext"), json!(true), format!("{at}: 안전한 주소"));
        a.ok(p.eval("(() => { const b = document.querySelector('form.note button.nimp').getBoundingClientRect(); return b.right <= innerWidth && b.height > 0; })()") == json!(true), format!("{at}: 단추가 화면 안"));
        shot(&mut p, &format!("{at}-before"));

        p.eval(PICK);
        p.wait_for("/노트로 만들었어요/.test(document.querySelector('form.note .said').textContent)");
        let logs: Vec<Value> = sent.borrow().iter().map(|s| json!([s["op"], s["log"], s["tags"]])).collect();
        a.eq(
            json!(logs),
            json!([
                ["note", "회의 메모\n결정 셋\n\n> [!note]- 원래 속성\n> tags: [회의]", ["메모"]],
                ["note", "장보기\n장보기\n1", ["메모"]]
            ]),
            format!("{at}: 제목, 본문을 나누고 머리말은 접는 문단, EUC-KR 도 읽고, 그림은 보내지 않는다"),
        );
        a.eq(
            p.text("form.note .said"),
            "2개를 노트로 만들었어요. 건너뜀: 사진.png(글 파일 아님)".to_owned(),
            format!("{at}: 만든 수와 건너뛴 파일을 알린다"),
        );
        shot(&mut p, &format!("{at}-done"));

        // 같은 파일을 다시 고르면 요청 번호가 같아 서버가 새로 만들지 않는다
        let first: Vec<Value> = sent.borrow().iter().map(|s| s["request_id"].clone()).collect();
        p.eval(PICK);
        p.wait_for("/이미 있어/.test(document.querySelector('form.note .said').textContent)");
        let again: Vec<Value> = sent.borrow().iter().skip(2).map(|s| s["request_id"].clone()).collect();
        a.eq(json!(again), json!(first), format!("{at}: 다시 가져오면 같은 요청 번호"));
        a.ok(p.text("form.note .said").starts_with("2개는 이미 있어 그대로 뒀어요."), format!("{at}: 이미 있다고 알린다"));

        // 노트 한 건: ⋯ 메뉴의 「인쇄」가 인쇄 창을 연다
        p.goto("https://engram.test/item/42");
        p.wait_shown("details.dmenu summary");
        p.eval("window.__printed = 0; window.print = () => window.__printed++");
        p.click("details.dmenu summary");
        p.wait_shown("details.dmenu button.print");
        shot(&mut p, &format!("{at}-menu"));
        // 메뉴는 한 줄에 하나, 같은 폭과 왼쪽 선이고, 지우는 셋은 「지우기」 아래에 설명과 함께 모인다
        let rows = p.eval(
            r#"(() => { const m = document.querySelector('details.dmenu .menu'), all = [...m.querySelectorAll('a.olds, button')].filter(x => x.getClientRects().length),
                r = all.map(x => x.getBoundingClientRect()), h = m.querySelector('.h').getBoundingClientRect(), ctl = parseFloat(getComputedStyle(document.documentElement).getPropertyValue('--ctl-l'));
                all.sort((x, y) => x.getBoundingClientRect().top - y.getBoundingClientRect().top);
                return {names: all.map(x => x.firstChild.textContent), left: new Set(r.map(x => Math.round(x.left))).size, wide: new Set(r.map(x => Math.round(x.width))).size,
                        tall: r.every(x => x.height >= ctl), below: all.slice(4).every(x => x.getBoundingClientRect().top >= h.bottom) && all.slice(0, 4).every(x => x.getBoundingClientRect().bottom <= h.top),
                        hints: all.slice(4).map(x => x.querySelector('small')?.textContent ?? '')} })()"#,
        );
        a.eq(
            rows,
            json!({"names": ["버전 관리", "인쇄", "공유", "고정", "삭제", "기록 지우기", "완전 삭제"], "left": 1, "wide": 1, "tall": true, "below": true,
                   "hints": ["목록에서 숨김 | 복원 가능", "변경 기록만 지움 | 노트는 남음", "되돌릴 수 없음 | 제목 입력 필요"]}),
            format!("{at}: 메뉴 줄 모양"),
        );
        p.click("details.dmenu button.print");
        a.eq(
            p.eval("[window.__printed, document.querySelector('details.dmenu').open]"),
            json!([1, false]),
            format!("{at}: 인쇄 창을 열고 메뉴는 닫는다"),
        );
        p.call("Emulation.setEmulatedMedia", json!({"media": "print"}));
        a.eq(p.visible("details.dmenu"), false, format!("{at}: 종이에는 메뉴가 없다"));
        p.call("Emulation.setEmulatedMedia", json!({"media": ""}));
        // 서비스 워커는 HTTPS 에서만 등록하는데 시험 서버가 sw.js 를 주지 않는다
        a.eq(json!(p.errors(&["Failed to load resource", "fetching the script"])), json!([]), format!("{at}: 스크립트 오류 없음"));
        a.check(&mut c, format!("{at}: 노트 파일 가져오기와 인쇄"));
    }
}
