//! 본문 마크다운 변환기(mdhtml). DB 없이 돈다.
//!
//! 변환기와 화면 함수는 `--calls` 로 부른다. 견본 파일은 `tests/md/` 에 있다.
//! 무작위 시험은 `random.Random(0)` 과 같은 난수로 3000개 글을 만든다.

mod common;

use std::path::PathBuf;
use std::time::Instant;

use common::md_check::check;
use common::{Calls, escape, nfd};
use engram_testkit::{Value, json};

const WEB: &str = " rel=\"noopener noreferrer\"";
const PAGE: &str = "<main><h1>t</h1><div class=\"md\">{}</div><p>뒤</p></main>";
const SIZE: usize = 8000;

const SUBSET: [(&str, &str); 90] = [
    ("# 하나\n## 둘 ##\n### 셋\n#### 넷\n###### 여섯", "<h3>하나</h3><h4>둘</h4><h5>셋</h5><h6>넷</h6><h6>여섯</h6>"),
    ("#태그 와 ####### 일곱", "<p>#태그 와 ####### 일곱</p>"),
    ("- 가\n* 나\n+ 다", "<ul><li>가</li><li>나</li><li>다</li></ul>"),
    ("- 가\n  - 나\n    - 다\n- 라", "<ul><li>가<ul><li>나<ul><li>다</li></ul></li></ul></li><li>라</li></ul>"),
    ("- 바깥\n\t- 탭 안쪽\n- 다시 바깥", "<ul><li>바깥<ul><li>탭 안쪽</li></ul></li><li>다시 바깥</li></ul>"),
    ("- 가\n  이어진 줄\n이어진 둘", "<ul><li>가<br>이어진 줄<br>이어진 둘</li></ul>"),
    ("- 가\n\n- 나\n\n문단", "<ul><li>가</li><li>나</li></ul><p>문단</p>"),
    ("- 가\n  ```\n  코드\n  ```", "<ul><li>가<pre><code>코드</code></pre></li></ul>"),
    (
        "1. 단계\n   ```bash\n   설치\n\n   실행\n   ```\n2. 다음\n\n뒤 문단",
        "<ol><li>단계<pre><code>설치\n\n실행</code></pre></li><li>다음</li></ol><p>뒤 문단</p>",
    ),
    ("- 가\n  ```\n  코드\n\n  더\n  ```\n- 나", "<ul><li>가<pre><code>코드\n\n더</code></pre></li><li>나</li></ul>"),
    ("- ```\n  코드\n\n  ```\n\n뒤", "<ul><li><pre><code>코드\n</code></pre></li></ul><p>뒤</p>"),
    (
        "- 가\n  - 나\n    ```\n    코드\n\n    더\n    ```\n- 다",
        "<ul><li>가<ul><li>나<pre><code>코드\n\n더</code></pre></li></ul></li><li>다</li></ul>",
    ),
    ("- 가\n    ```\n    코드\n  ```\n\n뒤 문단", "<ul><li>가<pre><code>코드</code></pre></li></ul><p>뒤 문단</p>"),
    ("- 가\n  ```\n  코드\n```\n\n뒤", "<ul><li>가<pre><code>코드</code></pre></li></ul><p>뒤</p>"),
    ("- 가\n  ```\n  코드\n  ```\n본문", "<ul><li>가<pre><code>코드</code></pre></li></ul><p>본문</p>"),
    ("- 가\n  ```\n  코드\n  ```\n  설명\n이어짐", "<ul><li>가<pre><code>코드</code></pre>설명<br>이어짐</li></ul>"),
    (
        "- 설치\n  ```bash\n  npm i\n\n## 다음 단계\n\n- [ ] 할 일\n\n**중요** 결론",
        "<ul><li>설치<pre><code>npm i</code></pre></li></ul><h4>다음 단계</h4><ul><li class=\"task\"><input type=\"checkbox\" disabled> 할 일</li></ul><p><strong>중요</strong> 결론</p>",
    ),
    (
        "1. 설치\n   ```bash\n   npm i\n2. 실행\n   npm start\n\n뒤 문단",
        "<ol><li>설치<pre><code>npm i</code></pre></li><li>실행<br>npm start</li></ol><p>뒤 문단</p>",
    ),
    ("- 설치\n  ```\n  npm i\n\n다음 문단", "<ul><li>설치<pre><code>npm i</code></pre></li></ul><p>다음 문단</p>"),
    (
        "- 가\n  - 나\n    ```\n    코드\n  - 다\n- 라",
        "<ul><li>가<ul><li>나<pre><code>코드</code></pre></li><li>다</li></ul></li><li>라</li></ul>",
    ),
    (
        "- a\n  ```\n  x\n> 인용\n# 제목\n| a |\n|---|",
        "<ul><li>a<pre><code>x</code></pre></li></ul><blockquote><p>인용</p></blockquote><h3>제목</h3><div class=\"scroll\"><table><thead><tr><th>a</th></tr></thead><tbody></tbody></table></div>",
    ),
    (
        "- ```로 감싸면 코드가 돼요\n- 둘째 항목\n\n## 제목\n문단",
        "<ul><li><pre><code></code></pre></li><li>둘째 항목</li></ul><h4>제목</h4><p>문단</p>",
    ),
    ("1. 설치\n   ```bash\n   npm i\n   npm run b", "<ol><li>설치<pre><code>npm i\nnpm run b</code></pre></li></ol>"),
    (
        "- [ ] ```bash 로 감싸기\n- [ ] 다음",
        "<ul><li class=\"task\"><input type=\"checkbox\" disabled> ```bash 로 감싸기</li><li class=\"task\"><input type=\"checkbox\" disabled> 다음</li></ul>",
    ),
    ("- 가\n1. 하나", "<ul><li>가</li></ul><ol><li>하나</li></ol>"),
    ("1. 가\n2. 나", "<ol><li>가</li><li>나</li></ol>"),
    ("7) 일곱\n0012. 열둘", "<ol start=\"7\"><li>일곱</li><li>열둘</li></ol>"),
    ("오늘은\n2026. 10. 30. 오후 3시\n1) 하나", "<p>오늘은<br>2026. 10. 30. 오후 3시</p><ol><li>하나</li></ol>"),
    ("문단\n1. 하나\n2. 둘", "<p>문단</p><ol><li>하나</li><li>둘</li></ol>"),
    ("문단\n    1. 4칸 하나\n1.\n-\n* ", "<p>문단<span class=\"in2\">1. 4칸 하나</span>1.<br>-<br>*</p>"),
    ("문단\n- [ ] 할 일", "<p>문단</p><ul><li class=\"task\"><input type=\"checkbox\" disabled> 할 일</li></ul>"),
    ("- 회의\n  2026. 10. 30. 오후 3시\n2026. 10. 31.", "<ul><li>회의<br>2026. 10. 30. 오후 3시<br>2026. 10. 31.</li></ul>"),
    ("1. 회의\n   2026. 10. 30.\n   -\n   1.", "<ol><li>회의<br>2026. 10. 30.<br>-<br>1.</li></ol>"),
    ("- 회의\n  - 안건\n2026. 10. 30.", "<ul><li>회의<ul><li>안건<br>2026. 10. 30.</li></ul></li></ul>"),
    (
        "1. 회의\n   - 안건\n2. 다음\n   1. 하나\n   2. 둘\n-",
        "<ol><li>회의<ul><li>안건</li></ul></li><li>다음<ol><li>하나</li><li>둘<br>-</li></ol></li></ol>",
    ),
    ("- 회의\n\n2026. 10. 30.", "<ul><li>회의</li></ul><ol start=\"2026\"><li>10. 30.</li></ol>"),
    ("- 가\n-", "<ul><li>가</li><li></li></ul>"),
    ("-\n   3) 셋째\n-\n이어짐", "<ul><li><ol start=\"3\"><li>셋째</li></ol></li><li></li></ul><p>이어짐</p>"),
    ("- [ ]\n이어짐", "<ul><li class=\"task\"><input type=\"checkbox\" disabled> <br>이어짐</li></ul>"),
    ("2026. 10. 30.", "<ol start=\"2026\"><li>10. 30.</li></ol>"),
    ("2026\\. 10. 30.", "<p>2026. 10. 30.</p>"),
    (
        "- [ ] 할 일\n- [x] 끝\n* [X] 끝 둘\n- [y] 아님",
        "<ul><li class=\"task\"><input type=\"checkbox\" disabled> 할 일</li><li class=\"task\"><input type=\"checkbox\" checked disabled> 끝</li><li class=\"task\"><input type=\"checkbox\" checked disabled> 끝 둘</li><li>[y] 아님</li></ul>",
    ),
    // 언어를 적은 울타리는 구문 강조가 든다(2026-12-19, hilite.rs)
    (
        "```js\nlet a = '<b>' && 1;\n```",
        "<pre><code><span class=\"hk\">let</span> a = <span class=\"hs\">&#x27;&lt;b&gt;&#x27;</span> &amp;&amp; <span class=\"hn\">1</span>;</code></pre>",
    ),
    ("~~~\n열린 채", "<pre><code>열린 채</code></pre>"),
    ("  ```\n    두 칸 남음\n  ```\n뒤", "<pre><code>  두 칸 남음</code></pre><p>뒤</p>"),
    ("````\n```\n````", "<pre><code>```</code></pre>"),
    (
        "| 가 | 나 |\n|---|:-:|\n| 1 | **2** |\n| 3 |\n| 4 | 5 | 6 |",
        "<div class=\"scroll\"><table><thead><tr><th>가</th><th>나</th></tr></thead><tbody><tr><td>1</td><td><strong>2</strong></td></tr><tr><td>3</td></tr><tr><td>4</td><td>5</td></tr></tbody></table></div>",
    ),
    (
        "| a \\| b | c |\n|---|---|",
        "<div class=\"scroll\"><table><thead><tr><th>a | b</th><th>c</th></tr></thead><tbody></tbody></table></div>",
    ),
    ("| 가 | 나 |\n|---|", "<p>| 가 | 나 |<br>|---|</p>"),
    ("문단\n| 가 |\n|---|", "<p>문단</p><div class=\"scroll\"><table><thead><tr><th>가</th></tr></thead><tbody></tbody></table></div>"),
    ("> 인용\n> 둘째\n>> 겹친", "<blockquote><p>인용<br>둘째</p><blockquote><p>겹친</p></blockquote></blockquote>"),
    ("> - 가\n> - 나", "<blockquote><ul><li>가</li><li>나</li></ul></blockquote>"),
    (">>>>> 다섯", "<blockquote><blockquote><blockquote><blockquote><p>&gt; 다섯</p></blockquote></blockquote></blockquote></blockquote>"),
    ("> [!note] 알림\n> 본문", "<div class=\"co co-note\"><p class=\"co-t\">알림</p><p>본문</p></div>"),
    ("> [!warning]- 접기\n> 안쪽", "<details class=\"co co-warn\"><summary>접기</summary><p>안쪽</p></details>"),
    ("---\n***\n_ _ _\n- - -", "<hr><hr><hr><hr>"),
    ("첫 줄\n둘째 줄  \n\n새 문단", "<p>첫 줄<br>둘째 줄</p><p>새 문단</p>"),
    ("가\r\n나\r다", "<p>가<br>나<br>다</p>"),
    (
        "`코드` ``![[그림]]`` **굵게** *기울임* _밑줄_ ~~취소~~",
        "<p><code>코드</code> <code>![[그림]]</code> <strong>굵게</strong> <em>기울임</em> <em>밑줄</em> <del>취소</del></p>",
    ),
    ("snake_case_name 와 __두 겹__ 와 ***겹침*** 와 ~~~물결~~~", "<p>snake_case_name 와 __두 겹__ 와 ***겹침*** 와 ~~~물결~~~</p>"),
    ("** 띄움** 과 *띄움 *", "<p>** 띄움** 과 *띄움 *</p>"),
    ("\\*별\\* \\<b\\> \\[[가]]", "<p>*별* &lt;b&gt; [[가]]</p>"),
    ("[글](https://ok.example/a?b=1&c=2)", "<p><a href=\"https://ok.example/a?b=1&amp;c=2\" rel=\"noopener noreferrer\">글</a></p>"),
    ("[항목](/item/3)", "<p><a href=\"/item/3\">항목</a></p>"),
    ("[**제목**](https://ok.example)", "<p><a href=\"https://ok.example\" rel=\"noopener noreferrer\">**제목**</a></p>"),
    ("<https://ok.example/a>", "<p><a href=\"https://ok.example/a\" rel=\"noopener noreferrer\">ok.example/a</a></p>"),
    ("보기 https://ok.example/a.", "<p>보기 <a href=\"https://ok.example/a\" rel=\"noopener noreferrer\">ok.example/a</a>.</p>"),
    ("(https://ok.example/a_(b))", "<p>(<a href=\"https://ok.example/a_(b)\" rel=\"noopener noreferrer\">ok.example/a_(b)</a>)</p>"),
    (
        "링크는 https://example.com/pull/47에서 보세요",
        "<p>링크는 <a href=\"https://example.com/pull/47\" rel=\"noopener noreferrer\">example.com/pull/47</a>에서 보세요</p>",
    ),
    ("주소(https://example.com/a)는", "<p>주소(<a href=\"https://example.com/a\" rel=\"noopener noreferrer\">example.com/a</a>)는</p>"),
    (
        "주소: https://example.com/a\u{3002}다음",
        "<p>주소: <a href=\"https://example.com/a\" rel=\"noopener noreferrer\">example.com/a</a>\u{3002}다음</p>",
    ),
    ("<b>굵게</b> &amp; <!-- 주석 -->", "<p>&lt;b&gt;굵게&lt;/b&gt; &amp;amp; &lt;!-- 주석 --&gt;</p>"),
    ("제목\n===", "<p>제목<br>===</p>"),
    ("    들여쓴 코드", "<p><span class=\"in2\">들여쓴 코드</span></p>"),
    ("[참조][1] 각주[^1] $5 와 $10", "<p>[참조][1] 각주[^1] $5 와 $10</p>"),
    ("넓이 $x^2$ 와 `$y$`", "<p>넓이 <math><msup><mi>x</mi><mn>2</mn></msup></math> 와 <code>$y$</code></p>"),
    (
        "$\\frac{a}{b} \\le \\sqrt[3]{x} + \\sin \\theta$",
        "<p><math><mfrac><mi>a</mi><mi>b</mi></mfrac><mo>≤</mo><mroot><mi>x</mi><mn>3</mn></mroot><mo>+</mo><mi>sin</mi><mspace width=\"0.167em\"></mspace><mi>θ</mi></math></p>",
    ),
    (
        "앞\n$$\n\\sum_{i=1}^n i\n- 1\n$$\n뒤",
        "<p>앞</p><div class=\"scroll\"><math display=\"block\"><munderover><mo>∑</mo><mrow><mi>i</mi><mo>=</mo><mn>1</mn></mrow><mi>n</mi></munderover><mi>i</mi><mo>−</mo><mn>1</mn></math></div><p>뒤</p>",
    ),
    (
        "$$\\begin{pmatrix}1&0\\\\0&1\\end{pmatrix}$$",
        "<div class=\"scroll\"><math display=\"block\"><mrow><mo>(</mo><mtable><mtr><mtd><mn>1</mn></mtd><mtd><mn>0</mn></mtd></mtr><mtr><mtd><mn>0</mn></mtd><mtd><mn>1</mn></mtd></mtr></mtable><mo>)</mo></mrow></math></div>",
    ),
    (
        "$\\nope{<b>}$ $$\n닫지 않음",
        "<p><math><merror><mtext>\\nope</mtext></merror><mrow><mo>&lt;</mo><mi>b</mi><mo>&gt;</mo></mrow></math> $$<br>닫지 않음</p>",
    ),
    ("- 가\n  $$\n  x'\n  $$", "<ul><li>가<br><math display=\"block\"><msup><mi>x</mi><mo>′</mo></msup></math></li></ul>"),
    ("![그림](https://ok.example/a.png)", "<p>![그림](https://ok.example/a.png)</p>"),
    ("[글](https://ok.example/a \"제목\")", "<p><a href=\"https://ok.example/a\" rel=\"noopener noreferrer\">글</a></p>"),
    ("![그림](https://ok.example/a.png \"제목\")", "<p>![그림](https://ok.example/a.png &quot;제목&quot;)</p>"),
    (
        "[위키](https://ko.wikipedia.org/wiki/A_(b))",
        "<p><a href=\"https://ko.wikipedia.org/wiki/A_(b)\" rel=\"noopener noreferrer\">위키</a></p>",
    ),
    ("![그림](https://ok.example/a_(1).png)", "<p>![그림](https://ok.example/a_(1).png)</p>"),
    ("[x](javascript:alert(1) \"t\")", "<p>[x](javascript:alert(1) &quot;t&quot;)</p>"),
    ("[상대](notes/a.md)", "<p>[상대](notes/a.md)</p>"),
    ("", ""),
    ("\n \n\t\n", ""),
];
const ALLOWED: [&str; 6] = ["https://ok.example/a?b=1&c=2", "HTTP://OK.EXAMPLE", "hTtPs://ok.example", "/item/12", "/", "/notes?q=가"];
const REFUSED: [&str; 19] = [
    "javascript:alert`1`",
    "JaVaScRiPt:alert%281%29",
    "&#106;avascript:alert`1`",
    "&#x6A;avascript:alert`1`",
    "data:text/html;base64,PHNjcmlwdD4=",
    "vbscript:msgbox",
    "//evil.example",
    "/\\evil.example",
    "\\\\evil.example",
    "java\u{1}script:alert`1`",
    "https://ok.example/\u{7f}",
    "/item/\u{0}",
    "https:ok.example",
    "file:///etc/passwd",
    "#top",
    "?q=1",
    "notes/a.md",
    "",
    "ftp://ok.example",
];
const TOKENS: [&str; 92] = [
    "==",
    "[^1]",
    "[^가]",
    "\n[^1]: ",
    "\n[^가]: ",
    "|300",
    "![",
    "](/img/1)",
    "](/img/",
    "\\tag{",
    "\\color{red}",
    "\\textcolor{#f00",
    "\\begin{equation}",
    "\\begin{array}{l",
    "$",
    "$$",
    "$$\n",
    "\\frac",
    "\\sqrt[",
    "\\left(",
    "\\right",
    "\\begin{matrix}",
    "\\end{matrix}",
    "\\\\",
    "\\text{",
    "^",
    "{",
    "}",
    "*",
    "**",
    "_",
    "`",
    "``",
    "```",
    "~~~",
    "~~",
    "[",
    "]",
    "(",
    ")",
    "[[",
    "]]",
    "![",
    "<",
    ">",
    "|",
    "-",
    "#",
    "## ",
    "> ",
    "- ",
    "- [ ] ",
    "* [x] ",
    "1. ",
    "12) ",
    "\n",
    "\n\n",
    " ",
    "    ",
    "\t",
    "\\",
    "&",
    "\"",
    "'",
    "https://",
    "javascript:",
    "/",
    "//",
    "가",
    "a",
    "위키 B",
    "|---|",
    ":",
    "!",
    "[!note]",
    "[!tip]-",
    "[!danger]+",
    "\u{0}",
    "\u{7f}",
    "\u{2028}",
    "\u{85}",
    "&NewLine;",
    "&Tab;",
    "java\tscript:",
    "\u{a0}",
    "\u{17f}",
    "K",
    "\u{212a}",
    "2026. ",
    "\n  ```",
    "](",
    "서울",
];

