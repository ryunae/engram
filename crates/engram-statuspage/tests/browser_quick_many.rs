//! 여러 줄 붙여넣기(2026-12-19). 일간 맨 위 더하는 줄의 「여러 줄」 칸에 봇이 만든 여러 줄을 붙이면, 줄마다 할 일·일정·메모 칸과 같은 한 줄 풀이로
//! 풀어 미리보기 표에 보이고, 「추가」 한 번에 맞는 줄을 차례대로 넣는다. 못 읽은 줄과 거절된 줄은 칸과 표에 까닭과 함께 남는다.

mod common;

use std::cell::RefCell;

use common::board::*;
use engram_testkit::browser::{Answer, Asserts, Page, Req, View};
use engram_testkit::{Checks, Value, json};

/// `QUICK_MANY_SHOTS=<폴더>` 면 그 순간의 화면을 png 로 남긴다(PR 에 붙이는 캡처).
fn shot(p: &mut Page<'_>, name: &str) {
    let Ok(dir) = std::env::var("QUICK_MANY_SHOTS") else { return };
    use base64::Engine;
    let v = p.call("Page.captureScreenshot", json!({"format": "png"}));
    let png = base64::engine::general_purpose::STANDARD.decode(v["data"].as_str().unwrap()).unwrap();
    std::fs::write(format!("{dir}/{name}.png"), png).unwrap();
}

const PASTE: &str = "- [할 일] 내일 초안 쓰기 +engram\n[일정] 15:00 원장님 미팅\n\n[메모] 떠오른 생각\n그냥 적은 줄\n[기억] 커피는 오후에\n[할 일] +engram\n[할 일] 없는 곳 일 +없는곳";
const AREA: &str = ".qadd form.many textarea";
const ROWS: &str =
    "[...document.querySelectorAll('.qadd form.many tbody tr')].map(r => [r.className, ...[...r.cells].map(c => c.textContent)])";

