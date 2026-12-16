//! 같은 노트 본문(`.md`)을 화면의 여러 자리에 넣고 실제 Chrome 이 계산한 모양을 견준다(2026-11-23).
//! 카드 규칙(`.card a`, `.card details>summary`, `:is(.card,.card details)>ul`)과 편집 폼 규칙(`.editor button` 등)이
//! 본문 안까지 닿아 카드 안 링크가 그냥 글자처럼 보이고, 접는 문단 속 목록 글머리가 사라지고 줄마다 밑줄이 생겼다.
//! 틀 규칙은 이제 `:not(:where(.md *))` 로 본문을 비켜 간다(`md_scope.rs` 가 CSS 를 읽어 지킨다).
//!
//! 자리: 틀 없는 본문(기준), 대시보드 카드의 노트 줄, 시트 안 할 일 줄 편집기(`li.ed`)의 미리보기, 문서형 노트의
//! 읽기 모양(`.sheet.doc>.md`), 문서형 노트의 고치는 칸(`form.iedit.doc .val.md`).

mod common;

use common::Calls;
use common::board::*;
use engram_testkit::browser::{Answer, Asserts, Req, View};
use engram_testkit::{Checks, json};

const TEXT: &str = "[바깥 링크](https://a.b) 를 보세요.\n\n- 첫째 항목은 조금 길게 써서 줄 폭을 봅니다\n- 둘째 항목\n- [ ] 할 일 상자\n\n> [!note]- 접는 문단\n> - 안쪽 하나\n> - 안쪽 둘\n\n```\ncode\n```";

/// 다섯 자리에 같은 본문을 넣는다. 줄 편집기는 틀(`#editor`)을 찍어 넣고 본문 칸에 들어가 미리보기 칸을 만든 뒤
/// 그 칸에 본문을 넣어 보인다(미리보기 요청을 거치지 않는다).
fn setup(html: &str) -> String {
    format!(
        r#"(() => {{
  const H = {html}, main = document.querySelector('main');
  const add = (s) => {{ const d = document.createElement('div'); d.innerHTML = s; const el = d.firstElementChild; main.append(el); return el; }};
  add(`<div class="md" data-at="bare">${{H}}</div>`);
  add(`<section class="card note"><h2>노트</h2><ul><li><a href="/item/1">제목</a> <span class="m">오늘</span><div class="md" data-at="card">${{H}}</div></li></ul></section>`);
  const sheet = add(`<div class="sheet"><ul class="log"></ul></div>`);
  const li = document.createElement('li');
  li.className = 'ed';
  li.append(document.querySelector('#editor').content.cloneNode(true));
  sheet.querySelector('ul.log').append(li);
  li.querySelector('fieldset').disabled = false;
  const t = li.querySelector('textarea');
  t.focus();
  const pv = li.querySelector('.pv');
  pv.innerHTML = H; pv.hidden = false; t.hidden = true; pv.dataset.at = 'row editor';
  add(`<div class="sheet doc"><div class="md" data-at="doc read">${{H}}</div></div>`);
  add(`<div class="sheet doc"><form class="iedit doc fields"><div class="docbody"><div class="val md" data-at="doc edit" tabindex="0" role="button">${{H}}</div></div></form></div>`);
  for (const d of document.querySelectorAll('.md details')) d.open = true;
  return [...document.querySelectorAll('[data-at]')].map(e => e.dataset.at);
}})()"#,
        html = json!(html)
    )
}

/// 자리마다 링크·목록·접는 문단·할 일 상자·코드 복사 단추의 계산된 모양. 글자 크기는 자리마다 다르므로
/// (문서는 읽기 크기, 고치는 칸은 입력 크기) 여백은 글자 크기에 대한 비로 잰다.
const SHAPE: &str = r#"(() => {
  const out = {};
  for (const md of document.querySelectorAll('[data-at]')) {
    const q = s => md.querySelector(s), cs = s => getComputedStyle(q(s)), w = md.getBoundingClientRect().width;
    const ul = q(':scope>ul'), li = ul.querySelector('li'), d = q('details.co'), inner = d.querySelector('ul');
    const box = q('li.task input'), cpy = q('.cpy');
    const em = el => Math.round(parseFloat(getComputedStyle(el).marginTop) / parseFloat(getComputedStyle(el).fontSize) * 100) / 100;
    out[md.dataset.at] = {
      link: [cs(':scope>p a').color, cs(':scope>p a').textDecorationLine],
      list: [getComputedStyle(ul).listStyleType, getComputedStyle(li).display, getComputedStyle(li).borderBottomWidth],
      wide: li.getBoundingClientRect().width > w * 0.7,
      fold: [em(d), getComputedStyle(d.querySelector('summary')).fontWeight, getComputedStyle(d.querySelector('summary')).listStyleType],
      inner: [getComputedStyle(inner).listStyleType, getComputedStyle(inner.querySelector('li')).borderBottomWidth],
      box: box.getBoundingClientRect().width < 32,
      copy: cpy ? [getComputedStyle(cpy).backgroundColor !== 'rgba(0, 0, 0, 0)', getComputedStyle(cpy).position] : null,
      fits: cpy ? (() => { const c = cpy.getBoundingClientRect(), b = cpy.parentElement.getBoundingClientRect();
        return c.top >= b.top && c.bottom <= b.bottom + 0.5 && parseFloat(getComputedStyle(cpy.previousElementSibling).paddingRight) >= c.width; })() : null,
    };
  }
  return out;
})()"#;