fn md(name: &str) -> String {
    let path: PathBuf = [env!("CARGO_MANIFEST_DIR"), "tests/md", name].iter().collect();
    std::fs::read_to_string(path).unwrap()
}

fn wiki() -> Value {
    json!({"위키 B": "/item/2"})
}

fn note() -> Value {
    json!({"id": 5, "kind": "note", "title": "t", "occurred_at": "2026-10-30T10:00:00+09:00", "created_by": "bot", "tags": [], "status": "active"})
}

fn item() -> Value {
    common::with(&note(), json!({"id": 42, "day": null, "project_id": null, "body_part": 1, "body_parts": 1}))
}

/// `mdhtml.render(text, wiki, cont)`.
fn render(c: &mut Calls, text: &str, wiki: Option<&Value>, cont: bool) -> String {
    c.ok("mdhtml.render", json!([text, wiki, cont])).as_str().unwrap().to_owned()
}

/// `mdhtml.render_doc(text, wiki, cont)`: 제목에 id 를 단 본문과 목차 `[[단계, id, 글]]`.
fn doc(c: &mut Calls, text: &str, wiki: Option<&Value>, cont: bool) -> (String, Value) {
    let got = c.ok("mdhtml.render_doc", json!([text, wiki, cont]));
    (got[0].as_str().unwrap().to_owned(), got[1].clone())
}

