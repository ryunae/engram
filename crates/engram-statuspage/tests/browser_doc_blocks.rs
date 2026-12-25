//! 노트 본문의 꾸민 블록(2026-11-22, 크래프트식 노트 편집기 3단계). 마크다운으로 적은 알림 상자(`> [!tip] 제목`),
//! 접는 문단(`> [!note]- 제목`), 한 줄에 홀로 있는 `[[이름]]` 카드를 브라우저가 상자로 그린다.
//! 접는 문단의 제목을 누르면 펼치기만 하고 쓰는 칸은 열지 않는다. 상자 안 글을 누르면 누른 줄에서 쓰는 칸이 열린다.

mod common;

use common::board::*;
use common::with;
use engram_testkit::browser::{Answer, Asserts, Req, View};
use engram_testkit::{Checks, json};

const BODY: &str = "첫 문단\n\n> [!tip] 팁 제목\n> 상자 안 글\n\n> [!warning]- 접은 제목\n> 숨은 글\n\n[[위키 B]]\n\n끝 문단";

const STATE: &str = r#"(() => {
  const q = s => document.querySelector(s), bg = s => getComputedStyle(q(s)).backgroundColor;
  const card = q('.val.md .wcard a');
  return {tip: bg('.val.md .co-tip') !== 'rgba(0, 0, 0, 0)', warn: bg('.val.md details.co-warn') !== bg('.val.md .co-tip'),
    closed: !q('.val.md details.co').open && !q('.val.md details.co p').checkVisibility(), card: card.getAttribute('href'), flex: getComputedStyle(card).display,
    tall: card.getBoundingClientRect().height >= 32, editing: !q('form.iedit textarea[name=body]').hidden};
})()"#;

#[test]
fn styled_blocks_draw_and_fold() {
    let link = json!({"id": 150, "kind": "related", "label": "관련", "props": {}, "item": {"id": 50, "kind": "note", "title": "위키 B", "status": "active"}});
    let note = with(&said(), json!({"project_id": null, "body_parts": 1, "body_part": 1, "body": BODY}));
    let routes = board().set("/item?id=42", note).set("/links?id=42", json!({"out": [link], "in": []}));
    let html = Web::start(routes).body("/item/42");
    let mut c = Checks::new("browser_doc_blocks.rs");
    let mut b = common::browser();
    for view in [View::new(1280, 800), View::new(390, 760).phone()] {
        let mut p = b.page(view, |r: &Req| match r.pathname() {
            "/item/42" => Answer::html(&html, ""),
            "/edit" => Answer::json(200, &json!({"ok": true})),
            _ => Answer::Abort,
        });
        p.goto("http://engram.test/item/42");
        p.wait_shown(".val.md .wcard");

        let mut a = Asserts::default();
        let got = p.eval(STATE);
        a.eq(got["tip"].clone(), json!(true), "알림 상자에 바탕색");
        a.eq(got["warn"].clone(), json!(true), "주의 상자는 팁과 색이 다르다");
        a.eq(got["closed"].clone(), json!(true), "- 로 적은 접는 문단은 닫혀 있다");
        a.eq(got["card"].clone(), json!("/item/50"), "홀로 있는 [[이름]] 은 그 노트로 가는 카드");
        a.eq(got["flex"].clone(), json!("flex"), "카드는 한 줄 상자");
        a.eq(got["tall"].clone(), json!(true), "카드는 누르기 쉬운 높이");
        a.eq(got["editing"].clone(), json!(false), "처음엔 읽는 모양");
        a.check(&mut c, "꾸민 블록을 상자로 그린다");

        let mut a = Asserts::default();
        p.click(".val.md details.co>summary");
        let got = p.eval(STATE);
        a.eq(p.eval("document.querySelector('.val.md details.co').open"), json!(true), "제목을 누르면 펼친다");
        a.eq(got["editing"].clone(), json!(false), "펼치기만 하고 쓰는 칸은 열지 않는다");
        p.click(".val.md .co-tip>p:last-child");
        p.wait_shown("form.iedit textarea[name=body]");
        let line = "(() => { const t = document.querySelector('form.iedit textarea[name=body]'); const s = t.value.lastIndexOf('\\n', t.selectionStart - 1) + 1; return t.value.slice(s, t.value.indexOf('\\n', s)); })()";
        a.eq(p.eval(line), json!("> 상자 안 글"), "상자 안 글을 누르면 그 줄에서 연다");
        a.eq(json!(p.errors(&["Failed to load resource"])), json!([]), "스크립트 오류 없음");
        a.check(&mut c, "접는 문단은 눌러서 펼치고 상자는 눌러서 고친다");
    }
}

