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
row("data", "<p><a href=\"data:text/html,hi\">링크</a></p>");
row("tabjs", "<p><a href=\"java\tscript:alert(1)\">탭우회</a></p>");
row("label", "<p><a href=\"https://a.b/c\">글]주입(x)</a></p>");
row("space", "<p><a href=\"https://a.b/a b\">공백주소</a></p>");
row("angles", "<p><a href=\"https://a.b/c<d>\">글</a></p>");
row("https", "<p><a href=\"HTTPS://a.b/c\">글</a></p>");
row("emptya", "<p>앞<a href=\"https://a.b/c\"></a>뒤</p>");
row("gap", "<p>안녕<strong> 세상 </strong>끝</p>");
row("emgap", "<p>안녕<em> 기울 </em>끝</p>");
row("lip", "<ul><li><p>첫 줄</p><p>둘째 줄</p></li></ul>");
row("divul", "<ul><li><p>항목</p><div><ul><li>하위</li></ul></div></li></ul>");
row("olnest", "<ol><li>하나<ol><li>둘</li></ol></li></ol>");
row("ticks", "<p><code>a `b` c</code></p>");
row("fence", "<pre><code class=\"language-js\">let a = ```;</code></pre>");
row("pipe", "<table><tr><th>이름</th><th>값</th></tr><tr><td>가|나</td><td>1</td></tr></table>");
row("noscript", "<p>앞</p><noscript>숨김</noscript><p>뒤</p>");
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
const meta = paste({base: "기존", a: 0, b: 2, "text/plain": "2026-12-08 | 홍길동 | 조회 100", "text/html": "<h1>제목</h1><p>본문</p>"});
out.push(["meta", meta[0], meta[1]]);
const crumb = paste({base: "기존", a: 0, b: 2, "text/plain": "홈 | 뉴스 | 경제", "text/html": "<p><a href=\"https://a.b/c\">경제</a></p>"});
out.push(["crumb", crumb[0], crumb[1]]);
const one = paste({base: "기존", a: 0, b: 2, "text/plain": "1. 첫 번째 이유", "text/html": "<p><strong>굵게</strong></p>"});
out.push(["one", one[0], one[1]]);
const eqmd = paste({base: "기존", a: 0, b: 2, "text/plain": "a == b == c", "text/html": "<p><strong>같음</strong></p>"});
out.push(["eqmd", eqmd[0], eqmd[1]]);
const lists = paste({base: "기존", "text/plain": "1. 하나\n2. 둘", "text/html": "<p>1. 하나</p><p>2. 둘</p>"});
out.push(["lists", lists[0], lists[1]]);
const olhtml = paste({base: "기존", a: 0, b: 2, "text/plain": "1. 하나\n2. 둘", "text/html": "<ol><li>하나</li><li>둘</li></ol>"});
out.push(["olhtml", olhtml[0], olhtml[1]]);
const img = paste({base: "기존", "text/html": "<img src=\"https://a.b/c.png\" alt=\"그림\">", "text/plain": "그림"});
out.push(["img", img[0], img[1]]);
const css = paste({base: "기존", "text/html": "<style>p{}</style>", "text/plain": "보이는 글"});
out.push(["css", css[0], css[1]]);
const crlf = paste({"text/plain": "a\r\nb\r\n", "vscode-editor-data": "{\"mode\":\"js\"}"});
out.push(["crlf", crlf[0], crlf[1]]);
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
            ["data", "링크", true],
            ["tabjs", "탭우회", true],
            ["label", "[글)주입(x)](https://a.b/c)", true],
            ["space", "[공백주소](https://a.b/a%20b)", true],
            ["angles", "[글](https://a.b/c%3Cd%3E)", true],
            ["https", "[글](HTTPS://a.b/c)", true],
            ["emptya", "앞뒤", true],
            ["gap", "안녕 **세상** 끝", true],
            ["emgap", "안녕 *기울* 끝", true],
            ["lip", "- 첫 줄\n  둘째 줄", true],
            ["divul", "- 항목\n  - 하위", true],
            ["olnest", "1. 하나\n   1. 둘", true],
            ["ticks", "`` a `b` c ``", true],
            ["fence", "````js\nlet a = ```;\n````", true],
            ["pipe", "| 이름 | 값 |\n| --- | --- |\n| 가\\|나 | 1 |", true],
            ["noscript", "앞\n\n뒤", true],
            ["keep", "기존", false],
            ["script", "기존", true],
            ["vscode", "```rust\nfn main() {}\n```", true],
            ["mdmode", "기존", false],
            ["broken", "안녕", true],
            ["plain", "기존", false],
            ["meta", "# 제목\n\n본문", true],
            ["crumb", "[경제](https://a.b/c)", true],
            ["one", "**굵게**", true],
            ["eqmd", "**같음**", true],
            ["lists", "기존", false],
            ["olhtml", "1. 하나\n2. 둘", true],
            ["img", "기존", false],
            ["css", "기존", false],
            ["crlf", "```js\na\nb\n```", true],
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
  ["nokey", ...hit(undefined, 0, 3)],
  ["twice", ...(() => { ta.value = "가나다"; ta.setSelectionRange(0, 3); fire("keydown", ta, {key: "*"}); const ev = fire("keydown", ta, {key: "*"}); return [ta.value, ev.defaultPrevented, ta.selectionStart, ta.selectionEnd]; })()],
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
            ["nokey", "가나다", false, 0, 3],
            ["twice", "가나다", true, 0, 3],
        ])
    );
}

