//! HTML 의 div.md 안이 허락한 태그와 속성, 변환기가 내는 태그 글 모양, 엔티티, 글의 날것 글자,
//! 링크 규칙, 닫힌 태그를 지키는지 본다. 입력이 div.md 로 시작하면 그 감싸기가 입력 끝에서 닫혀야 하고,
//! 페이지 전체에서 div 를 여는 수와 닫는 수가 같아야 한다.
//!
//! `html.parser.HTMLParser(convert_charrefs=False)` 의 판별(3.15)을 이 검사가 닿는 만큼 손으로 옮겼다.

const MD: &str = "<div class=\"md\">";
pub const TAGS: [&str; 53] = [
    "b",
    "mark",
    "sup",
    "section",
    "details",
    "summary",
    "img",
    "span",
    "mrow",
    "mi",
    "mn",
    "mo",
    "mtext",
    "merror",
    "msup",
    "msub",
    "msubsup",
    "mfrac",
    "msqrt",
    "mroot",
    "munder",
    "mover",
    "munderover",
    "mtable",
    "mtr",
    "mtd",
    "math",
    "mspace",
    "p",
    "br",
    "h3",
    "h4",
    "h5",
    "h6",
    "ul",
    "ol",
    "li",
    "input",
    "pre",
    "code",
    "blockquote",
    "div",
    "table",
    "thead",
    "tbody",
    "tr",
    "th",
    "td",
    "strong",
    "em",
    "del",
    "a",
    "hr",
];
/// `data-l`(원문 줄 번호)을 달 수 있는 태그.
const LINED: [&str; 11] = ["p", "h3", "h4", "h5", "h6", "hr", "pre", "blockquote", "div", "details", "li"];
const VOID: [&str; 4] = ["br", "hr", "input", "img"];
const REL: &str = "noopener noreferrer";
const ENTITIES: [&str; 4] = ["amp", "lt", "gt", "quot"];
const CHARREFS: [&str; 1] = ["x27"];
const RAW_TEXT: [&str; 7] = ["script", "style", "xmp", "iframe", "noembed", "noframes", "plaintext"];
const RCDATA: [&str; 2] = ["textarea", "title"];
/// 변환기가 내는 태그 글 중 고정된 것. `<` 와 `>` 사이다.
const FIXED: [&str; 75] = [
    "div",
    "span",
    // 코드 구문 강조(hilite.rs)와 mermaid 블록 표시
    "span class=\"hc\"",
    "span class=\"hs\"",
    "span class=\"hn\"",
    "span class=\"hk\"",
    "span class=\"hi\"",
    "span class=\"hd\"",
    "pre class=\"mermaid\"",
    "div class=\"bx bx-board\"",
    "div class=\"bx bx-gallery\"",
    "div class=\"bx bx-cards bx-gallery\"",
    "div class=\"bx-lane\"",
    "div class=\"bx bx-stats\"",
    "div class=\"bx bx-cols\"",
    "div class=\"bx bx-cards\"",
    "div class=\"bx bx-steps\"",
    "div class=\"bx bx-type\"",
    "div class=\"bx-row\"",
    "p class=\"pics n1\"",
    "p class=\"pics n2\"",
    "p class=\"pics n3\"",
    "p class=\"cover\"",
    "span class=\"fig\"",
    "span class=\"cap\"",
    "sup class=\"fnref\"",
    "/sup",
    "section class=\"fns\"",
    "/section",
    "span class=\"in1\"",
    "span class=\"in2\"",
    "span class=\"in3\"",
    "span class=\"in4\"",
    "span class=\"in5\"",
    "span class=\"in6\"",
    "span class=\"eq\"",
    "span class=\"eqn\"",
    "span class=\"eqn auto\"",
    "/span",
    "mtable class=\"eqs\"",
    "mtd class=\"l\" columnalign=\"left\"",
    "mtd class=\"r\" columnalign=\"right\"",
    "mrow class=\"tc-red\"",
    "mrow class=\"tc-green\"",
    "mrow class=\"tc-blue\"",
    "mrow class=\"tc-orange\"",
    "mrow class=\"tc-gray\"",
    "math display=\"block\"",
    "mo movablelimits=\"true\"",
    "mover accent=\"true\"",
    "mfrac linethickness=\"0\"",
    "mi mathvariant=\"normal\"",
    "/mspace",
    "/div",
    "/details",
    "br",
    "hr",
    "li class=\"task\"",
    "div class=\"scroll\"",
    "input type=\"checkbox\" disabled",
    "input type=\"checkbox\" checked disabled",
    "p class=\"co-t\"",
    "div class=\"wcard\"",
    "div class=\"co co-note\"",
    "div class=\"co co-tip\"",
    "div class=\"co co-warn\"",
    "div class=\"co co-danger\"",
    "details class=\"co co-note\"",
    "details class=\"co co-tip\"",
    "details class=\"co co-warn\"",
    "details class=\"co co-danger\"",
    "details class=\"co co-note\" open",
    "details class=\"co co-tip\" open",
    "details class=\"co co-warn\" open",
    "details class=\"co co-danger\" open",
];
/// 배치 상자(mdhtml `layout_html`)와 표를 다르게 보기(`board_html`·`gallery_html`). 맨 `div` 는 단 나누기(`bx-row`)의 단 하나,
/// 맨 `span` 과 `b` 는 보드·카드의 「머리 값」 줄과 줄기의 개수다.
const BOXES: [&str; 10] = [
    "bx bx-stats",
    "bx bx-cols",
    "bx bx-cards",
    "bx bx-steps",
    "bx-row",
    "bx bx-board",
    "bx bx-gallery",
    "bx bx-cards bx-gallery",
    "bx-lane",
    "bx bx-type",
];
/// 알림 상자와 접는 문단의 색.
const TONES: [&str; 4] = ["co co-note", "co co-tip", "co co-warn", "co co-danger"];
/// `/?(...)` 갈래. 여는 것과 닫는 것 둘 다 된다.
const PAIRED: [&str; 43] = [
    "b",
    "mark",
    "summary",
    "mrow",
    "mi",
    "mn",
    "mo",
    "mtext",
    "merror",
    "msup",
    "msub",
    "msubsup",
    "mfrac",
    "msqrt",
    "mroot",
    "munder",
    "mover",
    "munderover",
    "mtable",
    "mtr",
    "mtd",
    "math",
    "p",
    "h3",
    "h4",
    "h5",
    "h6",
    "ul",
    "ol",
    "li",
    "pre",
    "code",
    "blockquote",
    "table",
    "thead",
    "tbody",
    "tr",
    "th",
    "td",
    "strong",
    "em",
    "del",
    "a",
];

