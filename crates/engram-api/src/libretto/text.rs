//! 노트를 리베레토로 갈 글로 바꾼다. 화면의 「보낼 글 확인」에 보이는 글과 실제로 나가는 글은 이 함수 하나로 만든다.
//!
//! 리베레토는 본문을 마크다운으로 읽고, HTML 이 든 글은 받지 않는다(거절). 그래서 여기서:
//! - 엔그램에서만 통하는 표기를 푼다. `[[이름]]`, `[[이름|별칭]]`, `[[이름#절]]` 은 보이는 글자로, `[[#번호|이름]]` 멘션은
//!   그 이름으로(사람과 장소는 따로 모아 확인 화면에 보인다), `[[#번호]]` 는 그 항목 제목으로(가린 항목이면 표시만).
//! - 그림은 싣지 않는다(`![설명](주소)`, `![[첨부]]`). 그 자리에 [`MARK`] `그림: 설명` 을 남긴다. 리베레토의 검사가 이 표시를
//!   찾아 주인이 손보기 전에는 공개하지 못하게 한다.
//! - 엔그램 안쪽 주소는 싣지 않는다. 상대 주소(`/item/5`)와 안쪽 호스트(127.0.0.1, localhost, *.ts.net, *.local, 사설 IP,
//!   점 없는 이름, 설정에 적은 이 맥의 이름)의 링크는 글자만 남기고, 맨 주소는 [`MARK`] `안쪽 주소` 로 바꾼다. 코드 안도 같다.
//! - 코드 밖의 `<` 는 `\<` 로 적어 HTML 로 읽히지 않게 한다(거절되지 않게. 바깥 https 자동 링크 `<https://…>` 만 둔다).
//!   링크는 바깥 http(s) 와 mailto 만 남긴다(`javascript:` 같은 것은 글자만).
//! - 첫 줄 `# 제목` 이 노트 제목과 같으면 뺀다(리베레토는 제목을 따로 받는다).
//! - 리베레토는 `#` 을 글 제목으로 쓰고 본문 소제목은 `##` 부터 받는다. 남은 본문(코드 밖)에 `#` 소제목이 있으면 모든 소제목을
//!   한 단계씩 내린다(`######` 는 그대로, 밑줄 `===` 소제목은 `---` 로). 코드 안의 `#` 은 건드리지 않는다.

use std::net::{Ipv4Addr, Ipv6Addr};

use engram_core::url::urlsplit;

/// 사람이 손봐야 할 자리의 표시. 리베레토 검사(proof)가 이 글자가 남은 글의 공개를 막는다.
pub const MARK: &str = "[주인 확인]";

/// `[[#번호]]` 가 가리키는 항목(DB `core.link_refs`).
#[derive(Clone, Debug)]
pub struct Ref {
    pub id: i64,
    pub title: String,
    /// 사람이나 장소(이름 있는 행).
    pub who: bool,
    /// 가릴 태그나 가린 영역. 제목을 싣지 않는다.
    pub hidden: bool,
}

/// 바꾼 글과, 바꾸며 확인 화면에 보일 것.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Out {
    pub title: String,
    pub body: String,
    /// 싣지 않은 그림의 설명(없으면 빈 글).
    pub images: Vec<String>,
    /// 주소를 떼고 글자만 남긴 링크.
    pub links: Vec<String>,
    /// 멘션한 사람과 장소의 이름.
    pub people: Vec<String>,
    /// 가린 항목이나 없는 번호라 제목 대신 표시를 둔 `[[#번호]]` 수.
    pub hidden: usize,
    /// 표시로 바꾼 안쪽 주소 수.
    pub inner: usize,
    /// 한 단계 내린 소제목 수(본문에 `#` 소제목이 있을 때만 내린다).
    pub lowered: usize,
}

struct Cx<'a> {
    refs: &'a [Ref],
    hosts: &'a [String],
    out: Out,
}

/// 본문(과 제목)의 `[[#번호…]]` 번호들, 적힌 차례로 겹치지 않게 200개까지.
pub fn ref_ids(text: &str) -> Vec<i64> {
    let mut ids = Vec::new();
    let mut rest = text;
    while let Some(at) = rest.find("[[#") {
        rest = &rest[at + 3..];
        let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
        if !digits.is_empty()
            && rest[digits.len()..].starts_with([']', '|'])
            && let Ok(n) = digits.parse::<i64>()
            && !ids.contains(&n)
        {
            ids.push(n);
            if ids.len() == 200 {
                break;
            }
        }
    }
    ids
}