fn problems(out: &str) -> Vec<String> {
    check(&format!("<div class=\"md\">{out}</div>")).0
}

fn page_of(out: &str) -> String {
    PAGE.replace("{}", out)
}

/// `<pre>` 안의 글. 태그를 빼고 엔티티를 푼다.
fn copied(out: &str) -> Vec<String> {
    let mut blocks = Vec::new();
    let mut rest = out;
    while let Some(at) = rest.find("<pre>") {
        let inner = &rest[at + 5..];
        let end = inner.find("</pre>").unwrap_or(inner.len());
        let mut text = String::new();
        let mut tag = false;
        for c in inner[..end].chars() {
            match c {
                '<' => tag = true,
                '>' if tag => tag = false,
                _ if !tag => text.push(c),
                _ => {}
            }
        }
        blocks.push(text.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&#x27;", "'").replace("&amp;", "&"));
        rest = &inner[end..];
    }
    blocks
}

/// `limits.page(text, part)`. 8000 글자 쪽과 쪽 수.
fn page(text: &str, part: usize) -> (String, usize) {
    let n = text.chars().count();
    (text.chars().skip((part - 1) * SIZE).take(SIZE).collect(), n.div_ceil(SIZE).max(1))
}

/// `board_lane_stack.cut_fence()`. 첫 쪽 끝에서 울타리가 잘리고 둘째 쪽 끝에서 표가 잘리는 글.
fn cut_fence() -> String {
    fn filled(mut text: String, until: usize, line: impl Fn(usize) -> String) -> String {
        let mut n = 0;
        while text.chars().count() < until {
            text += &line(n);
            n += 1;
        }
        text
    }
    let text = filled(String::new(), 7700, |n| format!("쪽을 채우는 글 {n}번째 줄이에요.\n")) + "```python\n";
    let text = filled(text, 8300, |n| format!("코드 {n} = {n} * 2\n")) + "```\n울타리 뒤 문단이에요.\n\n";
    let text = filled(text, 15700, |n| format!("둘째 쪽 글 {n}번째 줄이에요.\n")) + "\n| 칸 가 | 칸 나 |\n|---|---|\n";
    filled(text, 16300, |n| format!("| 줄 {n} | 값 {n} |\n")) + "\n표 뒤 문단이에요.\n"
}

/// `md_perf.cases(size)`.
fn cases(size: usize) -> Vec<(&'static str, String)> {
    let fill = |unit: &str| unit.repeat(size / unit.len() + 1)[..size].to_owned();
    vec![
        ("별표", fill("*a")),
        ("밑줄", fill(" _a")),
        ("백틱", fill("`a")),
        ("괄호", fill("[a](")),
        ("위키", fill("[[a|")),
        ("꺾쇠", fill("<https://a")),
        ("인용", fill(">>>> a\n")),
        ("수식", fill("$a^{b}_c ")),
        ("수식 열기만", fill("$a ")),
        ("수식 줄", fill("$$\n\\frac{a}{b}\n")),
        ("수식 겹침", fill("$\\sqrt[{")),
        ("목록", fill("- a\n  - b\n")),
        ("목록 울타리", fill("- ```\n  a\n\n")),
        ("목록 번호", ("- a\n".to_owned() + &"  - b\n2. c\n".repeat(size))[..size].to_owned()),
        ("표", "|a".repeat(size / 4 - 1) + "|\n" + &"|-".repeat(size / 4 - 1) + "|\n"),
        ("빈 칸 표", ("|".repeat(size / 6 + 1) + "\n" + &"|-".repeat(size / 6) + "|\n" + &"|\n".repeat(size / 4))[..size].to_owned()),
    ]
}

/// `random.Random(0)`(MT19937)의 `randint`, `choices`. 같은 씨앗에서 같은 글을 만든다.
struct Mt {
    s: [u32; 624],
    i: usize,
}

impl Mt {
    /// `seed(0)` 은 `init_by_array([0])` 이다.
    fn new() -> Mt {
        let mut s = [0u32; 624];
        s[0] = 19_650_218;
        for i in 1..624 {
            s[i] = 1_812_433_253u32.wrapping_mul(s[i - 1] ^ (s[i - 1] >> 30)).wrapping_add(i as u32);
        }
        let (mut i, mut j) = (1, 0);
        for _ in 0..624 {
            s[i] = (s[i] ^ (s[i - 1] ^ (s[i - 1] >> 30)).wrapping_mul(1_664_525)).wrapping_add(j as u32);
            i += 1;
            j = 0;
            if i >= 624 {
                s[0] = s[623];
                i = 1;
            }
        }
        for _ in 0..623 {
            s[i] = (s[i] ^ (s[i - 1] ^ (s[i - 1] >> 30)).wrapping_mul(1_566_083_941)).wrapping_sub(i as u32);
            i += 1;
            if i >= 624 {
                s[0] = s[623];
                i = 1;
            }
        }
        s[0] = 0x8000_0000;
        Mt { s, i: 624 }
    }

    fn next(&mut self) -> u32 {
        if self.i >= 624 {
            for k in 0..624 {
                let y = (self.s[k] & 0x8000_0000) | (self.s[(k + 1) % 624] & 0x7fff_ffff);
                self.s[k] = self.s[(k + 397) % 624] ^ (y >> 1) ^ if y & 1 == 1 { 0x9908_b0df } else { 0 };
            }
            self.i = 0;
        }
        let mut y = self.s[self.i];
        self.i += 1;
        y ^= y >> 11;
        y ^= (y << 7) & 0x9d2c_5680;
        y ^= (y << 15) & 0xefc6_0000;
        y ^ (y >> 18)
    }

    fn random(&mut self) -> f64 {
        let (a, b) = (self.next() >> 5, self.next() >> 6);
        (f64::from(a) * 67_108_864.0 + f64::from(b)) * (1.0 / 9_007_199_254_740_992.0)
    }

    /// `randint(0, top)`. `_randbelow_with_getrandbits`.
    fn randint(&mut self, top: u32) -> usize {
        let n = top + 1;
        let k = 32 - n.leading_zeros();
        loop {
            let r = self.next() >> (32 - k);
            if r < n {
                return r as usize;
            }
        }
    }

    /// `choices(population, k=k)`.
    fn choices<'a>(&mut self, population: &[&'a str], k: usize) -> Vec<&'a str> {
        (0..k).map(|_| population[(self.random() * population.len() as f64).floor() as usize]).collect()
    }
}