#[test]
fn note_body_looks_the_same_in_every_place() {
    let body = Calls::new().ok("mdhtml.render", json!([TEXT, null, false])).as_str().unwrap().to_owned();
    let html = Web::start(board()).body("/");
    let mut c = Checks::new("browser_md_places.rs");
    let mut b = common::browser();
    for view in [View::new(1440, 900), View::new(390, 844)] {
        let html = html.clone();
        let mut p = b.page(view, move |r: &Req| match r.pathname() {
            _ if r.navigation => Answer::html(&html, ""),
            _ => Answer::Abort,
        });
        p.goto("http://engram.test/");
        p.wait_shown("main");
        let mut a = Asserts::default();
        a.eq(p.eval(&setup(&body)), json!(["bare", "card", "row editor", "doc read", "doc edit"]), "다섯 자리에 본문을 넣었다");
        // 코드 「복사」 단추는 본문이 바뀐 뒤 화면 JS 가 단다
        p.wait_for("document.querySelectorAll('[data-at] .cpy').length === 5");
        let got = p.eval(SHAPE);
        let bare = got["bare"].clone();
        a.eq(bare["link"][1].clone(), json!("underline"), "기준 본문의 링크는 밑줄");
        a.eq(bare["list"].clone(), json!(["disc", "list-item", "0px"]), "기준 본문의 목록은 글머리, 줄 밑줄 없음");
        a.eq(bare["inner"].clone(), json!(["disc", "0px"]), "접는 문단 속 목록도 글머리, 줄 밑줄 없음");
        a.eq(bare["copy"].clone(), json!([true, "absolute"]), "복사 단추는 바탕이 있는 떠 있는 단추");
        a.eq(bare["fits"].clone(), json!(true), "복사 단추는 코드 칸 안에 들어가고, 칸 오른쪽에 단추 폭만큼 자리가 비어 있다");
        for at in ["card", "row editor", "doc read", "doc edit"] {
            a.eq(got[at].clone(), bare.clone(), format!("{at}: 틀 없는 본문과 같은 모양"));
        }
        // 본문 속 제목은 자리마다 그 자리 본문 글자보다 크거나 같고(# > ## > ### = 본문), 굵다. 위 여백이 아래보다 커서 아래 글에 붙는다
        let heads = p.eval(
            r#"(() => { const out = {}; for (const md of document.querySelectorAll('[data-at]')) {
  const d = document.createElement('div'); d.innerHTML = '<h3>가</h3><p>글</p><h4>나</h4><h5>다</h5><h6>라</h6>'; md.append(d);
  const px = s => parseFloat(getComputedStyle(d.querySelector(s)).fontSize), body = px('p'), h = ['h3','h4','h5','h6'].map(px);
  const cs = getComputedStyle(d.querySelector('h3'));
  out[md.dataset.at] = h[0] > h[1] && h[1] > h[2] && h[2] === h[3] && h[3] >= body && +cs.fontWeight >= 600 && parseFloat(cs.marginTop) > parseFloat(cs.marginBottom) || [body, h];
} return out; })()"#,
        );
        for at in ["bare", "card", "row editor", "doc read", "doc edit"] {
            a.eq(heads[at].clone(), json!(true), format!("{at}: 제목이 본문보다 크거나 같다"));
        }
        a.eq(json!(p.errors(&["Failed to load resource"])), json!([]), "스크립트 오류 없음");
        a.check(&mut c, "노트 본문은 카드, 줄 편집기, 시트, 문서에서 같은 모양");
    }
}