#[test]
fn many_lines_preview_then_add_in_one_go() {
    let html = Web::start(board()).body("/");
    let sent = RefCell::new(Vec::<Value>::new());
    let mut c = Checks::new("browser_quick_many.rs");
    let mut b = common::browser();
    for (w, h, phone) in [(1440, 900, false), (390, 760, true)] {
        sent.borrow_mut().clear();
        let view = if phone { View::new(w, h).phone() } else { View::new(w, h) };
        let mut p = b.page(view, |r: &Req| match r.pathname() {
            "/" => Answer::html(&html, ""),
            "/edit" if r.method == "POST" => {
                let got = r.json();
                sent.borrow_mut().push(got.clone());
                if got["project"] == "없는곳" {
                    return Answer::json(400, &json!({"ok": false, "error": "unknown_project", "project": "없는곳"}));
                }
                Answer::json(200, &json!({"ok": true, "item": {"id": 900, "version": 1}}))
            }
            _ => Answer::Abort,
        });
        p.goto("http://engram.test/");
        p.wait_shown(".qadd");
        p.eval("localStorage.clear()");
        let day = p.attr(".qadd form.many", "data-day").unwrap();

        // ── 고르기: 「여러 줄」을 누르면 그 칸만 보이고 글 칸에 초점이 간다
        let mut a = Asserts::default();
        p.click(".qadd button[data-q=many]");
        p.wait_shown(AREA);
        a.ok(!p.visible(".qadd form.add") && !p.visible(".qadd form.note") && !p.visible(".qadd form.evadd"), "다른 칸은 숨는다");
        a.eq(p.eval("document.activeElement === document.querySelector('.qadd form.many textarea')"), json!(true), "글 칸에 초점");
        a.ok(p.eval("document.querySelector('.qadd form.many button[type=submit]').disabled") == json!(true), "빈 칸이면 추가를 못 누른다");

        // ── 미리보기: 줄마다 종류·내용·풀이. 못 읽는 줄은 까닭과 함께 표시
        p.fill(AREA, PASTE);
        p.wait_for("document.querySelectorAll('.qadd form.many tbody tr').length === 7");
        let rows = p.eval(ROWS);
        let mid = |r: &Value| json!(r.as_array().unwrap()[1..3]);
        a.eq(mid(&rows[0]), json!(["할 일", "초안 쓰기"]), "목록 기호를 떼고 할 일로 푼다");
        a.ok(rows[0][3].as_str().unwrap().contains("+engram"), format!("풀이에 프로젝트: {}", rows[0][3]));
        a.eq(mid(&rows[1]), json!(["일정", "원장님 미팅"]), "일정");
        a.ok(rows[1][3].as_str().unwrap().contains("15:00"), format!("풀이에 시각: {}", rows[1][3]));
        a.eq(mid(&rows[2]), json!(["메모", "떠오른 생각"]), "메모");
        a.eq(mid(&rows[3]), json!(["할 일", "그냥 적은 줄"]), "종류가 없으면 할 일");
        a.eq(rows[4].clone(), json!(["bad", "?", "커피는 오후에", "[기억]은 여기서 넣지 못하는 종류예요"]), "모르는 종류");
        a.eq(rows[5][0].clone(), json!("bad"), "제목 없는 할 일");
        a.eq(rows[6][0].clone(), json!(""), "없는 프로젝트는 보내 봐야 안다");
        a.eq(p.text(".qadd form.many .parse"), "5줄을 넣을 수 있어요 | 2줄은 형식이 맞지 않아요".to_owned(), "넣을 줄과 못 읽은 줄 수");
        a.eq(p.text(".qadd form.many button[type=submit]"), "5줄 추가".to_owned(), "단추에 줄 수");
        a.eq(p.eval("document.documentElement.scrollWidth <= innerWidth"), json!(true), "옆으로 넘치지 않는다");
        shot(&mut p, &format!("{w}-미리보기"));
        a.check(&mut c, format!("{w}: 붙여 넣은 줄을 줄마다 풀어 보인다"));

        // ── 추가: 맞는 줄을 차례대로. 들어간 줄은 칸에서 지우고, 못 읽은 줄과 거절된 줄은 남는다
        let mut a = Asserts::default();
        p.click(".qadd form.many button[type=submit]");
        p.wait_for("document.querySelector('.qadd form.many .said')?.textContent.startsWith('4줄을 넣었어요.')");
        let s = sent.borrow().clone();
        a.eq(
            json!(s.iter().map(|x| x["op"].clone()).collect::<Vec<_>>()),
            json!(["add", "event", "note", "add", "add"]),
            "차례대로 보낸다",
        );
        a.eq(s[0]["title"].clone(), json!("초안 쓰기"), "할 일 제목");
        a.eq(s[0]["project"].clone(), json!("engram"), "할 일 프로젝트");
        a.ok(s[0]["day"].as_str().is_some_and(|d| d > day.as_str()), format!("내일로: {} > {day}", s[0]["day"]));
        a.eq(
            (s[1]["title"].clone(), s[1]["starts_at"].clone(), s[1]["day"].clone()),
            (json!("원장님 미팅"), json!("15:00"), json!(day)),
            "일정",
        );
        a.eq((s[2]["log"].clone(), s[2]["tags"].clone()), (json!("떠오른 생각"), json!(["메모"])), "메모는 메모 태그");
        a.eq((s[3]["title"].clone(), s[3]["day"].clone()), (json!("그냥 적은 줄"), json!(day)), "날짜 없는 할 일은 그 날");
        let ids: std::collections::HashSet<_> = s.iter().map(|x| x["request_id"].as_str().unwrap().to_owned()).collect();
        a.eq(ids.len(), 5, "줄마다 다른 request_id");
        a.eq(p.value(AREA), "[기억] 커피는 오후에\n[할 일] +engram\n[할 일] 없는 곳 일 +없는곳".to_owned(), "남는 줄만 칸에");
        let rows = p.eval(ROWS);
        a.eq(rows[2][0].clone(), json!("bad"), "거절된 줄도 표시");
        a.ok(rows[2][3].as_str().unwrap().contains("'없는곳' 프로젝트가 없어요"), format!("거절 까닭: {}", rows[2][3]));
        a.ok(p.text(".qadd form.many .said").contains("1줄은 넣지 못했어요"), "못 넣은 줄 수");

        // 고쳐서 다시 누르면 그 줄만 보낸다. 거절된 줄의 번호는 그대로 다시 쓴다
        let first = s[4]["request_id"].clone();
        sent.borrow_mut().clear();
        p.fill(AREA, "[할 일] 없는 곳 일 +없는곳");
        p.click(".qadd form.many button[type=submit]");
        p.wait_for("document.querySelector('.qadd form.many .said')?.textContent.includes('1줄은 넣지 못했어요')");
        a.eq(sent.borrow()[0]["request_id"].clone(), first, "같은 줄은 같은 request_id");
        p.fill(AREA, "[할 일] 있는 곳 일");
        p.click(".qadd form.many button[type=submit]");
        p.wait_for("document.querySelector('.qadd form.many .said')?.textContent === '1줄을 넣었어요.'");
        a.eq(p.value(AREA), String::new(), "다 넣으면 칸이 빈다");
        a.ok(!p.visible(".qadd form.many table"), "표도 숨는다");
        shot(&mut p, &format!("{w}-넣음"));
        a.eq(json!(p.errors(&["Failed to load resource"])), json!([]), "스크립트 오류 없음");
        a.check(&mut c, format!("{w}: 한 번에 넣고 못 넣은 줄은 남긴다"));
    }
}