#[test]
fn test_subset() {
    let mut c = Calls::new();
    for (text, want) in SUBSET {
        assert_eq!(render(&mut c, text, None, false), want, "{text:?}");
    }
}

#[test]
fn test_list_code_copies_as_written() {
    let mut c = Calls::new();
    let code = [
        r"sed 's/\./,/g' a.txt",
        r#"grep -E "\[0-9\]+" a.txt"#,
        "def f(*args, **kwargs):",
        "    return a*b*c",
        r"dir C:\Users\*",
        "rm -rf build_*_tmp_*",
        "echo <b>&amp; [x](https://ok.example/a_b_) ~~d~~ `e` [[위키 B]]",
        "\t탭으로 들여쓴 줄",
        "",
        "  두 칸 들여쓴 줄",
    ];
    let whole = vec![code.join("\n")];
    let heads = [
        ("1. 단계", "   "),
        ("- 단계", "  "),
        ("- [ ] 단계", "  "),
        ("10) 단계", "    "),
        ("- 가\n  - 단계", "    "),
        ("- 단계", "\t"),
        ("- 가\n\t- 단계", "\t\t"),
        ("- 단계\n", "\t"),
        ("- 가\n  - 단계\n", "    "),
    ];
    for (head, pad) in heads {
        for (opener, closer) in [("```bash", "```"), ("~~~", "~~~"), ("````", "````")] {
            let mut lines = vec![head.to_owned(), format!("{pad}{opener}")];
            lines.extend(code.iter().map(|l| if l.is_empty() { String::new() } else { format!("{pad}{l}") }));
            lines.extend([format!("{pad}{closer}"), "- 다음".to_owned()]);
            let text = lines.join("\n");
            assert_eq!(copied(&render(&mut c, &text, Some(&wiki()), false)), whole, "{text:?}");
        }
    }
    let text = "- ```bash\n".to_owned() + &code.iter().map(|l| format!("  {l}")).collect::<Vec<_>>().join("\n") + "\n  ```";
    assert_eq!(copied(&render(&mut c, &text, None, false)), whole);
}