type Attrs = Vec<(String, Option<String>)>;

fn ws(b: u8) -> bool {
    matches!(b, b'\t' | b'\n' | b'\r' | b'\x0c' | b' ')
}

/// `[^\x00-\x20\x7f\\]*` 전체.
fn plain(s: &str) -> bool {
    s.chars().all(|c| c > ' ' && c != '\x7f' && c != '\\')
}

/// `[Hh][Tt][Tt][Pp][Ss]?://...` 전체 일치.
fn web(href: &str) -> bool {
    let low = href.get(..8).unwrap_or(href).to_ascii_lowercase();
    let rest = if low.starts_with("https://") {
        &href[8..]
    } else if low.starts_with("http://") {
        &href[7..]
    } else {
        return false;
    };
    plain(rest)
}

/// `/(?!/)...` 전체 일치.
fn path(href: &str) -> bool {
    href.starts_with('/') && !href[1..].starts_with('/') && plain(&href[1..])
}

/// `dict(attrs) == want`. 키는 이미 겹치지 않는다.
fn same(a: &Attrs, want: &[(&str, Option<&str>)]) -> bool {
    a.len() == want.len() && want.iter().all(|(k, v)| a.iter().any(|(ak, av)| ak == k && av.as_deref() == *v))
}

fn link_ok(a: &Attrs) -> bool {
    let href = a.iter().find(|x| x.0 == "href").and_then(|x| x.1.clone()).unwrap_or_default();
    let of = |k: &str| a.iter().find(|x| x.0 == k).and_then(|x| x.1.as_deref());
    // 각주 부름과 돌아가기(mdhtml `with_notes`)
    if a.iter().any(|x| x.0 == "id") {
        return of("id").is_some_and(fnref_id) && href.strip_prefix('#').is_some_and(fn_id) && a.len() == 2;
    }
    if of("class") == Some("fnback") {
        return href.strip_prefix('#').is_some_and(fnref_id)
            && same(a, &[("class", Some("fnback")), ("href", Some(&href)), ("aria-label", Some("본문으로"))]);
    }
    if web(&href) {
        return same(a, &[("href", Some(&href)), ("rel", Some(REL))]);
    }
    // 이어진 곳이 없는 [[이름]](찾아 열거나 새 노트, mdhtml wiki_link)
    if href.starts_with("/open?name=") && a.iter().any(|x| x.0 == "class") {
        return path(&href) && same(a, &[("class", Some("wnew")), ("href", Some(&href))]);
    }
    // 같은 노트 안 제목(`[[#절]]`, mdhtml heading_id)
    if let Some(id) = href.strip_prefix('#') {
        return head_id(id) && same(a, &[("href", Some(&href))]);
    }
    path(&href) && same(a, &[("href", Some(&href))])
}

