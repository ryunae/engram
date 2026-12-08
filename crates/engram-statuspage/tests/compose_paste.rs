//! 글 칸에 웹 글을 붙이면 마크다운이 되고, 고른 글 위에서 표시 글자를 치면 그 글자를 감싼다.
//! 가짜 DOM 하네스(`common/editor_dom.js`)가 화면이 그린 할 일 페이지의 스크립트를 Chrome 빈 탭에서 돌린다.

mod common;

use common::board3::task_page_routes;
use common::editor_dom::scene_with;
use engram_testkit::{Value, json};

fn scene(scenario: &str) -> Value {
    scene_with("/item/12", task_page_routes(json!({})), scenario, Value::Null, json!({}))
}

const PASTE: &str = r##"
const ta = [...document.querySelectorAll("textarea")].find(t => t.getAttribute("name") === "body" && t.closest("form.iedit"));
if (!ta || !ta.setSelectionRange) throw new Error("본문 칸 없음");
const clip = m => ({files: [], getData: t => m[t] ?? ""});
const paste = m => {
  ta.value = m.base ?? "";
  ta.setSelectionRange(m.a ?? 0, m.b ?? 0);
  const ev = fire("paste", ta, {clipboardData: clip(m)});
  return [ta.value, ev.defaultPrevented];
};
const out = [];
const html = (fragment) => paste({"text/html": fragment, "text/plain": "글"});
const row = (name, fragment) => { const g = html(fragment); out.push([name, g[0], g[1]]); };
row("h1", "<h1>제목</h1>");
row("h2", "<h2>절</h2>");
row("strong", "<p>안녕 <strong>세상</strong></p>");
row("em", "<p><em>기울임</em></p>");
row("bi", "<p><b>굵</b> <i>기</i></p>");
row("link", "<p><a href=\"https://a.b/c\">글</a></p>");
row("js", "<p><a href=\"javascript:alert(1)\">글</a></p>");
row("click", "<p><a href=\"https://a.b/c\" onclick=\"alert(1)\">글</a></p>");
row("ul", "<ul><li>가<ul><li>나</li></ul></li><li>다</li></ul>");
row("ol", "<ol><li>하나</li><li>둘</li></ol>");
row("code", "<p>식 <code>a+b</code> 끝</p>");
row("pre", "<pre><code class=\"language-js\">let a = 1;</code></pre>");
row("quote", "<blockquote><p>말</p></blockquote>");
row("table", "<table><tr><th>이름</th><th>값</th></tr><tr><td>가</td><td>1</td></tr></table>");
row("blocks", "<h1>제목</h1><p>본문</p>");
row("span", "<span>앞 <strong>뒤</strong></span>");
row("drop", "<p>앞<script>alert(1)</script>뒤</p><style>p{}</style><div onclick=\"x\">본문</div>");
const keep = paste({base: "기존", "text/html": "<h1>제목</h1>", "text/plain": "# 제목\n\n**굵게**"});
out.push(["keep", keep[0], keep[1]]);
const script = paste({base: "기존", "text/html": "<script>alert(1)</script>", "text/plain": "alert(1)"});
out.push(["script", script[0], script[1]]);
const vs = paste({"text/plain": "fn main() {}", "vscode-editor-data": "{\"mode\":\"rust\"}"});
out.push(["vscode", vs[0], vs[1]]);
const mdmode = paste({base: "기존", "text/html": "<h1>다른</h1>", "text/plain": "# 제목", "vscode-editor-data": "{\"mode\":\"markdown\"}"});
out.push(["mdmode", mdmode[0], mdmode[1]]);
const broken = paste({"text/html": "<p>안녕</p>", "text/plain": "안녕", "vscode-editor-data": "not-json"});
out.push(["broken", broken[0], broken[1]]);
const plain = paste({base: "기존", "text/plain": "그냥 글"});
out.push(["plain", plain[0], plain[1]]);
const link = (name, value, a, b) => { const g = paste({base: value, a, b, "text/plain": "https://a.b/c"}); out.push([name, g[0], g[1]]); };
link("inner", "**굵게**", 2, 4);
link("cut", "**굵게**", 1, 4);
link("open", "**굵게**", 0, 4);
link("whole", "**굵게**", 0, 6);
link("star", "*기울임*", 1, 4);
link("star-open", "*기울임*", 0, 4);
link("word", "여기 글 보기", 3, 4);
return out;
"##;

#[test]
fn html_paste_becomes_markdown_and_half_a_marker_is_not_a_link() {
    let out = scene(PASTE);
    assert_eq!(
        out,
        json!([
            ["h1", "# 제목", true],
            ["h2", "## 절", true],
            ["strong", "안녕 **세상**", true],
            ["em", "*기울임*", true],
            ["bi", "**굵** *기*", true],
            ["link", "[글](https://a.b/c)", true],
            ["js", "글", true],
            ["click", "[글](https://a.b/c)", true],
            ["ul", "- 가\n  - 나\n- 다", true],
            ["ol", "1. 하나\n2. 둘", true],
            ["code", "식 `a+b` 끝", true],
            ["pre", "```js\nlet a = 1;\n```", true],
            ["quote", "> 말", true],
            ["table", "| 이름 | 값 |\n| --- | --- |\n| 가 | 1 |", true],
            ["blocks", "# 제목\n\n본문", true],
            ["span", "앞 **뒤**", true],
            ["drop", "앞뒤\n\n본문", true],
            ["keep", "기존", false],
            ["script", "기존", true],
            ["vscode", "```rust\nfn main() {}\n```", true],
            ["mdmode", "기존", false],
            ["broken", "안녕", true],
            ["plain", "기존", false],
            ["inner", "**[굵게](https://a.b/c)**", true],
            ["cut", "**굵게**", false],
            ["open", "**굵게**", false],
            ["whole", "[**굵게**](https://a.b/c)", true],
            ["star", "*[기울임](https://a.b/c)*", true],
            ["star-open", "*기울임*", false],
            ["word", "여기 [글](https://a.b/c) 보기", true],
        ])
    );
}

const WRAP: &str = r##"
const ta = [...document.querySelectorAll("textarea")].find(t => t.getAttribute("name") === "body" && t.closest("form.iedit"));
if (!ta || !ta.setSelectionRange) throw new Error("본문 칸 없음");
const hit = (key, a, b, extra) => {
  ta.value = "가나다";
  ta.setSelectionRange(a, b);
  const ev = fire("keydown", ta, Object.assign({key}, extra || {}));
  return [ta.value, ev.defaultPrevented, ta.selectionStart, ta.selectionEnd];
};
return [
  ["star", ...hit("*", 0, 3)],
  ["under", ...hit("_", 0, 3)],
  ["code", ...hit("`", 0, 3)],
  ["tilde", ...hit("~", 0, 3)],
  ["eq", ...hit("=", 0, 3)],
  ["empty", ...hit("*", 1, 1)],
  ["ime", ...hit("*", 0, 3, {isComposing: true})],
  ["meta", ...hit("*", 0, 3, {metaKey: true})],
];
"##;

#[test]
fn typed_marker_wraps_the_selection() {
    let out = scene(WRAP);
    assert_eq!(
        out,
        json!([
            ["star", "*가나다*", true, 1, 4],
            ["under", "_가나다_", true, 1, 4],
            ["code", "`가나다`", true, 1, 4],
            ["tilde", "~가나다~", true, 1, 4],
            ["eq", "=가나다=", true, 1, 4],
            ["empty", "가나다", false, 1, 1],
            ["ime", "가나다", false, 0, 3],
            ["meta", "가나다", false, 0, 3],
        ])
    );
}