#[test]
fn test_loose_list_code_stays_in_item() {
    let mut c = Calls::new();
    let code = [r"sed 's/\./,/g' a_b.txt", "rm -rf build_*_tmp_*", r"dir C:\Users\*"];
    // bash 울타리라 작은따옴표 글에 색이 든다(hilite.rs)
    let quoted = escape(r"'s/\./,/g'");
    let bx =
        format!("<pre><code>{}</code></pre>", escape(&code.join("\n")).replace(&quoted, &format!("<span class=\"hs\">{quoted}</span>")));
    let shapes = [
        ("- 가\n  - 나\n\n", "    ", "\n- 다", format!("<ul><li>가<ul><li>나{bx}</li></ul></li><li>다</li></ul>")),
        ("9. 앞\n10. 설치\n\n", "    ", "\n\n11. 다음", format!("<ol start=\"9\"><li>앞</li><li>설치{bx}</li><li>다음</li></ol>")),
        ("-   설치\n\n", "    ", "\n-   다음", format!("<ul><li>설치{bx}</li><li>다음</li></ul>")),
        ("1. 설치\n   - macOS:\n\n", "     ", "", format!("<ol><li>설치<ul><li>macOS:{bx}</li></ul></li></ol>")),
        ("1. 설치\n\n", "   ", "\n\n2. 다음", format!("<ol><li>설치{bx}</li><li>다음</li></ol>")),
        ("1. 설치\n\n", "    ", "\n    설명\n2. 다음", format!("<ol><li>설치{bx}설명</li><li>다음</li></ol>")),
    ];
    for (head, pad, tail, want) in shapes {
        let body: Vec<String> = ["```bash"].iter().chain(&code).chain(&["```"]).map(|l| format!("{pad}{l}")).collect();
        let text = format!("{head}{}{tail}", body.join("\n"));
        assert_eq!(render(&mut c, &text, None, false), want, "{text:?}");
    }
}

#[test]
fn test_list_depth_stops_at_eight() {
    let text: Vec<String> = (0..9).map(|n| format!("{}- {n}", " ".repeat(2 * n))).collect();
    let want = (0..8).map(|n| format!("<ul><li>{n}")).collect::<String>() + "</li><li>8" + &"</li></ul>".repeat(8);
    assert_eq!(render(&mut Calls::new(), &text.join("\n"), None, false), want);
}

#[test]
fn test_links() {
    let mut c = Calls::new();
    for url in ALLOWED {
        let rel = if url.starts_with('/') { "" } else { WEB };
        assert_eq!(render(&mut c, &format!("[x]({url})"), None, false), format!("<p><a href=\"{}\"{rel}>x</a></p>", escape(url)), "{url}");
    }
    for url in REFUSED {
        let text = format!("[x]({url})");
        assert_eq!(render(&mut c, &text, None, false), format!("<p>{}</p>", escape(&text)), "{url:?}");
    }
    for text in ["<javascript:alert(1)>", "<//evil.example>", r"https://ok.example/\a"] {
        assert_eq!(render(&mut c, text, None, false), format!("<p>{}</p>", escape(text)), "{text}");
    }
    assert_eq!(
        render(&mut c, "https://ok.example/\x01", None, false),
        format!("<p><a href=\"https://ok.example/\"{WEB}>ok.example</a>\x01</p>")
    );
    for url in [
        "https://ko.wikipedia.org/wiki/서울",
        "https://search.naver.com/search.naver?query=맛집",
        "https://ok.example/a_서울",
        "https://ok.example/a-서울",
        "https://ok.example/a#서울",
        "https://ok.example/a%서울",
        "https://ok.example/a+서울",
        "https://ok.example/a?b&c=서울",
        "https://ok.example/a?서울",
        "https://ok.example/a/\u{ff11}",
        "https://namu.wiki/w/Python(프로그래밍 언어)",
        "https://en.wikipedia.org/wiki/Seoul_(서울)",
    ] {
        assert_eq!(render(&mut c, &format!("보기 {url} 끝"), None, false), format!("<p>보기 {} 끝</p>", escape(url)), "{url}");
    }
    for tail in ["\u{3002}다음", "\u{a0}다음", " 다음", "\u{1f389}", "\u{ff09}"] {
        let want = format!("<p><a href=\"https://ok.example/a/\"{WEB}>ok.example/a</a>{tail}</p>");
        assert_eq!(render(&mut c, &format!("https://ok.example/a/{tail}"), None, false), want, "{tail:?}");
    }
    for text in [
        "[a](https://ok.example/x 't')",
        "[a](https://ok.example/x (t))",
        "[a](https://ok.example/x \"t\" )",
        "[a]( https://ok.example/x)",
        "[a](\thttps://ok.example/x)",
        "![b](https://ok.example/x.png 't')",
        "[a](<https://ok.example/x y>)",
        "[a](  https://ok.example/x)",
        "[a](   https://ok.example/x_y_ 't')",
        "[a](\x0bhttps://ok.example/x)",
        "[a](\x0chttps://ok.example/x)",
        "[a](\u{a0}https://ok.example/x)",
        "[a](\u{3000}https://ok.example/x)",
    ] {
        assert_eq!(render(&mut c, text, None, false), format!("<p>{}</p>", escape(text)), "{text:?}");
    }
    for text in [r#"[a](https://ok.example/x "say \"hi\"")"#, "[a](\nhttps://ok.example/x)"] {
        assert!(!render(&mut c, text, None, false).contains("<a "), "{text:?}");
    }
}

#[test]
fn test_cut_urls() {
    let mut c = Calls::new();
    let (a, b) = ("https://ok.example/a", "https://ok.example/b");
    // 맨 주소는 보이는 글에서 `https://` 를 뗀다
    let link = |url: &str| format!("<a href=\"{url}\"{WEB}>{}</a>", url.trim_start_matches("https://"));
    let cells = |x: &str, y: &str| {
        format!(
            "<div class=\"scroll\"><table><thead><tr><th>가</th><th>나</th></tr></thead><tbody><tr><td>{x}</td><td>{y}</td></tr></tbody></table></div>"
        )
    };
    let dangling = [
        (format!("보기 {a}"), "<p>보기 {}</p>".to_owned(), a),
        (format!("보기 {a}."), "<p>보기 {}.</p>".to_owned(), a),
        (format!("> 인용 {a}"), "<blockquote><p>인용 {}</p></blockquote>".to_owned(), a),
        (format!("- {a}\n- {b}"), format!("<ul><li>{}</li><li>{{}}</li></ul>", link(a)), b),
        (format!("| 가 | 나 |\n|---|---|\n| {a} | {b}"), cells(&link(a), "{}"), b),
    ];
    let kept = [
        (format!("| 가 | 나 |\n|---|---|\n| {a} | {b} |"), cells(&link(a), &link(b))),
        (format!("보기 {a} 끝"), format!("<p>보기 {} 끝</p>", link(a))),
        (format!("보기 {a} "), format!("<p>보기 {}</p>", link(a))),
        (format!("## {a} ##"), format!("<h4 id=\"{a}\">{}</h4>", link(a))), // 항목 화면의 제목은 id 가 붙는다
        (format!("[글]({a})"), format!("<p><a href=\"{a}\"{WEB}>글</a></p>")),
        (format!("<{a}>"), format!("<p>{}</p>", link(a))),
    ];
    let mut shown = |body: &str, n: usize, parts: usize| -> String {
        let it = common::with(&item(), json!({"body": body, "body_part": n, "body_parts": parts}));
        c.ok("pages.item_page", json!([it, {"out": [], "in": []}, null, "me"])).as_str().unwrap().to_owned()
    };
    for (body, want, url) in &dangling {
        assert!(shown(body, 1, 2).contains(&format!("<div class=\"md\">{}</div>", want.replace("{}", url))), "{body}");
        assert!(shown(body, 2, 2).contains(&format!("<div class=\"md\">{}</div>", want.replace("{}", &link(url)))), "{body}");
    }
    for (body, want) in &kept {
        for n in [1, 2] {
            assert!(shown(body, n, 2).contains(&format!("<div class=\"md\">{want}</div>")), "{body} {n}");
        }
    }
    let body = "가".repeat(7990) + " https://example.com/pull/47 끝";
    for (n, want) in [(1, format!("<p>{} https://e</p>", "가".repeat(7990))), (2, "<p>xample.com/pull/47 끝</p>".to_owned())] {
        assert!(shown(&page(&body, n).0, n, 2).contains(&format!("<div class=\"md\">{want}</div>")), "{n}");
    }
    // 잘린 미리보기(일간 회고 카드). 프로젝트 화면의 노트 줄은 본문을 그리지 않는다
    let mut cut = |body: &str, cut: bool| c.ok("mdhtml.render", json!([body, null, false, cut, "..."])).as_str().unwrap().to_owned();
    for body in
        ["참고 [문서](https://example.com/pull/4", "<https://bank.example.com/login", "자세한 건 https://docs.example.com/guide/inst"]
    {
        assert_eq!(cut(body, true), format!("<p>{}...</p>", escape(body)), "{body}");
    }
    assert_eq!(cut(&format!("보기 {a}"), false), format!("<p>보기 {}</p>", link(a)));
    assert_eq!(cut(&format!("주소 {a} 와 그 뒤"), true), format!("<p>주소 {} 와 그 뒤...</p>", link(a)));
    let got = c.ok("pages.note_li", json!([common::with(&note(), json!({"body": "본문"})), "me"])).as_str().unwrap().to_owned();
    assert!(!got.contains("본문") && !got.contains("class=\"md\""), "{got}");
}