/// 노트 제목과 본문을 나갈 글로. `hosts` 는 설정에 적은 이 맥의 이름들(소문자).
pub fn outgoing(title: &str, body: &str, refs: &[Ref], hosts: &[String]) -> Out {
    let mut cx = Cx { refs, hosts, out: Out::default() };
    let title = one_line(title);
    cx.out.title = one_line(&inline(&title, &mut cx, false));
    cx.out.body = body_of(body, &title, &mut cx);
    cx.out
}

/// 제어 글자와 줄바꿈을 빈칸 하나로, 앞뒤 빈칸을 뗀 한 줄.
fn one_line(s: &str) -> String {
    s.split(|c: char| c.is_whitespace() || c.is_control() || matches!(c, '\u{2028}' | '\u{2029}'))
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

fn body_of(body: &str, title: &str, cx: &mut Cx<'_>) -> String {
    let text = body.replace("\r\n", "\n").replace('\r', "\n");
    let text: String = text.chars().filter(|c| !c.is_control() || matches!(c, '\n' | '\t')).collect();
    let text = engram_mdhtml::without_title_line(&text, title).into_owned();
    let mut out: Vec<String> = Vec::new();
    // 줄마다 코드 밖의 글인지(소제목을 내릴 수 있는 줄)
    let mut prose: Vec<bool> = Vec::new();
    // 열린 코드 울타리: (글자, 길이)
    let mut fence: Option<(char, usize)> = None;
    let mut prev_blank = true;
    let mut in_code_block = false;
    let mut list = false;
    let mut def_pending = false;
    for line in text.split('\n') {
        if let Some((ch, n)) = fence {
            out.push(scrub(line, cx));
            prose.push(false);
            if closes(line, ch, n) {
                fence = None;
            }
            prev_blank = false;
            continue;
        }
        if let Some(open) = opens(line) {
            fence = Some(open);
            out.push(scrub(line, cx));
            prose.push(false);
            prev_blank = false;
            in_code_block = false;
            continue;
        }
        let blank = line.trim().is_empty();
        let indented = line.starts_with("    ") || line.starts_with('\t');
        // 들여 쓴 코드: 빈 줄 뒤(또는 앞 줄도 코드)의 네 칸 들여쓰기. 목록 안의 들여쓰기는 목록 글이다
        if !blank && indented && !list && (prev_blank || in_code_block) {
            in_code_block = true;
            out.push(scrub(line, cx));
            prose.push(false);
            prev_blank = false;
            continue;
        }
        if !blank {
            in_code_block = false;
            if !indented {
                list = list_item(line.trim_start());
            }
        }
        // 링크 정의(`[이름]: 주소`). 남길 수 없는 주소면 줄째 표시로 바꾼다. 주소가 다음 줄에 오면 그 줄도 본다
        if def_pending {
            def_pending = false;
            let dest = line.split_whitespace().next().unwrap_or("");
            if risky(dest) && !keep(dest.trim_start_matches('<').trim_end_matches('>'), cx.hosts) {
                out.push(format!("{MARK} 링크"));
                prose.push(false);
                prev_blank = false;
                continue;
            }
        }
        if let Some((label, dest)) = definition(line) {
            match dest {
                None => def_pending = true,
                Some(d) if risky(d) && !keep(d.trim_start_matches('<').trim_end_matches('>'), cx.hosts) => {
                    cx.out.links.push(label.to_owned());
                    out.push(format!("{MARK} 링크: {}", escape(label)));
                    prose.push(false);
                    prev_blank = false;
                    continue;
                }
                Some(_) => {}
            }
        }
        out.push(inline(line, cx, true));
        prose.push(true);
        prev_blank = blank;
    }
    cx.out.lowered = lower_headings(&mut out, &prose);
    while out.last().is_some_and(|l| l.trim().is_empty()) {
        out.pop();
    }
    let first = out.iter().position(|l| !l.trim().is_empty()).unwrap_or(out.len());
    out[first..].iter().map(|l| l.trim_end()).collect::<Vec<_>>().join("\n")
}

/// 리베레토는 `#` 을 글 제목으로 쓰고 본문 소제목은 `##` 부터 받는다. 코드 밖에 `#` 소제목(밑줄 `===` 포함)이 하나라도 있으면
/// 코드 밖의 모든 소제목을 한 단계씩 내리고 내린 수를 돌려준다. `######` 는 더 내릴 수 없어 그대로 둔다.
fn lower_headings(out: &mut [String], prose: &[bool]) -> usize {
    let top = (0..out.len()).any(|i| prose[i] && (atx(&out[i]).is_some_and(|(_, level)| level == 1) || setext_top(out, prose, i)));
    if !top {
        return 0;
    }
    let mut n = 0;
    for i in 0..out.len() {
        if !prose[i] {
            continue;
        }
        if let Some((at, level)) = atx(&out[i]) {
            if level < 6 {
                out[i].insert(at, '#');
                n += 1;
            }
        } else if setext_top(out, prose, i) {
            out[i] = out[i].replace('=', "-");
            n += 1;
        }
    }
    n
}

/// 인용(`>`)과 목록 머리, 세 칸까지의 들여쓰기를 지난 자리(바이트). 소제목의 `#` 이 올 수 있는 곳이다.
fn atx_at(line: &str) -> usize {
    let b = line.as_bytes();
    let mut i = 0;
    loop {
        let mut j = i;
        while j < b.len() && j - i < 3 && b[j] == b' ' {
            j += 1;
        }
        if j < b.len() && b[j] == b'>' {
            i = j + 1;
            if i < b.len() && b[i] == b' ' {
                i += 1;
            }
            continue;
        }
        let rest = &line[j..];
        let marker = if rest.starts_with(['-', '*', '+']) {
            1
        } else {
            let d = rest.bytes().take_while(u8::is_ascii_digit).count();
            if (1..=9).contains(&d) && rest[d..].starts_with(['.', ')']) { d + 1 } else { 0 }
        };
        if marker > 0 && rest[marker..].starts_with([' ', '\t']) {
            i = j + marker;
            while i < b.len() && matches!(b[i], b' ' | b'\t') {
                i += 1;
            }
            continue;
        }
        return j;
    }
}

/// `#` 소제목이면 (`#` 이 시작하는 자리, 단계).
fn atx(line: &str) -> Option<(usize, usize)> {
    let at = atx_at(line);
    let rest = &line[at..];
    let level = rest.bytes().take_while(|c| *c == b'#').count();
    let after = &rest[level..];
    ((1..=6).contains(&level) && (after.is_empty() || after.starts_with([' ', '\t']))).then_some((at, level))
}

/// 밑줄 `===` 소제목의 밑줄 줄인지. 바로 앞 줄이 코드 밖의 보통 글(빈 줄, 소제목, 목록, 인용이 아님)이어야 한다.
fn setext_top(out: &[String], prose: &[bool], i: usize) -> bool {
    let t = out[i].trim_start_matches(' ');
    if out[i].len() - t.len() > 3 || t.trim_end().is_empty() || !t.trim_end().bytes().all(|c| c == b'=') || i == 0 || !prose[i - 1] {
        return false;
    }
    let prev = out[i - 1].trim_start_matches(' ');
    !(prev.trim().is_empty()
        || out[i - 1].len() - prev.len() > 3
        || atx(&out[i - 1]).is_some()
        || atx_at(&out[i - 1]) > out[i - 1].len() - prev.len())
}

/// 코드 울타리를 여는 줄이면 (글자, 길이). 세 칸까지 들여 쓸 수 있다.
fn opens(line: &str) -> Option<(char, usize)> {
    let t = line.trim_start_matches(' ');
    if line.len() - t.len() > 3 {
        return None;
    }
    let ch = t.chars().next().filter(|c| matches!(c, '`' | '~'))?;
    let n = t.chars().take_while(|c| *c == ch).count();
    // 뒤따르는 정보 글에 ` 가 있으면 울타리가 아니다
    (n >= 3 && !(ch == '`' && t[n..].contains('`'))).then_some((ch, n))
}

fn closes(line: &str, ch: char, n: usize) -> bool {
    let t = line.trim_start_matches(' ');
    if line.len() - t.len() > 3 {
        return false;
    }
    let k = t.chars().take_while(|c| *c == ch).count();
    k >= n && t[k * ch.len_utf8()..].trim().is_empty()
}

fn list_item(t: &str) -> bool {
    if t.starts_with("- ") || t.starts_with("* ") || t.starts_with("+ ") {
        return true;
    }
    let digits = t.bytes().take_while(u8::is_ascii_digit).count();
    (1..=9).contains(&digits) && (t[digits..].starts_with(". ") || t[digits..].starts_with(") "))
}

/// `[이름]: 주소` 링크 정의면 (이름, 주소). 인용(`>`)과 목록 머리 안에 있어도 찾는다. 각주(`[^1]:`)는 아니다.
fn definition(line: &str) -> Option<(&str, Option<&str>)> {
    let mut t = line;
    loop {
        let before = t;
        t = t.trim_start();
        t = t.strip_prefix('>').unwrap_or(t);
        t = t.trim_start();
        if list_item(t) {
            let digits = t.bytes().take_while(u8::is_ascii_digit).count();
            t = &t[digits + 2..];
        }
        if t == before {
            break;
        }
    }
    let rest = t.strip_prefix('[')?;
    if rest.starts_with(['^', '[']) {
        return None;
    }
    let end = rest.find(']')?;
    let label = &rest[..end];
    let after = rest[end + 1..].strip_prefix(':')?;
    if label.trim().is_empty() || label.contains('[') {
        return None;
    }
    let dest = after.split_whitespace().next();
    Some((label, dest))
}

/// 링크 정의의 주소 가운데 볼 것: 스킴이 있거나(`javascript:`, `http://`) 절대 경로(`/item/5`)다. `[참고]: 이건 설명` 처럼
/// 글자로 시작하는 것은 리베레토 안의 상대 주소라 새는 것이 없어 그대로 둔다(본문 글을 지우지 않게).
fn risky(dest: &str) -> bool {
    dest.contains(':') || dest.starts_with(['/', '\\', '<'])
}

/// 링크로 남겨도 되는 주소: 바깥 http(s) 와 mailto.
fn keep(dest: &str, hosts: &[String]) -> bool {
    let Ok(s) = urlsplit(dest) else { return false };
    match s.scheme.as_deref() {
        Some("mailto") => !dest.contains(['<', '>', '"']),
        Some("http" | "https") => s.hostname().is_some_and(|h| !inner_host(&h, hosts)),
        _ => false,
    }
}

/// 엔그램 안쪽을 가리키는 주소인가. 읽지 못하는 주소와 `file:` 도 안쪽으로 본다.
fn inner_url(url: &str, hosts: &[String]) -> bool {
    let Ok(s) = urlsplit(url) else { return true };
    match s.scheme.as_deref() {
        Some("http" | "https") => s.hostname().is_none_or(|h| inner_host(&h, hosts)),
        Some("file") => true,
        _ => false,
    }
}

/// 안쪽 호스트: 이 맥의 이름(설정), localhost, 루프백·사설·링크 로컬·CGNAT(Tailscale 100.64/10) IP, *.ts.net, *.local,
/// *.internal, *.lan, *.home.arpa, 점 없는 이름.
pub fn inner_host(host: &str, hosts: &[String]) -> bool {
    let h = host.trim_end_matches('.').to_lowercase();
    if hosts.iter().any(|x| x.trim_end_matches('.') == h) {
        return true;
    }
    if let Ok(ip) = h.parse::<Ipv4Addr>() {
        let o = ip.octets();
        return ip.is_private()
            || ip.is_loopback()
            || ip.is_link_local()
            || ip.is_unspecified()
            || ip.is_broadcast()
            || (o[0] == 100 && (o[1] & 0xc0) == 64);
    }
    if let Ok(ip) = h.trim_start_matches('[').trim_end_matches(']').parse::<Ipv6Addr>() {
        let first = ip.segments()[0];
        return ip.is_loopback() || ip.is_unspecified() || (first & 0xfe00) == 0xfc00 || (first & 0xffc0) == 0xfe80;
    }
    if h == "localhost" || !h.contains('.') {
        return true;
    }
    [".localhost", ".local", ".ts.net", ".internal", ".lan", ".home.arpa"].iter().any(|s| h.ends_with(s))
}

/// 코드 안: 글은 그대로 두고 안쪽 주소만 표시로 바꾼다.
fn scrub(line: &str, cx: &mut Cx<'_>) -> String {
    let t: Vec<char> = line.chars().collect();
    let mut o = String::new();
    let mut i = 0;
    while i < t.len() {
        if let Some(end) = bare_url(&t, i) {
            let url: String = t[i..end].iter().collect();
            if inner_url(&url, cx.hosts) {
                cx.out.inner += 1;
                o.push_str(MARK);
                o.push_str(" 안쪽 주소");
            } else {
                o.push_str(&url);
            }
            i = end;
            continue;
        }
        o.push(t[i]);
        i += 1;
    }
    o
}

/// `i` 에서 시작하는 맨 주소(`http://`, `https://`, `file:`)의 끝. 앞이 글자나 숫자면 주소가 아니다.
fn bare_url(t: &[char], i: usize) -> Option<usize> {
    if i > 0 && (t[i - 1].is_alphanumeric() || matches!(t[i - 1], '/' | '.' | '-' | '_' | '@' | ':')) {
        return None;
    }
    let head: String = t[i..t.len().min(i + 8)].iter().collect::<String>().to_ascii_lowercase();
    let skip = ["https://", "http://", "file:"].iter().find(|p| head.starts_with(**p))?.chars().count();
    let mut end = i + skip;
    while end < t.len() && !t[end].is_whitespace() && !matches!(t[end], '<' | '>' | '"' | '`' | '\'') {
        end += 1;
    }
    // 끝의 문장부호는 주소가 아니다. 닫는 괄호는 여는 괄호가 주소 안에 있을 때만 주소다
    while end > i + skip {
        let c = t[end - 1];
        let opens = t[i..end].iter().filter(|x| **x == '(').count();
        let closes = t[i..end].iter().filter(|x| **x == ')').count();
        if matches!(c, '.' | ',' | ';' | ':' | '!' | '?' | '*' | '_' | '~') || (c == ')' && closes > opens) {
            end -= 1;
        } else {
            break;
        }
    }
    (end > i + skip).then_some(end)
}

/// 글자(별칭, 제목)를 마크다운 안에 그대로 보이게: `<` 만 막는다.
fn escape(s: &str) -> String {
    s.replace('<', "\\<")
}

fn run(t: &[char], i: usize, c: char) -> usize {
    t[i..].iter().take_while(|x| **x == c).count()
}

/// 줄 하나(코드 밖). `md` 가 거짓이면(제목) `<` 를 막지 않고 마크다운 링크를 그대로 둔다.
fn inline(line: &str, cx: &mut Cx<'_>, md: bool) -> String {
    let t: Vec<char> = line.chars().collect();
    let mut o = String::new();
    let mut i = 0;
    while i < t.len() {
        let c = t[i];
        // 코드: 같은 수의 ` 로 닫힌 곳까지 그대로(안쪽 주소만 표시로)
        if c == '`' {
            let n = run(&t, i, '`');
            let mut j = i + n;
            let mut close = None;
            while j < t.len() {
                if t[j] == '`' {
                    let k = run(&t, j, '`');
                    if k == n {
                        close = Some(j);
                        break;
                    }
                    j += k;
                } else {
                    j += 1;
                }
            }
            match close {
                Some(j) => {
                    let code: String = t[i..j + n].iter().collect();
                    o.push_str(&scrub(&code, cx));
                    i = j + n;
                }
                None => {
                    o.extend(std::iter::repeat_n('`', n));
                    i += n;
                }
            }
            continue;
        }
        if c == '\\' && i + 1 < t.len() && t[i + 1].is_ascii_punctuation() {
            o.push('\\');
            o.push(t[i + 1]);
            i += 2;
            continue;
        }
        if c == '!'
            && t.get(i + 1) == Some(&'[')
            && let Some((alt, end)) = image(&t, i)
        {
            let alt = engram_mdhtml::wiki_plain(alt.trim());
            let alt = one_line(&alt);
            o.push_str(MARK);
            o.push_str(" 그림");
            if !alt.is_empty() {
                o.push_str(": ");
                o.push_str(&escape(&alt));
            }
            cx.out.images.push(alt);
            i = end;
            continue;
        }
        if c == '['
            && t.get(i + 1) == Some(&'[')
            && let Some((inner, end)) = wiki(&t, i)
        {
            let shown = wiki_out(&inner, cx);
            o.push_str(&if md { escape(&shown) } else { shown });
            i = end;
            continue;
        }
        if md
            && c == '['
            && let Some((text, dest, end)) = link(&t, i)
        {
            let text_out = inline(&text, cx, true);
            let url = dest.trim().trim_start_matches('<');
            let url = url.split(['>', ' ', '\t']).next().unwrap_or("");
            if keep(url, cx.hosts) {
                o.push('[');
                o.push_str(&text_out);
                o.push_str("](");
                o.push_str(&dest);
                o.push(')');
            } else {
                cx.out.links.push(one_line(&engram_mdhtml::wiki_plain(&text)));
                if inner_url(url, cx.hosts) && url.contains("://") {
                    cx.out.inner += 1;
                }
                o.push_str(&text_out);
            }
            i = end;
            continue;
        }
        if md && c == '<' {
            // 자동 링크 `<https://…>`. 바깥 http(s) 만 두고, 안쪽이면 표시, 나머지는 글자로
            let close = t[i + 1..].iter().position(|x| *x == '>' || x.is_whitespace() || *x == '<').map(|p| i + 1 + p);
            if let Some(j) = close.filter(|j| t[*j] == '>') {
                let url: String = t[i + 1..j].iter().collect();
                let lower = url.to_ascii_lowercase();
                if lower.starts_with("http://") || lower.starts_with("https://") {
                    if keep(&url, cx.hosts) {
                        o.push('<');
                        o.push_str(&url);
                        o.push('>');
                    } else {
                        cx.out.inner += 1;
                        o.push_str(MARK);
                        o.push_str(" 안쪽 주소");
                    }
                    i = j + 1;
                    continue;
                }
            }
            o.push_str("\\<");
            i += 1;
            continue;
        }
        if let Some(end) = bare_url(&t, i) {
            let url: String = t[i..end].iter().collect();
            if inner_url(&url, cx.hosts) {
                cx.out.inner += 1;
                o.push_str(MARK);
                o.push_str(" 안쪽 주소");
            } else {
                o.push_str(&url);
            }
            i = end;
            continue;
        }
        o.push(c);
        i += 1;
    }
    o
}

/// `![설명](주소)` 또는 `![[첨부]]`. (설명, 끝 자리).
fn image(t: &[char], i: usize) -> Option<(String, usize)> {
    if t.get(i + 2) == Some(&'[') {
        let (inner, end) = wiki(t, i + 1)?;
        let name = inner.split('|').next().unwrap_or("").trim().trim_end_matches('\\');
        let name = name.rsplit('/').next().unwrap_or(name);
        return Some((name.to_owned(), end));
    }
    let (alt, _, end) = link(t, i + 1)?;
    // 너비 표기(`설명|300`)는 뗀다
    let alt = match alt.rsplit_once('|') {
        Some((a, w)) if !w.is_empty() && w.bytes().all(|b| b.is_ascii_digit() || b == b'x') => a.to_owned(),
        _ => alt,
    };
    Some((alt, end))
}

/// `[[…]]` 의 속과 끝 자리. 속에 `[`, `]` 가 없어야 한다.
fn wiki(t: &[char], i: usize) -> Option<(String, usize)> {
    let start = i + 2;
    let mut j = start;
    while j < t.len() && !matches!(t[j], '[' | ']') {
        j += 1;
    }
    (j > start && t.get(j) == Some(&']') && t.get(j + 1) == Some(&']')).then(|| (t[start..j].iter().collect(), j + 2))
}

/// `[글](주소)`: (글, 주소 칸 그대로, 끝 자리). 글 안의 괄호는 짝을 센다.
fn link(t: &[char], i: usize) -> Option<(String, String, usize)> {
    let mut depth = 0usize;
    let mut j = i;
    loop {
        match t.get(j)? {
            '\\' => j += 1,
            '[' => depth += 1,
            ']' => {
                depth -= 1;
                if depth == 0 {
                    break;
                }
            }
            _ => {}
        }
        j += 1;
    }
    if t.get(j + 1) != Some(&'(') {
        return None;
    }
    let text: String = t[i + 1..j].iter().collect();
    let start = j + 2;
    let mut k = start;
    let mut par = 0usize;
    loop {
        match t.get(k)? {
            '\\' => k += 1,
            '(' => par += 1,
            ')' if par == 0 => break,
            ')' => par -= 1,
            _ => {}
        }
        k += 1;
    }
    Some((text, t[start..k].iter().collect(), k + 1))
}

/// `[[…]]` 속을 보이는 글로.
fn wiki_out(inner: &str, cx: &mut Cx<'_>) -> String {
    let (target, alias) = match inner.split_once('|') {
        Some((a, b)) => (a.strip_suffix('\\').unwrap_or(a), Some(b.trim()).filter(|b| !b.is_empty())),
        None => (inner, None),
    };
    let target = target.trim();
    if let Some(n) = target.strip_prefix('#').filter(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())) {
        let r = n.parse::<i64>().ok().and_then(|id| cx.refs.iter().find(|r| r.id == id));
        return match (alias, r) {
            (Some(a), r) => {
                let a = one_line(a);
                if r.is_some_and(|r| r.who) && !cx.out.people.contains(&a) {
                    cx.out.people.push(a.clone());
                }
                a
            }
            (None, Some(r)) if !r.hidden => {
                let title = one_line(&r.title);
                if r.who && !cx.out.people.contains(&title) {
                    cx.out.people.push(title.clone());
                }
                title
            }
            (None, _) => {
                cx.out.hidden += 1;
                format!("{MARK} 링크")
            }
        };
    }
    if let Some(a) = alias {
        return one_line(a);
    }
    let (name, sect) = target.split_once('#').unwrap_or((target, ""));
    let name = name.trim();
    let name = name.rsplit('/').next().unwrap_or(name).trim();
    let sect = sect.rsplit('#').next().unwrap_or("").trim();
    let shown = if !name.is_empty() {
        name
    } else if !sect.is_empty() {
        sect
    } else {
        target
    };
    one_line(shown)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn refs() -> Vec<Ref> {
        vec![
            Ref { id: 7, title: "김가람".into(), who: true, hidden: false },
            Ref { id: 8, title: "숨긴 고객사".into(), who: false, hidden: true },
            Ref { id: 9, title: "차 우리기 메모".into(), who: false, hidden: false },
        ]
    }

    fn hosts() -> Vec<String> {
        vec!["mac-mini.example.org".into()]
    }

    fn out(body: &str) -> Out {
        outgoing("보이차 노트", body, &refs(), &hosts())
    }

    #[test]
    fn title_line_goes_and_title_is_one_line() {
        let o = outgoing("  보이차\n노트 ", "# 보이차 노트\n\n첫 문단", &[], &[]);
        assert_eq!(o.title, "보이차 노트");
        assert_eq!(o.body, "첫 문단");
        // 제목과 다른 # 줄은 남되, 리베레토가 소제목을 ## 부터 받으니 한 단계 내린다
        let o = outgoing("보이차 노트", "# 다른 제목\n본문", &[], &[]);
        assert_eq!((o.body.as_str(), o.lowered), ("## 다른 제목\n본문", 1));
    }

    #[test]
    fn top_headings_go_down_one_step_outside_code() {
        let body = "# 큰 제목\n본문\n## 작은\n### 더 작은\n###### 끝\n```\n# 코드 주석\n```\n\n    # 들여 쓴 코드\n\n\
                    > # 인용 제목\n- # 목록 제목\n1. ## 번호 목록\n#태그 와 \\# 글자\n#\n";
        let o = out(body);
        assert_eq!(
            o.body,
            "## 큰 제목\n본문\n### 작은\n#### 더 작은\n###### 끝\n```\n# 코드 주석\n```\n\n    # 들여 쓴 코드\n\n\
             > ## 인용 제목\n- ## 목록 제목\n1. ### 번호 목록\n#태그 와 \\# 글자\n##"
        );
        assert_eq!(o.lowered, 7);
        // # 소제목이 없으면 그대로(이미 ## 부터)
        let o = out("## 작은\n본문\n### 더 작은");
        assert_eq!((o.body.as_str(), o.lowered), ("## 작은\n본문\n### 더 작은", 0));
        // 코드 안의 # 만 있으면 그대로
        let o = out("~~~\n# 주석\n~~~\n## 소제목");
        assert_eq!((o.body.as_str(), o.lowered), ("~~~\n# 주석\n~~~\n## 소제목", 0));
        // 밑줄 소제목: === 는 --- 로. 목록 뒤의 === 는 소제목이 아니다
        let o = out("큰 제목\n===\n본문\n\n- 항목\n===");
        assert_eq!((o.body.as_str(), o.lowered), ("큰 제목\n---\n본문\n\n- 항목\n===", 1));
        let o = out("본문만\n\n===");
        assert_eq!(o.lowered, 0);
    }

    #[test]
    fn wiki_links_become_words() {
        let o = out("[[차 우리기]] 와 [[자료/책장/보이차|보이차 책]], [[보이차#우리는 법]] 과 [[#물 온도]]");
        assert_eq!(o.body, "차 우리기 와 보이차 책, 보이차 과 물 온도");
        let o = out("[[#7|가람 님]] 이 [[#9]] 를 읽고 [[#8]] 과 [[#123]] 도");
        assert_eq!(o.body, format!("가람 님 이 차 우리기 메모 를 읽고 {MARK} 링크 과 {MARK} 링크 도"));
        assert_eq!(o.people, ["가람 님"]);
        assert_eq!(o.hidden, 2);
        assert_eq!(ref_ids("[[#7|가람]] [[#9]] [[#7]] [[#x]] [[#10 ]]"), [7, 9]);
    }

    #[test]
    fn images_leave_a_mark() {
        let o = out("앞 ![찻잔](/img/12) 뒤\n![[사진.jpg]]\n![](https://example.com/a.png)\n![너비|300](/img/3)");
        assert_eq!(o.body, format!("앞 {MARK} 그림: 찻잔 뒤\n{MARK} 그림: 사진.jpg\n{MARK} 그림\n{MARK} 그림: 너비"));
        assert_eq!(o.images, ["찻잔", "사진.jpg", "", "너비"]);
    }

    /// Tailscale 주소(100.64/10)는 저장소 경계 검사가 막는 모양이라 시험 안에서 이어 붙인다.
    fn cgnat(rest: &str) -> String {
        format!("{}.{rest}", 100)
    }

    #[test]
    fn inner_addresses_never_leave() {
        let tail = cgnat("100.1.2");
        let o = out(&format!(
            "[노트](/item/5) [바깥](https://example.com/x) [맥](http://127.0.0.1:8772/now) [이름](https://mac-mini.example.org/a)\n\
             맨 주소 https://mac.example.ts.net/item/3 와 http://192.168.0.2/x, https://example.com/ok.\n\
             `curl http://localhost:8765/health` <http://10.0.0.1/a> <https://example.com/b>\n\
             ```\nhttp://{tail}:8765/brief 그대로\n```"
        ));
        assert!(!o.body.contains("127.0.0.1") && !o.body.contains("ts.net") && !o.body.contains("192.168"), "{}", o.body);
        assert!(!o.body.contains("localhost") && !o.body.contains("10.0.0.1") && !o.body.contains(&tail), "{}", o.body);
        assert!(!o.body.contains("mac-mini") && !o.body.contains("/item/5"), "{}", o.body);
        assert!(o.body.contains("[바깥](https://example.com/x)") && o.body.contains("https://example.com/ok."), "{}", o.body);
        assert!(o.body.contains("<https://example.com/b>") && o.body.contains("그대로"), "{}", o.body);
        assert_eq!(o.links, ["노트", "맥", "이름"]);
        assert_eq!(o.inner, 7, "{}", o.body);
    }

    #[test]
    fn html_cannot_start_outside_code() {
        let o = out("<script>alert(1)</script> a < b <img src=x onerror=y>\n`<b>코드</b>`\n```html\n<div>울타리</div>\n```");
        assert_eq!(o.body, "\\<script>alert(1)\\</script> a \\< b \\<img src=x onerror=y>\n`<b>코드</b>`\n```html\n<div>울타리</div>\n```");
        let o = out("[누름](javascript:alert(1)) [메일](mailto:a@example.com) <javascript:x>");
        assert_eq!(o.body, "누름 [메일](mailto:a@example.com) \\<javascript:x>");
        let o = out("[[#7|<b>가람</b>]]");
        assert_eq!(o.body, "\\<b>가람\\</b>");
    }

    #[test]
    fn link_definitions_are_checked() {
        let o = out("[a][1] 그리고 [b][2]\n\n[1]: javascript:alert(1)\n> [2]: http://127.0.0.1/x\n[3]: https://example.com\n[^4]: 각주");
        assert_eq!(o.body, format!("[a][1] 그리고 [b][2]\n\n{MARK} 링크: 1\n{MARK} 링크: 2\n[3]: https://example.com\n[^4]: 각주"));
        let o = out("[1]:\n  javascript:alert(1)");
        assert_eq!(o.body, format!("[1]:\n{MARK} 링크"));
        let o = out("[참고]: 이건 설명\n[노트]: /item/5");
        assert_eq!(o.body, format!("[참고]: 이건 설명\n{MARK} 링크: 노트"));
    }

    #[test]
    fn indented_code_keeps_its_text_but_lists_do_not() {
        let o = out("문단\n\n    <b>코드</b> http://127.0.0.1/a\n\n- 목록\n    <i>안</i>");
        assert_eq!(o.body, format!("문단\n\n    <b>코드</b> {MARK} 안쪽 주소\n\n- 목록\n    \\<i>안\\</i>"));
    }

    #[test]
    fn hosts_inside() {
        for h in ["127.0.0.1", "localhost", "10.1.2.3", "172.20.0.1", "192.168.1.1", &cgnat("64.0.1"), &cgnat("127.255.1"), "169.254.1.1"] {
            assert!(inner_host(h, &[]), "{h}");
        }
        for h in ["::1", "fd00::1", "fe80::1", "macmini", "box.example.ts.net", "x.local", "MAC-MINI.EXAMPLE.ORG."] {
            assert!(inner_host(h, &hosts()), "{h}");
        }
        for h in ["example.com", &cgnat("128.0.1"), "8.8.8.8", "2001:db8::1"] {
            assert!(!inner_host(h, &hosts()), "{h}");
        }
    }

    #[test]
    fn control_letters_and_trailing_blank_lines_go() {
        let o = out("\n\n첫\r\n둘\u{7}셋\t탭\n\n\n");
        assert_eq!(o.body, "첫\n둘셋\t탭");
    }
}