/// 제목 id(mdhtml `heading_id`). 비지 않고, 빈칸과 주소와 속성에서 뜻이 있는 글자가 없다.
fn head_id(v: &str) -> bool {
    !v.is_empty() && plain(v) && !v.contains(['"', '\'', '<', '>', '&', '#', '?', '%'])
}

/// 숫자 1~9자리 전체.
fn digits(v: &str) -> bool {
    (1..=9).contains(&v.len()) && v.bytes().all(|b| b.is_ascii_digit())
}

/// 각주 목록 항목 id `-fn-N`, 부른 자리 id `-fnref-N` 또는 `-fnref-N-K`(mdhtml `with_notes`).
fn fn_id(v: &str) -> bool {
    v.strip_prefix("-fn-").is_some_and(digits)
}

fn fnref_id(v: &str) -> bool {
    v.strip_prefix("-fnref-").is_some_and(|r| r.split_once('-').map_or(digits(r), |(n, k)| digits(n) && digits(k)))
}

/// 그림 너비. 1~2000 이나 1%~100%.
fn img_width(v: &str) -> bool {
    let (n, max) = v.strip_suffix('%').map_or((v, 2000), |n| (n, 100));
    digits(n) && !n.starts_with('0') && n.parse::<u32>().is_ok_and(|x| x <= max)
}

/// 붙여 넣은 그림의 주소. `/img/[0-9]{1,18}` 전체.
fn image_src(v: &str) -> bool {
    v.strip_prefix("/img/").is_some_and(|d| (1..=18).contains(&d.len()) && d.bytes().all(|b| b.is_ascii_digit()))
}

/// 수식 색. `#rgb`·`#rrggbb` 이거나 변환기가 아는 색 이름이다.
fn color(v: &str) -> bool {
    v.strip_prefix('#').is_some_and(|h| matches!(h.len(), 3 | 6) && h.bytes().all(|b| b.is_ascii_hexdigit()))
        || ["purple", "violet", "cyan", "teal", "magenta", "pink", "brown", "black"].contains(&v)
}

/// `[0-9.]{1,5}em` 전체.
fn em(v: &str) -> bool {
    v.strip_suffix("em").is_some_and(|d| (1..=5).contains(&d.len()) && d.bytes().all(|b| b.is_ascii_digit() || b == b'.'))
}