#[test]
fn test_xss_corpus() {
    let mut c = Calls::new();
    let text = md("xss.md");
    for w in [None, Some(wiki())] {
        let out = render(&mut c, &text, w.as_ref(), false);
        assert_eq!(problems(&out), Vec::<String>::new());
        assert_eq!(problems(&doc(&mut c, &text, w.as_ref(), false).0), Vec::<String>::new());
        for tag in ["<script", "<img", "<svg", "<iframe", "<style", "<a href=\"javascript", "<!--"] {
            assert!(!out.contains(tag), "{tag}");
        }
        assert!(out.contains("<p>&lt;script&gt;alert(1)&lt;/script&gt;<br>&lt;img src=x onerror=alert(1)&gt;"));
        assert!(out.contains("<h3>&lt;script&gt;alert(&quot;제목&quot;)&lt;/script&gt;</h3>"));
        assert!(out.contains("<pre><code>&lt;script&gt;alert(&quot;울타리 안&quot;)&lt;/script&gt;</code></pre>"));
        assert!(out.contains(&format!("<a href=\"https://ok.example/a\"{WEB}>링크 글&quot; onmouseover=&quot;alert(1)</a>")));
    }
    assert!(render(&mut c, &text, Some(&wiki()), false).contains("<a href=\"/item/2\">별&quot; onmouseover=&quot;alert(1)</a>"));
}

#[test]
fn test_fuzz() {
    let mut c = Calls::new();
    let mut rng = Mt::new();
    for n in 0..3000 {
        let k = rng.randint(80);
        let text: String = rng.choices(&TOKENS, k).concat();
        let w = (n % 2 == 1).then(wiki);
        let out = render(&mut c, &text, w.as_ref(), n % 3 == 0);
        assert_eq!(problems(&out), Vec::<String>::new(), "{text:?}");
        if n % 5 == 0 {
            assert_eq!(problems(&doc(&mut c, &text, w.as_ref(), n % 3 == 0).0), Vec::<String>::new(), "{text:?}");
        }
    }
}

/// 렌더러를 부르지 않고 md_check 자체를 본다.
#[test]
fn test_check_sees_breakouts() {
    for out in [
        "<p>x</p></div><script>alert(1)</script>",
        "</div><img src=x onerror=alert(1)><p></p>",
        "<p>\"x\" onclick=</p>",
        "<p>a & b</p>",
        "<p>a < b</p>",
        "<p>&NewLine;</p>",
        "<p>&#106;</p>",
        "<P>x</P>",
        "<p><a href=\"/x\" >y</a></p>",
        "<p><img src=\"/img/1\" alt=\"a\" width=\"2001\" loading=\"lazy\"></p>",
        "<p><img src=\"/img/1\" alt=\"a\" width=\"300px\" loading=\"lazy\"></p>",
        "<p><sup>1</sup></p>",
        "<p><a id=\"x\" href=\"#-fn-1\">1</a></p>",
        "<ol><li id=\"첫-절\">x</li></ol>",
        "<p><mark class=\"x\">y</mark></p>",
    ] {
        assert_ne!(problems(out), Vec::<String>::new(), "{out}");
    }
    assert_eq!(problems("<p>&amp;&lt;&gt;&quot;&#x27;</p>"), Vec::<String>::new());
    for out in [
        "<p>x</p></div><script>alert(1)</script>",
        "<p>x</p></div><img src=x onerror=alert(1)>",
        "<div class=\"scroll\"><table></table></div></div><a href=\"javascript:alert(1)\">x</a>",
    ] {
        assert_ne!(check(&page_of(out)).0, Vec::<String>::new(), "{out}");
    }
    assert_eq!(check(&page_of("<div class=\"scroll\"><table></table></div>")).0, Vec::<String>::new());
}

/// 위와 같이 md_check 자체를 본다. 페이지 꼴 검사가 짝 맞춘 탈출은 놓친다는 것을 적어 둔 시험이다.
#[test]
fn test_page_check_misses_balanced_breakouts() {
    for out in [
        "<p>x</p></div><script>alert(1)</script><div>",
        "<p>x</p></div><script>alert(1)</script><div class=\"md\"><p>y</p>",
        "<p>x</p></div><img src=x onerror=alert(1)><div>",
        "<p>x</p></div><noscript><div></noscript><script>alert(1)</script>",
        "<p>x</p></div><script>alert(1)</script><plaintext><div>",
        "<p>x</p></div><script>alert(1)</script><!--",
        "<p>x</p></div><script>alert(1)</script><div></ x>",
    ] {
        assert_eq!(check(&page_of(out)).0, Vec::<String>::new(), "{out}");
    }
}

#[test]
fn test_parts() {
    let mut c = Calls::new();
    let text = cut_fence();
    assert_eq!(page(&text, 1).1, 3);
    let parts: Vec<String> = (1..=3).map(|n| page(&text, n).0).collect();
    let outs: Vec<String> = parts.iter().enumerate().map(|(i, p)| render(&mut c, p, None, i > 0)).collect();
    for out in &outs {
        assert_eq!(problems(out), Vec::<String>::new());
    }
    let first = |s: &str| s.split('\n').next().unwrap().to_owned();
    assert!(outs[0].ends_with("</code></pre>"), "{}", tail(&outs[0]));
    assert!(outs[1].starts_with(&format!("<pre><code>{}\n", escape(&first(&parts[1])))), "{}", &outs[1][..200]);
    assert!(outs[1].contains("</code></pre><p>울타리 뒤 문단이에요.</p>"));
    assert!(outs[1].ends_with("</tbody></table></div>"), "{}", tail(&outs[1]));
    assert!(outs[2].starts_with(&format!("<p>{}<br>", escape(first(&parts[2]).trim()))), "{}", &outs[2][..200]);
    assert!(!outs[2].contains("<table"));
    assert!(!render(&mut c, &parts[1], None, false).contains("<p>울타리 뒤 문단이에요.</p>"));
    assert_eq!(
        render(&mut c, "   실행\n   ```\n2. 다음\n\n뒤 문단", None, true),
        "<pre><code>   실행</code></pre><ol start=\"2\"><li>다음</li></ol><p>뒤 문단</p>"
    );
}