/// `BOXES_SHOTS=<폴더>` 면 그 순간의 화면을 png 로 남긴다(PR 에 붙이는 캡처).
fn shot(p: &mut engram_testkit::browser::Page<'_>, name: &str) {
    let Ok(dir) = std::env::var("BOXES_SHOTS") else { return };
    use base64::Engine;
    let v = p.call("Page.captureScreenshot", json!({"format": "png", "captureBeyondViewport": true}));
    let png = base64::engine::general_purpose::STANDARD.decode(v["data"].as_str().unwrap()).unwrap();
    std::fs::write(format!("{dir}/{name}.png"), png).unwrap();
}

const BOXES: &str = "> [!stats] 이번 주\n> - **4** 전체\n> - **2** 진행\n> - **25%** 완료\n\n> [!cols]\n> 왼쪽 단의 글이에요. 길어지면 이 단 안에서 줄이 바뀌어요.\n> ---\n> - 오른쪽 하나\n> - 오른쪽 둘\n\n> [!cards] 메뉴\n> - **아메리카노** 진하게\n> - **라떼** 우유 많이\n> - **아주아주긴이름의음료를적으면어떻게되는지보는카드** 설명\n\n> [!steps]\n> 1. 견적서 보내기\n> 2. 시안 확인\n> 3. 계약서 서명\n\n> [!board] 상태\n> | 할 일 | 상태 | 누구 |\n> |---|---|---|\n> | 견적서 보내기 | 할 일 | 가 |\n> | 시안 확인 | 진행 | 나 |\n> | 계약서 서명 | 진행 |  |\n> | 킥오프 | 완료 | 가 |\n\n> [!gallery]\n> | 이름 | 값 |\n> |---|---|\n> | 아메리카노 | 4,500 |\n> | 라떼 | 5,000 |\n> | ![그림만](/img/1) |  |";

/// 상자 넷의 자리. `root` 는 본문(`.md`)을 고르는 말이다. 노트 화면과 공유 화면이 같은 값을 내야 한다.
const BOX_LOOK: &str = r#"(root => {
  const all = s => [...document.querySelectorAll(root + ' ' + s)], r = e => e.getBoundingClientRect();
  const rows = es => new Set(es.map(e => Math.round(r(e).top))).size;
  const inside = all('.bx, .bx li, .bx-row>div, .bx-lane').every(e => r(e).left >= 0 && r(e).right <= innerWidth + 0.5 && r(e).width > 0);
  const num = all('.bx-stats li strong')[0], dot = getComputedStyle(all('.bx-steps li')[0], '::before');
  return {wide: document.documentElement.scrollWidth <= innerWidth, inside, boxes: all('.bx').length,
    stats: rows(all('.bx-stats li')), big: parseFloat(getComputedStyle(num).fontSize) >= 20 && getComputedStyle(num).display === 'block',
    cols: rows(all('.bx-row>div')), cards: rows(all('.bx-cards:not(.bx-gallery) li')), card: getComputedStyle(all('.bx-cards li')[0]).borderTopWidth,
    lanes: all('.bx-lane').length, lane_rows: rows(all('.bx-lane')), in_lane: all('.bx-lane').map(e => e.querySelectorAll('li').length), gallery: rows(all('.bx-gallery li').slice(0, 2)),
    pics: all('.bx-gallery li').map(e => e.querySelectorAll('img').length + ':' + e.querySelectorAll('strong').length),
    steps: rows(all('.bx-steps li')), dot: dot.content, bullets: all('.bx>ul, .bx>ol').every(e => getComputedStyle(e).listStyleType === 'none')};
})"#;