fn attrs_ok(tag: &str, attrs: &Attrs) -> bool {
    let mut keys: Vec<&str> = attrs.iter().map(|x| x.0.as_str()).collect();
    keys.sort_unstable();
    keys.dedup();
    if keys.len() < attrs.len() {
        return false;
    }
    // 고칠 수 있는 노트 본문(`render_live`)은 맨 바깥 블록과 목록 항목에 원문 줄 번호를 단다. 숫자 하나만 허락하고 나머지는 원래대로 본다
    if LINED.contains(&tag)
        && let Some(n) = attrs.iter().position(|x| x.0 == "data-l")
    {
        let v = attrs[n].1.as_deref().unwrap_or("");
        let mut rest = attrs.clone();
        rest.remove(n);
        // 맨 `div`(단 하나)는 맨 바깥 블록이 아니라 줄 번호가 붙지 않는다
        return (1..=6).contains(&v.len())
            && v.bytes().all(|b| b.is_ascii_digit())
            && !(tag == "div" && rest.is_empty())
            && attrs_ok(tag, &rest);
    }
    // dict(attrs) 는 같은 키의 마지막 값을 쓰지만 위에서 겹침을 이미 막았다
    match tag {
        "a" => link_ok(attrs),
        "ol" => {
            attrs.is_empty()
                || attrs.len() == 1 && attrs[0].0 == "start" && {
                    let v = attrs[0].1.as_deref().unwrap_or("");
                    (1..=9).contains(&v.len()) && v.bytes().all(|b| b.is_ascii_digit())
                }
        }
        "input" => {
            same(attrs, &[("type", Some("checkbox")), ("disabled", None)])
                || same(attrs, &[("type", Some("checkbox")), ("checked", None), ("disabled", None)])
        }
        "div" => attrs.is_empty() || ["scroll", "wcard"].iter().chain(&TONES).chain(&BOXES).any(|c| same(attrs, &[("class", Some(c))])),
        "details" => TONES.iter().any(|c| same(attrs, &[("class", Some(c))]) || same(attrs, &[("class", Some(c)), ("open", None)])),
        "p" => attrs.is_empty() || ["co-t", "pics n1", "pics n2", "pics n3", "cover"].iter().any(|c| same(attrs, &[("class", Some(c))])),
        "h3" | "h4" | "h5" | "h6" => {
            attrs.is_empty() || attrs.len() == 1 && attrs[0].0 == "id" && head_id(attrs[0].1.as_deref().unwrap_or(""))
        }
        "li" => {
            attrs.is_empty()
                || same(attrs, &[("class", Some("task"))])
                || attrs.len() == 1 && attrs[0].0 == "id" && fn_id(attrs[0].1.as_deref().unwrap_or(""))
        }
        "sup" => same(attrs, &[("class", Some("fnref"))]),
        "section" => same(attrs, &[("class", Some("fns"))]),
        "math" => attrs.is_empty() || same(attrs, &[("display", Some("block"))]),
        "mo" => attrs.is_empty() || same(attrs, &[("movablelimits", Some("true"))]),
        "mover" => attrs.is_empty() || same(attrs, &[("accent", Some("true"))]),
        "mfrac" => attrs.is_empty() || same(attrs, &[("linethickness", Some("0"))]),
        "mi" => attrs.is_empty() || same(attrs, &[("mathvariant", Some("normal"))]),
        "img" => {
            let of = |k: &str| attrs.iter().find(|x| x.0 == k).and_then(|x| x.1.as_deref());
            let width = of("width").map_or(Some(3), |w| img_width(w).then_some(4));
            width == Some(attrs.len()) && of("src").is_some_and(image_src) && of("alt").is_some() && of("loading") == Some("lazy")
        }
        "span" => {
            attrs.is_empty()
                || ["fig", "cap", "eq", "eqn", "eqn auto", "in1", "in2", "in3", "in4", "in5", "in6", "hc", "hs", "hn", "hk", "hi", "hd"]
                    .iter()
                    .any(|c| same(attrs, &[("class", Some(c))]))
        }
        "pre" => attrs.is_empty() || same(attrs, &[("class", Some("mermaid"))]),
        "mtable" => attrs.is_empty() || same(attrs, &[("class", Some("eqs"))]),
        "mtd" => {
            attrs.is_empty()
                || same(attrs, &[("class", Some("l")), ("columnalign", Some("left"))])
                || same(attrs, &[("class", Some("r")), ("columnalign", Some("right"))])
        }
        "mrow" => {
            attrs.is_empty()
                || ["tc-red", "tc-green", "tc-blue", "tc-orange", "tc-gray"].iter().any(|c| same(attrs, &[("class", Some(c))]))
                || attrs.len() == 1 && attrs[0].0 == "mathcolor" && color(attrs[0].1.as_deref().unwrap_or(""))
        }
        "mspace" => attrs.len() == 1 && attrs[0].0 == "width" && em(attrs[0].1.as_deref().unwrap_or("")),
        _ => attrs.is_empty(),
    }
}

/// 속성 값의 `&...;`. 변환기가 내는 다섯과 숫자만 푼다.
// ponytail: 다른 이름 엔티티는 그대로 둔다. 변환기는 & 를 늘 &amp; 로 내므로 href 판정이 바뀌지 않는다
fn unescape(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let named = [("&amp;", '&'), ("&lt;", '<'), ("&gt;", '>'), ("&quot;", '"'), ("&apos;", '\'')];
        if let Some((name, c)) = named.iter().find(|(n, _)| rest.starts_with(n)) {
            out.push(*c);
            rest = &rest[name.len()..];
            continue;
        }
        if let Some(num) = rest.strip_prefix("&#") {
            let (hex, digits) = match num.strip_prefix(['x', 'X']) {
                Some(h) => (true, h),
                None => (false, num),
            };
            let n = digits.bytes().take_while(|b| if hex { b.is_ascii_hexdigit() } else { b.is_ascii_digit() }).count();
            if let Some(c) = u32::from_str_radix(&digits[..n], if hex { 16 } else { 10 }).ok().and_then(char::from_u32).filter(|_| n > 0) {
                out.push(c);
                rest = &digits[n..];
                rest = rest.strip_prefix(';').unwrap_or(rest);
                continue;
            }
        }
        out.push('&');
        rest = &rest[1..];
    }
    out + rest
}

/// `md_check.Check`.
#[derive(Default)]
struct Check {
    open: Vec<String>,
    problems: Vec<String>,
    count: usize,
    found: usize,
    divs: i64,
}