fn tail(s: &str) -> String {
    let n = s.chars().count();
    s.chars().skip(n.saturating_sub(200)).collect()
}

#[test]
fn test_obsidian() {
    let mut c = Calls::new();
    let out = render(&mut c, &md("obsidian.md"), Some(&wiki()), false);
    for literal in [
        "![[위키 B]]",
        "![[회의.png]]",
        "\u{3014}첨부 회의 사진.png \u{b7} 보관본에 있음\u{3015}",
        "장보기 \u{1f4c5} 2026-10-31",
        "세금 내기 \u{2705} 2026-10-30",
        "<p>#태그 는 글자예요. %%숨긴 글%% 도 글자예요.</p>",
    ] {
        assert!(out.contains(literal), "{literal}");
    }
    // 이어진 곳이 없는 이름은 찾아 열거나 새 노트로 가는 흐린 링크
    assert!(out.contains(
        "없는 노트로 가는 <a class=\"wnew\" href=\"/open?name=%EC%97%86%EB%8A%94+%EB%85%B8%ED%8A%B8\">없는 노트</a> 는 글자예요."
    ));
    assert!(out.contains("<div class=\"co co-note\"><p class=\"co-t\">알림</p><p>콜아웃은 알림 상자로 보여요.</p></div>"));
    assert!(!out.contains("<a href"));
    assert_eq!(
        render(&mut c, "[[위키 B]] [[위키 B|별칭]] [[ 위키 B ]] [[위키 B#제목]] [[없는 노트]] [[없는 노트|별칭 둘]]", Some(&wiki()), false),
        "<p><a href=\"/item/2\">위키 B</a> <a href=\"/item/2\">별칭</a> <a href=\"/item/2\">위키 B</a> <a href=\"/item/2#제목\">위키 B &gt; 제목</a> <a class=\"wnew\" href=\"/open?name=%EC%97%86%EB%8A%94+%EB%85%B8%ED%8A%B8\">없는 노트</a> <a class=\"wnew\" href=\"/open?name=%EC%97%86%EB%8A%94+%EB%85%B8%ED%8A%B8\">별칭 둘</a></p>"
    );
    let decomposed = nfd("회의록");
    assert_eq!(
        render(&mut c, &format!("[[{decomposed}]]"), Some(&json!({"회의록": "/item/9"})), false),
        format!("<div class=\"wcard\"><a href=\"/item/9\">{decomposed}</a></div>")
    );
    assert_eq!(render(&mut c, "[[위키 B]]", None, false), "<p>위키 B</p>");
    // 한 줄에 홀로 있으면 카드
    let lone = render(&mut c, "[[위키 B]]\n\n> [!tip]+ 펼친 **문단**\n> [[위키 B]]", Some(&wiki()), false);
    assert_eq!(
        lone,
        "<div class=\"wcard\"><a href=\"/item/2\">위키 B</a></div><details class=\"co co-tip\" open><summary>펼친 <strong>문단</strong></summary><div class=\"wcard\"><a href=\"/item/2\">위키 B</a></div></details>"
    );
    assert!(problems(&lone).is_empty(), "{:?}", problems(&lone));
}

#[test]
fn test_heading_ids_and_links() {
    let mut c = Calls::new();
    let text = "# 첫 절\n\n## 둘째 **절**  이름\n\n> # 인용 안 제목\n\n### 첫 절\n\n# \"따옴표\" & <꺾쇠> #?%\n\n[[#첫 절]] [[위키 B#둘째 절 이름]] [[위키 B#가#나 다]] [[#]]";
    let (out, heads) = doc(&mut c, text, Some(&wiki()), false);
    assert_eq!(problems(&out), Vec::<String>::new());
    // 맨 바깥 제목만 id 와 목차를 얻는다. 같은 글은 -2, 빈칸 묶음은 -, 주소에서 뜻이 있는 글자는 뺀다
    assert_eq!(
        heads,
        json!([
            [1, "첫-절", "첫 절"],
            [2, "둘째-절-이름", "둘째 절  이름"],
            [3, "첫-절-2", "첫 절"],
            [1, "따옴표-꺾쇠", "\"따옴표\" & <꺾쇠> #?%"]
        ])
    );
    for want in [
        "<h3 id=\"첫-절\">첫 절</h3>",
        "<h4 id=\"둘째-절-이름\">둘째 <strong>절</strong>  이름</h4>",
        "<blockquote><h3>인용 안 제목</h3></blockquote>",
        "<h5 id=\"첫-절-2\">첫 절</h5>",
        "<h3 id=\"따옴표-꺾쇠\">&quot;따옴표&quot; &amp; &lt;꺾쇠&gt; #?%</h3>",
        // 같은 노트 안 제목, 다른 노트의 절(여럿이면 마지막), 절이 빈 것은 글자. 보이는 글은 「노트 > 절」
        "<a href=\"#첫-절\">첫 절</a> <a href=\"/item/2#둘째-절-이름\">위키 B &gt; 둘째 절 이름</a> <a href=\"/item/2#나-다\">위키 B &gt; 가 &gt; 나 다</a> #</p>",
    ] {
        assert!(out.contains(want), "{want}\n{out}");
    }
    // 링크를 그리지 않는 화면(wiki 없음)은 제목 id 만 있고 [[#절]] 은 「절」 글자
    let (plain, _) = doc(&mut c, "# 가\n\n[[#가]]", None, false);
    assert_eq!(plain, "<h3 id=\"가\">가</h3><p>가</p>");
    // 예전 render 는 그대로(id 없음)
    assert_eq!(render(&mut c, "# 가", None, false), "<h3>가</h3>");
}

/// 형광펜, 그림 크기, 각주(2026-12-08). 그린 것이 그리기 계약(md_check)을 지키고, 공유 화면처럼 링크를 그리지 않을 때도 같다.
#[test]
fn test_note_syntax_keeps_contract() {
    let mut c = Calls::new();
    let text = "# 머리\n\n가 ==형광== 나[^가] 다[^b] 또[^가]\n\n![그림|300](/img/1) ![반|50%](/img/2) ![큼|9999](/img/3)\n\n> 인용 ==안== [^b]\n\n- 목록[^가]\n\n[^가]: 첫 **설명** [[위키 B]]\n[^b]: <script>x</script> ==둘==";
    for w in [None, Some(wiki())] {
        let out = render(&mut c, text, w.as_ref(), false);
        assert_eq!(problems(&out), Vec::<String>::new(), "{out}");
        let (out, _) = doc(&mut c, text, w.as_ref(), false);
        assert_eq!(problems(&out), Vec::<String>::new(), "{out}");
        for want in [
            "<mark>형광</mark>",
            "<img src=\"/img/1\" alt=\"그림\" width=\"300\" loading=\"lazy\">",
            "<img src=\"/img/2\" alt=\"반\" width=\"50%\" loading=\"lazy\">",
            "<img src=\"/img/3\" alt=\"큼\" loading=\"lazy\">",
            "<sup class=\"fnref\"><a id=\"-fnref-1-3\" href=\"#-fn-1\">1</a></sup>",
            "<li id=\"-fn-2\">&lt;script&gt;x&lt;/script&gt; <mark>둘</mark> <a class=\"fnback\" href=\"#-fnref-2\" aria-label=\"본문으로\">^</a></li>",
        ] {
            assert!(out.contains(want), "{want}\n{out}");
        }
    }
}