#[test]
fn layout_boxes_draw_the_same_on_note_and_share() {
    let note = with(&said(), json!({"project_id": null, "body_parts": 1, "body_part": 1, "body": BOXES}));
    let html = Web::start(board().set("/item?id=42", note).set("/links?id=42", no_links())).body("/item/42");
    let share_css = format!("{}{}", include_str!("../../../engram/static/tokens.css"), include_str!("../../engram-share/assets/share.css"));
    let mut c = Checks::new("browser_doc_blocks.rs");
    let mut b = common::browser();
    for (view, at, phone) in [(View::new(1280, 800), "1280", false), (View::new(390, 760).phone(), "390", true)] {
        let mut drawn = String::new();
        for (page, root) in [("note", ".val.md"), ("share", "article.md")] {
            // 공유 화면은 노트 화면이 그린 본문 HTML 을 공유 쪽 모양(tokens.css + share.css)에 얹어 본다. 변환기는 두 서버가 같은 것을 쓴다
            let body = if page == "note" {
                html.clone()
            } else {
                format!(
                    "<!doctype html><meta name=\"viewport\" content=\"width=device-width, initial-scale=1\"><style>{share_css}</style><main class=\"share\"><article class=\"md\">{drawn}</article></main>"
                )
            };
            let mut p = b.page(view.clone(), |r: &Req| if r.pathname() == "/look" { Answer::html(&body, "") } else { Answer::Abort });
            p.goto("http://engram.test/look");
            p.wait_shown(&format!("{root} .bx-steps"));
            let got = p.eval(&format!("{BOX_LOOK}({})", json!(root)));
            let mut a = Asserts::default();
            a.eq(got["boxes"].clone(), json!(6), "상자 넷과 표 보기 둘");
            a.eq(got["wide"].clone(), json!(true), "가로로 넘치지 않는다");
            a.eq(got["inside"].clone(), json!(true), "상자와 칸이 화면 안");
            a.eq(got["stats"].clone(), json!(1), "숫자 칸 셋은 한 줄");
            a.eq(got["big"].clone(), json!(true), "숫자는 크게, 이름은 그 아래");
            a.eq(got["cols"].clone(), json!(if phone { 2 } else { 1 }), "단은 넓으면 나란히, 폰에서는 위아래");
            a.eq(got["cards"].clone(), json!(if phone { 2 } else { 1 }), "카드는 넓으면 한 줄, 폰에서는 두 줄");
            a.eq(got["card"].clone(), json!("1px"), "카드에 테두리");
            a.eq(got["steps"].clone(), json!(3), "단계는 위에서 아래로");
            a.eq(got["dot"].clone(), json!("counter(bx)"), "단계마다 번호 동그라미");
            a.eq(got["bullets"].clone(), json!(true), "상자 안 목록에는 점이 없다");
            a.eq(got["in_lane"].clone(), json!([1, 2, 1]), "보드는 상태 값마다 한 줄기, 줄기 안에 그 줄들");
            a.eq(got["lane_rows"].clone(), json!(if phone { 2 } else { 1 }), "줄기는 넓으면 나란히, 폰에서는 줄을 바꾼다");
            a.eq(got["gallery"].clone(), json!(1), "카드로 보는 표의 두 줄은 카드 둘로 나란히");
            a.eq(got["pics"].clone(), json!(["0:1", "0:1", "1:0"]), "그림만 있는 줄은 그림 하나, 빈 제목 없음");
            a.eq(json!(p.errors(&["Failed to load resource"])), json!([]), "스크립트 오류 없음");
            a.check(&mut c, format!("{at} {page}: 배치 상자 넷"));
            shot(&mut p, &format!("boxes-{at}-{page}"));
            if page == "note" {
                drawn = p.eval(&format!("document.querySelector({}).innerHTML", json!(root))).as_str().unwrap_or("").to_owned();
            }
        }
    }
}