impl Check {
    fn starttag(&mut self, tag: &str, attrs: &Attrs) {
        self.divs += i64::from(tag == "div");
        if self.open.is_empty() {
            if tag == "div" && attrs.len() == 1 && attrs[0].0 == "class" && attrs[0].1.as_deref() == Some("md") {
                self.found += 1;
                self.open.push(tag.to_owned());
            }
            return;
        }
        self.count += 1;
        if !TAGS.contains(&tag) {
            self.problems.push(format!("허락하지 않은 태그 {tag:?}"));
        } else if !attrs_ok(tag, attrs) {
            self.problems.push(format!("허락하지 않은 속성 {tag:?} {attrs:?}"));
        }
        if !VOID.contains(&tag) {
            self.open.push(tag.to_owned());
        }
    }

    fn startendtag(&mut self, tag: &str) {
        if !self.open.is_empty() {
            self.problems.push(format!("스스로 닫은 태그 {tag:?}"));
        }
    }

    fn endtag(&mut self, tag: &str) {
        self.divs -= i64::from(tag == "div");
        let Some(last) = self.open.last() else { return };
        if last == tag {
            self.open.pop();
        } else {
            self.problems.push(format!("짝이 맞지 않는 닫는 태그 {tag:?}, 열린 것 {last:?}"));
        }
    }

    fn data(&mut self, data: &str) {
        if !self.open.is_empty()
            && let Some(c) = data.chars().find(|c| "<>&\"'".contains(*c))
        {
            self.problems.push(format!("글 마디의 날것 글자 {c:?}"));
        }
    }

    fn entityref(&mut self, name: &str) {
        if !self.open.is_empty() && !ENTITIES.contains(&name) {
            self.problems.push(format!("허락하지 않은 엔티티 &{name};"));
        }
    }

    fn charref(&mut self, name: &str) {
        if !self.open.is_empty() && !CHARREFS.contains(&name) {
            self.problems.push(format!("허락하지 않은 엔티티 &#{name};"));
        }
    }

    /// 주석, 선언, 처리 지시.
    fn strange(&mut self, what: &str) {
        if !self.open.is_empty() {
            self.problems.push(what.to_owned());
        }
    }
}

type Attr = (usize, Option<(usize, usize)>, usize);

/// `attrfind_tolerant` 한 번. `(이름 끝, 값, 끝)`. 이름은 `k` 에서 시작한다. `slash_end` 는 locatetagend 의 `[\t\n\r\f /]*` 꼬리다.
fn attr_at(b: &[u8], k: usize, slash_end: bool) -> Option<Attr> {
    let n = b.len();
    if k == 0 || k >= n || !matches!(b[k - 1], b'\'' | b'"' | b'/') && !ws(b[k - 1]) || ws(b[k]) || b[k] == b'/' || b[k] == b'>' {
        return None;
    }
    let mut p = k + 1;
    while p < n && !(ws(b[p]) || matches!(b[p], b'/' | b'=' | b'>')) {
        p += 1;
    }
    let name_end = p;
    let mut value = None;
    let mut q = p;
    while q < n && ws(b[q]) {
        q += 1;
    }
    if q < n && b[q] == b'=' {
        q += 1;
        while q < n && ws(b[q]) {
            q += 1;
        }
        if q < n && matches!(b[q], b'\'' | b'"') {
            if let Some(e) = b[q + 1..].iter().position(|c| *c == b[q]) {
                value = Some((q, q + e + 2));
                p = q + e + 2;
            }
        } else {
            let start = q;
            while q < n && !(b[q] == b'>' || ws(b[q])) {
                q += 1;
            }
            value = Some((start, q));
            p = q;
        }
    }
    while p < n && (ws(b[p]) || b[p] == b'/' && (slash_end || b.get(p + 1) != Some(&b'>'))) {
        p += 1;
    }
    Some((name_end, value, p))
}

/// `locatetagend.match(rawdata, p).end()`. `p` 는 태그 이름 첫 글자다.
fn tag_end(b: &[u8], mut p: usize) -> usize {
    let n = b.len();
    p += 1;
    while p < n && !(ws(b[p]) || b[p] == b'/' || b[p] == b'>') {
        p += 1;
    }
    while p < n && (ws(b[p]) || b[p] == b'/') {
        p += 1;
    }
    while let Some((_, _, end)) = attr_at(b, p, true) {
        p = end;
    }
    if p < n && b[p] == b'>' { p + 1 } else { p }
}