const BLOCKS: &str = r##"
const ta = [...document.querySelectorAll("textarea")].find(t => t.getAttribute("name") === "body" && t.closest("form.iedit"));
if (!ta || !ta.setSelectionRange) throw new Error("본문 칸 없음");
const clip = m => ({files: [], getData: t => m[t] ?? ""});
const paste = m => {
  ta.value = m.base ?? "";
  ta.setSelectionRange(m.a ?? 0, m.b ?? 0);
  const ev = fire("paste", ta, {clipboardData: clip(m)});
  return [ta.value, ev.defaultPrevented];
};
const html = fragment => paste({"text/html": fragment, "text/plain": "글"});
const row = (name, fragment) => { const g = html(fragment); return [name, g[0], g[1]]; };
const tbl = paste({base: "기존", "text/plain": "| 가 | 나 |\n| --- | --- |\n| 1 | 2 |", "text/html": "<p>다른</p>"});
return [
  row("lbrack", "<p><a href=\"https://a.b/c\">글[주입]</a></p>"),
  row("lipre", "<ul><li>설명<pre><code>let a = 1;\nlet b = 2;</code></pre></li></ul>"),
  row("litable", "<ul><li>표<table><tr><th>이름</th><th>값</th></tr><tr><td>가</td><td>1</td></tr></table></li></ul>"),
  row("lih2", "<ul><li><h2>소제목</h2></li></ul>"),
  ["tblmd", tbl[0], tbl[1]],
];
"##;

#[test]
fn list_blocks_keep_their_syntax_and_link_labels_use_parens() {
    let out = scene(BLOCKS);
    assert_eq!(
        out,
        json!([
            ["lbrack", "[글(주입)](https://a.b/c)", true],
            ["lipre", "- 설명\n  ```\n  let a = 1;\n  let b = 2;\n  ```", true],
            ["litable", "- 표\n  | 이름 | 값 |\n  | --- | --- |\n  | 가 | 1 |", true],
            ["lih2", "- ## 소제목", true],
            ["tblmd", "기존", false],
        ])
    );
}

#[test]
fn image_file_paste_beats_html() {
    let out = scene(
        r##"
const ta = [...document.querySelectorAll("textarea")].find(t => t.getAttribute("name") === "body" && t.closest("form.iedit"));
if (!ta) throw new Error("본문 칸 없음");
ta.value = "기존";
ta.setSelectionRange(0, 0);
const file = {type: "image/png", size: 8, name: "a.png"};
const ev = fire("paste", ta, {clipboardData: {files: [file], getData: t => t === "text/html" ? "<p><strong>굵게</strong></p><img src=\"https://a.b/c.png\">" : ""}});
return [ta.value, ev.defaultPrevented];
"##,
    );
    assert_eq!(out, json!(["![올리는 중 1...]()기존", true]));
}