/// 배치 상자(2026-12-14). 새 상자가 낸 것도 그리기 계약을 지키고, 상자 안에 적은 날것 태그는 글자로 남는다.
#[test]
fn test_layout_boxes_keep_contract() {
    let mut c = Calls::new();
    let text = "> [!stats] 이번 <b>주</b>\n> - **4** 전체\n\n> [!cols]\n> 왼쪽 <script>x</script>\n> ---\n> - 오른쪽\n\n> [!cards] 메뉴\n> - **가** <img src=x onerror=y>\n\n> [!steps]\n> 1. 하나\n> 2. 둘\n\n> [!cols]\n\n> [!board] 상태\n> | 할 일 | 상태 |\n> |---|---|\n> | <script>x</script> | <b>진행</b> |\n> | 둘 |  |\n\n> [!gallery] 메뉴\n> | 사진 | 이름 | <i>값</i> |\n> |---|---|---|\n> | ![라떼](/img/3) | 라떼 | <img src=x onerror=y> |\n> | ![그림만](/img/4) |  |  |\n\n> [!gallery]\n> 표가 아닌 글\n\n> [!board]\n> 글\n\n> [!type] 독서 <b>\n> 찾기: <i>말</i> [[위키 B]]";
    for w in [None, Some(wiki())] {
        let out = render(&mut c, text, w.as_ref(), false);
        assert_eq!(problems(&out), Vec::<String>::new(), "{out}");
        let (out, _) = doc(&mut c, text, w.as_ref(), false);
        assert_eq!(problems(&out), Vec::<String>::new(), "{out}");
        for want in [
            "<div class=\"bx bx-stats\">",
            "<div class=\"bx-row\"><div>",
            "<div class=\"bx bx-cards\">",
            "<div class=\"bx bx-steps\">",
            "<div class=\"bx bx-board\"><div class=\"bx-lane\">",
            "<div class=\"bx bx-cards bx-gallery\">",
            "<div class=\"bx bx-gallery\">",
            "<li><img src=\"/img/4\" alt=\"그림만\" loading=\"lazy\"></li>",
            // 틀 표 자리는 틀 이름과 고른 줄을 글자 그대로 낸다(항목 화면이 표로 바꾼다)
            "<div class=\"bx bx-type\"><p class=\"co-t\">독서 &lt;b&gt;</p><p>찾기: &lt;i&gt;말&lt;/i&gt; [[위키 B]]</p></div>",
        ] {
            assert!(out.contains(want), "{want}\n{out}");
        }
    }
    // 검증기가 모르는 상자 이름과 속성은 그대로 막는다
    assert!(!problems("<div class=\"bx bx-x\"></div>").is_empty());
    assert!(!problems("<div onclick=\"x\"></div>").is_empty());
}

#[test]
fn test_number_mention_opens_the_item() {
    let mut c = Calls::new();
    assert!(render(&mut c, "[[#42]]", Some(&wiki()), false).contains("<a href=\"/item/42\">#42</a>"));
    assert!(!render(&mut c, "[[#42]]", None, false).contains("<a"));
}

#[test]
fn test_wiki_targets() {
    let mut c = Calls::new();
    let link = |id: i64, title: &str, kind: &str, status: &str| json!({"id": 100 + id, "kind": "related", "label": "관련", "props": {}, "item": {"id": id, "kind": kind, "title": title, "status": status}});
    let links = json!({"out": [link(50, "위키 B", "note", "active"), link(2, "가계 부", "project", "active"), link(51, "겹친 제목", "note", "active"),
                               link(52, "겹친 제목", "note", "active"), link(53, "버린 노트", "note", "cancelled"), link(54, &nfd("회의록"), "note", "active"),
                               link(55, "거래처", "note", "active"), link(3, "거래처", "project", "active"),
                               link(56, "두 프로젝트", "task", "active"), link(4, "두 프로젝트", "project", "active"), link(5, "두 프로젝트", "project", "active"),
                               link(57, "일과 프로젝트", "task", "active"), link(6, "일과 프로젝트", "project", "active"),
                               link(58, "두 노트와 프로젝트", "note", "active"), link(59, "두 노트와 프로젝트", "note", "active"), link(7, "두 노트와 프로젝트", "project", "active"),
                               link(60, "노트와 일", "note", "active"), link(61, "노트와 일", "task", "active")],
                       "in": [link(50, "위키 B", "note", "active")]});
    // 프로젝트와 노트가 같은 이름이면 노트로, 노트가 없으면(할 일과 겹침) 프로젝트로(core.ref_pick 과 같다).
    // 노트가 둘이거나 노트 없이 프로젝트가 둘이거나 프로젝트 없이 겹치면 잇지 않는다
    assert_eq!(
        c.ok("pages.wiki_targets", json!([links])),
        json!({"위키 B": "/item/50", "가계 부": "/project/2", "회의록": "/item/54", "거래처": "/item/55", "일과 프로젝트": "/project/6"})
    );
    assert_eq!(c.ok("pages.wiki_targets", json!([{"out": [], "in": []}])), json!({}));
}

#[test]
fn test_no_catastrophe() {
    let mut c = Calls::new();
    let half = cases(SIZE / 2);
    for ((name, text), (_, small)) in cases(SIZE).iter().zip(&half) {
        assert_eq!(text.chars().count(), SIZE, "{name}");
        let (big, little) = (render(&mut c, text, None, false).chars().count(), render(&mut c, small, None, false).chars().count());
        assert!((big as f64) < 2.5 * little as f64, "{name}");
        for times in [1, 10] {
            let t0 = Instant::now();
            let out = render(&mut c, &text.repeat(times), None, false);
            assert!(t0.elapsed().as_secs_f64() < 1.0, "{name} {times} {:?}", t0.elapsed());
            assert_eq!(problems(&out), Vec::<String>::new(), "{name}");
        }
    }
}

/// 고칠 수 있는 노트 본문은 블록마다 원문 줄 번호(`data-l`)를 단다. 숫자만, 블록 태그에만 허락한다.
#[test]
fn test_check_allows_only_numeric_line_marks() {
    let ok = "<h3 data-l=\"0\">제목</h3><p data-l=\"2\">가</p><ul><li class=\"task\" data-l=\"4\"><input type=\"checkbox\" disabled> 나</li><li data-l=\"5\">다</li></ul><div data-l=\"7\" class=\"scroll\"><table></table></div><pre data-l=\"9\"><code>x</code></pre><hr data-l=\"12\">";
    assert_eq!(problems(ok), Vec::<String>::new());
    for out in [
        "<p data-l=\"x\">가</p>",
        "<p data-l=\"\">가</p>",
        "<p data-l=\"1\" data-l=\"2\">가</p>",
        "<p data-l=\"1\" onclick=\"a\">가</p>",
        "<a data-l=\"1\" href=\"/x\">가</a>",
        "<div data-l=\"1\">가</div>",
    ] {
        assert_ne!(problems(out), Vec::<String>::new(), "{out}");
    }
}