/// `tagfind_tolerant`. `(소문자 이름, 끝)`.
fn tag_name(s: &str, p: usize) -> (String, usize) {
    let b = s.as_bytes();
    let mut q = p + 1;
    while q < b.len() && !(ws(b[q]) || b[q] == b'/' || b[q] == b'>') {
        q += 1;
    }
    let name = s[p..q].to_ascii_lowercase();
    while q < b.len() && (ws(b[q]) || b[q] == b'/' && b.get(q + 1) != Some(&b'>')) {
        q += 1;
    }
    (name, q)
}

struct Parser<'a> {
    s: &'a str,
    cdata: Option<String>,
}

impl Parser<'_> {
    /// 다음 `<` 나 `&` 의 자리. 날글 요소 안이면 그 닫는 태그 자리다. 없으면 `None`.
    fn interesting(&self, i: usize) -> Option<usize> {
        let b = self.s.as_bytes();
        let Some(elem) = &self.cdata else { return b[i..].iter().position(|c| *c == b'<' || *c == b'&').map(|p| i + p) };
        if elem == "plaintext" {
            return Some(b.len());
        }
        let close = format!("</{elem}");
        let escapable = RCDATA.contains(&elem.as_str());
        (i..b.len()).find(|&p| {
            escapable && b[p] == b'&'
                || b[p..].len() > close.len()
                    && b[p..p + close.len()].eq_ignore_ascii_case(close.as_bytes())
                    && (ws(b[p + close.len()]) || matches!(b[p + close.len()], b'/' | b'>'))
        })
    }

    fn starttag(&mut self, i: usize, c: &mut Check) -> Option<usize> {
        let (s, b) = (self.s, self.s.as_bytes());
        let endpos = tag_end(b, i + 1);
        if b[endpos - 1] != b'>' {
            return None;
        }
        let (tag, mut k) = tag_name(s, i + 1);
        let mut attrs = Attrs::new();
        while k < endpos {
            let Some((name_end, value, end)) = attr_at(b, k, false) else { break };
            let value = value.map(|(a, z)| {
                let v = &s[a..z];
                let v = if v.len() >= 2 && (v.starts_with('\'') && v.ends_with('\'') || v.starts_with('"') && v.ends_with('"')) {
                    &v[1..v.len() - 1]
                } else {
                    v
                };
                unescape(v)
            });
            attrs.push((s[k..name_end].to_ascii_lowercase(), value));
            k = end;
        }
        let end = s[k..endpos].trim();
        if end != ">" && end != "/>" {
            c.data(&s[i..endpos]);
            return Some(endpos);
        }
        if end == "/>" {
            c.startendtag(&tag);
        } else {
            c.starttag(&tag, &attrs);
            if RAW_TEXT.contains(&tag.as_str()) || RCDATA.contains(&tag.as_str()) {
                self.cdata = Some(tag);
            }
        }
        Some(endpos)
    }

    fn endtag(&mut self, i: usize, c: &mut Check) -> Option<usize> {
        let b = self.s.as_bytes();
        let gt = b[i + 2..].iter().position(|x| *x == b'>')?;
        if !b.get(i + 2).is_some_and(u8::is_ascii_alphabetic) {
            if b[i + 2] == b'>' {
                return Some(i + 3);
            }
            c.strange("주석");
            return Some(i + 2 + gt + 1);
        }
        let j = tag_end(b, i + 2);
        if b[j - 1] != b'>' {
            return None;
        }
        c.endtag(&tag_name(self.s, i + 2).0);
        self.cdata = None;
        Some(j)
    }

    /// `<!` 로 시작하는 것. 주석, CDATA, 선언, 엉터리 주석.
    fn markup(&self, i: usize, c: &mut Check) -> Option<usize> {
        let s = self.s;
        let find = |pat: &str, from: usize| s.get(from..).and_then(|t| t.find(pat)).map(|p| from + p);
        if s[i..].starts_with("<!--") {
            if s[i + 4..].starts_with('>') || s[i + 4..].starts_with("->") {
                c.strange("주석");
                return Some(i + 4 + if s[i + 4..].starts_with('>') { 1 } else { 2 });
            }
            let close = [find("-->", i + 4).map(|p| (p, p + 3)), find("--!>", i + 4).map(|p| (p, p + 4))].into_iter().flatten().min()?;
            c.strange("주석");
            return Some(close.1);
        }
        if s[i..].starts_with("<![CDATA[") {
            let end = find("]]>", i + 9)?;
            c.strange("선언");
            return Some(end + 3);
        }
        if s.get(i..i + 9).is_some_and(|t| t.eq_ignore_ascii_case("<!doctype")) {
            let end = find(">", i + 9)?;
            c.strange("선언");
            return Some(end + 1);
        }
        let end = find(">", i + 2)?;
        c.strange("주석");
        Some(end + 1)
    }

    /// 끝까지 닫히지 않은 것. `goahead(end=True)` 의 `k < 0` 갈래다. 닫히지 않은 여는 태그는 뒤를 버린다.
    fn unclosed(&self, i: usize, c: &mut Check) {
        let (s, b) = (&self.s[i..], self.s.as_bytes());
        let letter = |at: usize| b.get(i + at).is_some_and(u8::is_ascii_alphabetic);
        if letter(1) {
        } else if s == "</" {
            c.data("</");
        } else if s.starts_with("</") {
            if !letter(2) {
                c.strange("주석");
            }
        } else if s.starts_with("<![CDATA[") || s.get(..9).is_some_and(|t| t.eq_ignore_ascii_case("<!doctype")) {
            c.strange("선언");
        } else if s.starts_with("<!") {
            c.strange("주석");
        } else {
            c.strange("처리 지시");
        }
    }

    fn run(&mut self, c: &mut Check) {
        let (s, b, n) = (self.s, self.s.as_bytes(), self.s.len());
        let mut i = 0;
        while i < n {
            let j = match self.interesting(i) {
                Some(j) => j,
                None if self.cdata.is_some() => break,
                None => n,
            };
            if i < j {
                c.data(&s[i..j]);
            }
            i = j;
            if i == n {
                break;
            }
            if b[i] == b'<' {
                let k = if b.get(i + 1).is_some_and(u8::is_ascii_alphabetic) {
                    self.starttag(i, c)
                } else if s[i..].starts_with("</") {
                    self.endtag(i, c)
                } else if s[i..].starts_with("<?") {
                    s[i + 2..].find('>').map(|p| {
                        c.strange("처리 지시");
                        i + 2 + p + 1
                    })
                } else if s[i..].starts_with("<!") {
                    self.markup(i, c)
                } else {
                    c.data("<");
                    Some(i + 1)
                };
                i = k.unwrap_or_else(|| {
                    self.unclosed(i, c);
                    n
                });
            } else if s[i..].starts_with("&#") {
                let hex = matches!(b.get(i + 2), Some(b'x' | b'X'));
                let from = i + 2 + usize::from(hex);
                let digits = b[from..].iter().take_while(|x| if hex { x.is_ascii_hexdigit() } else { x.is_ascii_digit() }).count();
                let stop = from + digits;
                if digits > 0 && stop < n && !b[stop].is_ascii_hexdigit() {
                    c.charref(&s[i + 2..stop]);
                    i = if b[stop] == b';' { stop + 1 } else { stop };
                } else if digits > 0 {
                    c.charref(&s[i + 2..]);
                    i = n;
                } else if i + 3 < n {
                    c.data("&#");
                    i += 2;
                } else {
                    break;
                }
            } else {
                let name = b[i + 1..].iter().take_while(|x| x.is_ascii_alphanumeric() || **x == b'-' || **x == b'.').count();
                let mut stop = i + 1 + name;
                // 끝에 닿으면 정규식은 이름을 줄여 마지막 - 나 . 를 끝 글자로 삼는다
                if name > 0
                    && stop == n
                    && let Some(p) = b[i + 2..stop].iter().rposition(|x| *x == b'-' || *x == b'.')
                {
                    stop = i + 2 + p;
                }
                if name > 0 && b[i + 1].is_ascii_alphabetic() && stop < n {
                    c.entityref(&s[i + 1..stop]);
                    i = if b[stop] == b';' { stop + 1 } else { stop };
                } else if b.get(i + 1).is_some_and(|x| x.is_ascii_alphabetic() || *x == b'#') {
                    c.entityref(&s[i + 1..]);
                    i = n;
                } else if i + 1 < n {
                    c.data("&");
                    i += 1;
                } else {
                    break;
                }
            }
        }
        if i < n {
            c.data(&s[i..]);
        }
    }
}

/// 태그 글에서 원문 줄 번호(` data-l="숫자"`) 하나를 뺀다. 줄 번호를 달 수 있는 태그에서만 뺀다.
fn unlined(inner: &str) -> String {
    let Some(at) = inner.find(" data-l=\"") else { return inner.to_owned() };
    let rest = &inner[at + 9..];
    let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
    let named = LINED.contains(&inner[..at].split(' ').next().unwrap_or(""));
    match (named, (1..=6).contains(&digits) && rest[digits..].starts_with('"')) {
        (true, true) => format!("{}{}", &inner[..at], &rest[digits + 1..]),
        _ => inner.to_owned(),
    }
}

/// `TAG_TEXT.match(page, lt)` 의 끝. 모든 갈래가 첫 `>` 에서 끝난다.
fn tag_text(page: &str, lt: usize) -> Option<usize> {
    let gt = lt + page[lt..].find('>')?;
    let inner = unlined(&page[lt + 1..gt]);
    let inner = inner.as_str();
    let ok = PAIRED.contains(&inner)
        || inner.strip_prefix('/').is_some_and(|t| PAIRED.contains(&t))
        || FIXED.contains(&inner)
        || inner
            .strip_prefix("ol start=\"")
            .and_then(|r| r.strip_suffix('"'))
            .is_some_and(|d| (1..=9).contains(&d.len()) && d.bytes().all(|x| x.is_ascii_digit()))
        || inner.strip_prefix("mspace width=\"").and_then(|r| r.strip_suffix('"')).is_some_and(em)
        || inner.strip_prefix("img src=\"").and_then(|r| r.strip_suffix("\" loading=\"lazy\"")).is_some_and(|r| {
            let r = r.rsplit_once("\" width=\"").filter(|(_, w)| img_width(w)).map_or(r, |(r, _)| r);
            r.split_once("\" alt=\"").is_some_and(|(src, alt)| image_src(src) && !alt.contains(['<', '>', '"']))
        })
        || inner.strip_prefix("li id=\"").and_then(|r| r.strip_suffix('"')).is_some_and(fn_id)
        || inner
            .strip_prefix("a id=\"")
            .and_then(|r| r.split_once("\" href=\"#"))
            .is_some_and(|(id, r)| fnref_id(id) && r.strip_suffix('"').is_some_and(fn_id))
        || inner
            .strip_prefix("a class=\"fnback\" href=\"#")
            .and_then(|r| r.strip_suffix("\" aria-label=\"본문으로\""))
            .is_some_and(fnref_id)
        || inner.strip_prefix("mrow mathcolor=\"").and_then(|r| r.strip_suffix('"')).is_some_and(color)
        || ["h3", "h4", "h5", "h6"]
            .iter()
            .any(|h| inner.strip_prefix(h).and_then(|r| r.strip_prefix(" id=\"")).and_then(|r| r.strip_suffix('"')).is_some_and(head_id))
        || inner
            .strip_prefix("a class=\"wnew\" href=\"/open?name=")
            .is_some_and(|r| r.find('"').is_some_and(|q| !r[..q].contains(['<', '>']) && &r[q..] == "\""))
        || inner.strip_prefix("a href=\"").is_some_and(|r| {
            r.find('"').is_some_and(|q| !r[..q].contains(['<', '>']) && matches!(&r[q..], "\"" | "\" rel=\"noopener noreferrer\""))
        });
    ok.then_some(gt + 1)
}

fn lexical(page: &str) -> Vec<String> {
    let mut problems = Vec::new();
    for (start, _) in page.match_indices(MD) {
        let (mut at, mut depth) = (start + MD.len(), 0);
        while let Some(lt) = page[at..].find('<').map(|p| at + p) {
            let Some(end) = tag_text(page, lt) else {
                problems.push(format!("변환기가 내지 않는 태그 글 {:?}", page[lt..].chars().take(40).collect::<String>()));
                break;
            };
            let tag = format!("<{}>", unlined(&page[lt + 1..end - 1]));
            let tag = tag.as_str();
            at = end;
            if tag == "</div>" {
                if depth == 0 {
                    break;
                }
                depth -= 1;
            }
            depth += i32::from(tag == "<div>" || tag.starts_with("<div "));
        }
        if page.starts_with(MD) && (start != 0 || at != page.len()) {
            problems.push("md 감싸기가 입력 끝에서 닫히지 않아요".to_owned());
        }
    }
    problems
}

/// `md_check.check(page)`. `(어긴 것들, div.md 안 요소 수)`.
pub fn check(page: &str) -> (Vec<String>, usize) {
    let mut c = Check::default();
    Parser { s: page, cdata: None }.run(&mut c);
    let mut problems = std::mem::take(&mut c.problems);
    if !c.open.is_empty() {
        problems.push(format!("닫히지 않은 태그 {:?}", c.open));
    }
    if c.divs != 0 {
        problems.push(format!("div 를 연 수와 닫은 수가 달라요({:+})", c.divs));
    }
    problems.extend(lexical(page));
    if c.found == 0 {
        problems.push("md 본문이 없어요".to_owned());
    }
    (problems, c.count)
}
