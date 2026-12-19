//! 코드 블록 구문 강조. 언어를 적은 울타리(```` ```rust ````)의 글을 주석·문자열·숫자·예약어로만 나눠 `<span class="h…">` 로 싼다.
//! 글자는 모두 `e` 를 한 번 지나고, 태그를 떼면 `e(원문)` 과 같다(시험이 지킨다). 모르는 언어는 `None` 이고 부르는 쪽이 그대로 낸다.
//!
//! ponytail: 문법이 아니라 언어마다 주석 표시·따옴표·예약어 표만 보는 어림이다(정규식 리터럴, 문자열 안 끼워 넣기, HTML 은 모른다).
//! 의존성 없이 가볍게 두려는 것이고, 모자라면 syntect 같은 문법 기반으로 바꾼다.

use crate::v::e;

struct Lang {
    /// 줄 끝까지 주석인 표시. `#` 와 `--` 는 줄 머리나 공백 뒤에서만 본다(`$#`, `a--`).
    line: &'static [&'static str],
    /// 여닫는 주석.
    block: Option<(&'static str, &'static str)>,
    /// 문자열 따옴표. `` ` `` 는 여러 줄에 걸친다.
    quotes: &'static str,
    /// 같은 따옴표 셋으로 여닫는 여러 줄 문자열(Python).
    triple: bool,
    /// `'` 가 글자 하나(`'a'`, `'\n'`)일 때만 문자열이다(Rust 의 `'a` 수명 같은 것을 문자열로 보지 않는다).
    chr: bool,
    /// 예약어를 대소문자 가리지 않고 본다(SQL).
    nocase: bool,
    words: &'static [&'static str],
}

const C: Lang = Lang { line: &["//"], block: Some(("/*", "*/")), quotes: "\"", triple: false, chr: true, nocase: false, words: &[] };
const HASH: Lang = Lang { line: &["#"], block: None, quotes: "\"'", triple: false, chr: false, nocase: false, words: &[] };

#[rustfmt::skip]
fn lang(name: &str) -> Option<Lang> {
    Some(match name {
        "rust" | "rs" => Lang { words: &["as", "async", "await", "break", "const", "continue", "crate", "dyn", "else", "enum", "extern", "false", "fn", "for", "if", "impl", "in", "let", "loop", "match", "mod", "move", "mut", "pub", "ref", "return", "self", "Self", "static", "struct", "super", "trait", "true", "type", "unsafe", "use", "where", "while"], ..C },
        "c" | "h" | "cpp" | "c++" | "cc" | "hpp" => Lang { words: &["auto", "bool", "break", "case", "catch", "char", "class", "const", "constexpr", "continue", "default", "delete", "do", "double", "else", "enum", "extern", "false", "float", "for", "if", "inline", "int", "long", "namespace", "new", "nullptr", "private", "protected", "public", "return", "short", "signed", "sizeof", "static", "struct", "switch", "template", "this", "throw", "true", "try", "typedef", "union", "unsigned", "using", "virtual", "void", "volatile", "while"], ..C },
        "go" | "golang" => Lang { quotes: "\"`", words: &["break", "case", "chan", "const", "continue", "default", "defer", "else", "fallthrough", "false", "for", "func", "go", "goto", "if", "import", "interface", "map", "nil", "package", "range", "return", "select", "struct", "switch", "true", "type", "var"], ..C },
        "java" | "kotlin" | "kt" | "cs" | "csharp" | "c#" => Lang { words: &["abstract", "as", "break", "case", "catch", "class", "const", "continue", "default", "do", "else", "enum", "extends", "false", "final", "finally", "for", "fun", "if", "implements", "import", "in", "interface", "internal", "is", "namespace", "new", "null", "object", "override", "package", "private", "protected", "public", "return", "static", "super", "switch", "this", "throw", "true", "try", "using", "val", "var", "void", "when", "while"], ..C },
        "swift" => Lang { words: &["as", "break", "case", "catch", "class", "continue", "default", "defer", "do", "else", "enum", "extension", "false", "for", "func", "guard", "if", "import", "in", "init", "let", "nil", "private", "protocol", "public", "return", "self", "static", "struct", "switch", "throw", "true", "try", "var", "where", "while"], chr: false, ..C },
        "js" | "javascript" | "jsx" | "mjs" | "ts" | "typescript" | "tsx" => Lang { quotes: "\"'`", chr: false, words: &["as", "async", "await", "break", "case", "catch", "class", "const", "continue", "default", "delete", "do", "else", "enum", "export", "extends", "false", "finally", "for", "from", "function", "if", "implements", "import", "in", "instanceof", "interface", "let", "new", "null", "of", "return", "static", "super", "switch", "this", "throw", "true", "try", "type", "typeof", "undefined", "var", "void", "while", "yield"], ..C },
        "css" => Lang { line: &[], quotes: "\"'", chr: false, ..C },
        "python" | "py" => Lang { triple: true, words: &["False", "None", "True", "and", "as", "assert", "async", "await", "break", "class", "continue", "def", "del", "elif", "else", "except", "finally", "for", "from", "global", "if", "import", "in", "is", "lambda", "nonlocal", "not", "or", "pass", "raise", "return", "try", "while", "with", "yield"], ..HASH },
        "sh" | "bash" | "zsh" | "shell" => Lang { words: &["case", "do", "done", "elif", "else", "esac", "exit", "export", "fi", "for", "function", "if", "in", "local", "return", "then", "until", "while"], ..HASH },
        "toml" | "ini" | "yaml" | "yml" => Lang { words: &["false", "null", "true"], ..HASH },
        "json" | "jsonc" | "json5" => Lang { words: &["false", "null", "true"], chr: false, ..C },
        "sql" | "psql" | "postgres" | "postgresql" => Lang { line: &["--"], quotes: "'\"", chr: false, nocase: true, words: &["add", "all", "alter", "and", "as", "asc", "begin", "between", "by", "case", "check", "column", "commit", "constraint", "create", "cross", "default", "delete", "desc", "distinct", "drop", "else", "end", "exists", "false", "foreign", "from", "full", "function", "group", "having", "if", "in", "index", "inner", "insert", "into", "is", "join", "key", "left", "like", "limit", "not", "null", "offset", "on", "or", "order", "outer", "primary", "references", "returning", "returns", "right", "rollback", "select", "set", "table", "then", "true", "union", "unique", "update", "using", "values", "view", "when", "where", "with"], ..C },
        _ => return None,
    })
}

/// 울타리 여는 줄의 뒤 글(`rust`, ` python title="x"`, `{.js}`)에서 언어 이름. 소문자로 맞춘다.
pub fn lang_of(info: &str) -> String {
    info.trim_start_matches(|c: char| c.is_whitespace() || c == '{' || c == '.')
        .split(|c: char| c.is_whitespace() || matches!(c, ',' | '{' | '}' | ':'))
        .next()
        .unwrap_or("")
        .to_lowercase()
}

fn is_ident(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// `t[i..]` 가 문자열이면 그 끝. 닫는 따옴표가 없으면(여러 줄에 걸치지 않는 따옴표는 그 줄 안에서) 문자열이 아니다. 세 겹 따옴표만 끝까지 간다.
fn string_end(l: &Lang, t: &str, i: usize) -> Option<usize> {
    let rest = &t[i..];
    let q = rest.chars().next()?;
    if q == '\'' && l.chr {
        // 'a' 나 '\n', '\u{1f600}' 만. 그 밖의 ' 는 수명·작은따옴표 글자다
        let mut it = rest.char_indices().skip(1);
        let (_, c) = it.next()?;
        if c == '\\' {
            return rest[1..].find(['\'', '\n']).filter(|&n| n > 1 && n <= 12 && rest[1 + n..].starts_with('\'')).map(|n| i + n + 2);
        }
        return matches!(it.next(), Some((_, '\'')) if c != '\'' && c != '\n').then(|| i + c.len_utf8() + 2);
    }
    if !l.quotes.contains(q) && !(q == '\'' && l.chr) {
        return None;
    }
    // 따옴표는 한 바이트 글자뿐이다
    let three = l.triple && rest.len() >= 3 && rest.bytes().take(3).all(|b| b == q as u8);
    let (close, lines) = if three { (&rest[..3], true) } else { (&rest[..1], q == '`') };
    let mut at = close.len();
    while at < rest.len() {
        let tail = &rest[at..];
        if tail.starts_with(close) {
            return Some(i + at + close.len());
        }
        let c = tail.chars().next()?;
        if c == '\n' && !lines {
            return None;
        }
        // 역슬래시 뒤 글자는 건너뛴다
        at += c.len_utf8() + if c == '\\' { tail[1..].chars().next().map_or(0, char::len_utf8) } else { 0 };
    }
    // 닫히지 않은 세 겹 따옴표는 여닫는 주석처럼 끝까지다
    three.then_some(t.len())
}

/// 줄마다 첫 글자로 가른다: `+` 더한 줄, `-` 뺀 줄, `@@` 자리 줄.
fn diff(text: &str) -> String {
    let mut out = String::new();
    for line in text.split_inclusive('\n') {
        let body = line.strip_suffix('\n').unwrap_or(line);
        let class = match body.as_bytes().first() {
            Some(b'+') => "hi",
            Some(b'-') => "hd",
            Some(b'@') => "hc",
            _ => "",
        };
        if class.is_empty() || body.is_empty() {
            out += &e(line);
        } else {
            out += &format!("<span class=\"{class}\">{}</span>{}", e(body), &line[body.len()..]);
        }
    }
    out
}

/// 언어 `name`(소문자)의 코드 `text` 를 강조한 HTML. 모르는 언어면 `None`.
pub fn code(name: &str, text: &str) -> Option<String> {
    if matches!(name, "diff" | "patch") {
        return Some(diff(text));
    }
    let l = lang(name)?;
    let mut out = String::with_capacity(text.len() * 2);
    // plain: 아직 내보내지 않은 보통 글의 시작
    let (mut i, mut plain) = (0, 0);
    let mut prev = '\n';
    while i < text.len() {
        let rest = &text[i..];
        let c = rest.chars().next().unwrap_or('\n');
        let word_start = !is_ident(prev);
        let found = if let Some(m) = l.line.iter().find(|m| rest.starts_with(**m))
            && (m.starts_with('/') || prev.is_whitespace())
        {
            Some(("hc", i + rest.find('\n').unwrap_or(rest.len())))
        } else if let Some((open, close)) = l.block
            && rest.starts_with(open)
        {
            Some(("hc", rest[open.len()..].find(close).map_or(text.len(), |n| i + open.len() + n + close.len())))
        } else if let Some(end) = string_end(&l, text, i) {
            Some(("hs", end))
        } else if c.is_ascii_digit() && word_start {
            let b = rest.as_bytes();
            let mut n = 1;
            while n < b.len()
                && (b[n].is_ascii_alphanumeric() || b[n] == b'_' || (b[n] == b'.' && b.get(n + 1).is_some_and(u8::is_ascii_digit)))
            {
                n += 1;
            }
            Some(("hn", i + n))
        } else if is_ident(c) && word_start {
            let end = i + rest.find(|c: char| !is_ident(c)).unwrap_or(rest.len());
            let word = &text[i..end];
            let hit = l.words.iter().any(|w| if l.nocase { w.eq_ignore_ascii_case(word) } else { *w == word });
            // 예약어가 아닌 낱말은 보통 글이지만 통째로 건너뛴다(낱말 가운데의 숫자·예약어를 다시 보지 않게)
            Some((if hit { "hk" } else { "" }, end))
        } else {
            None
        };
        let Some((class, end)) = found else {
            prev = c;
            i += c.len_utf8();
            continue;
        };
        if !class.is_empty() {
            out += &e(&text[plain..i]);
            out += &format!("<span class=\"{class}\">{}</span>", e(&text[i..end]));
            plain = end;
        }
        prev = text[..end].chars().next_back().unwrap_or('\n');
        i = end;
    }
    out += &e(&text[plain..]);
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hl(name: &str, text: &str) -> String {
        code(name, text).unwrap()
    }

    /// 태그를 뗀 글.
    fn bare(html: &str) -> String {
        let mut out = String::new();
        let mut rest = html;
        while let Some(a) = rest.find('<') {
            out += &rest[..a];
            rest = &rest[a + rest[a..].find('>').unwrap() + 1..];
        }
        out + rest
    }

    #[test]
    fn splits_comments_strings_numbers_and_keywords() {
        assert_eq!(
            hl("rust", "let x = 42; // 끝\nfn f<'a>(s: &'a str) -> char { 'x' }"),
            "<span class=\"hk\">let</span> x = <span class=\"hn\">42</span>; <span class=\"hc\">// 끝</span>\n\
             <span class=\"hk\">fn</span> f&lt;&#x27;a&gt;(s: &amp;&#x27;a str) -&gt; char { <span class=\"hs\">&#x27;x&#x27;</span> }"
        );
        assert_eq!(
            hl("rust", "/* 여러\n줄 */ \"a\\\"b\" 1..3 0x1f 2.5 x1 '\\n'"),
            "<span class=\"hc\">/* 여러\n줄 */</span> <span class=\"hs\">&quot;a\\&quot;b&quot;</span> <span class=\"hn\">1</span>..<span class=\"hn\">3</span> <span class=\"hn\">0x1f</span> <span class=\"hn\">2.5</span> x1 <span class=\"hs\">&#x27;\\n&#x27;</span>"
        );
        assert_eq!(
            hl("python", "def f():\n    \"\"\"설명\n    둘째\"\"\"\n    return None  # 끝"),
            "<span class=\"hk\">def</span> f():\n    <span class=\"hs\">&quot;&quot;&quot;설명\n    둘째&quot;&quot;&quot;</span>\n    <span class=\"hk\">return</span> <span class=\"hk\">None</span>  <span class=\"hc\"># 끝</span>"
        );
        assert_eq!(
            hl("sql", "SELECT a FROM t -- 주석\nwhere b = 'x' and n--1"),
            "<span class=\"hk\">SELECT</span> a <span class=\"hk\">FROM</span> t <span class=\"hc\">-- 주석</span>\n<span class=\"hk\">where</span> b = <span class=\"hs\">&#x27;x&#x27;</span> <span class=\"hk\">and</span> n--<span class=\"hn\">1</span>"
        );
        assert_eq!(hl("sh", "echo $# \"a b\" # 끝"), "echo $# <span class=\"hs\">&quot;a b&quot;</span> <span class=\"hc\"># 끝</span>");
        assert_eq!(hl("js", "const s = `a\nb`;"), "<span class=\"hk\">const</span> s = <span class=\"hs\">`a\nb`</span>;");
        assert_eq!(hl("json", "{\"a\": true}"), "{<span class=\"hs\">&quot;a&quot;</span>: <span class=\"hk\">true</span>}");
        assert_eq!(
            hl("diff", "@@ -1 +1 @@\n-앞\n+뒤\n 그대로\n"),
            "<span class=\"hc\">@@ -1 +1 @@</span>\n<span class=\"hd\">-앞</span>\n<span class=\"hi\">+뒤</span>\n 그대로\n"
        );
    }

    #[test]
    fn unclosed_quotes_and_comments_stay_text_or_run_to_the_end() {
        // 닫히지 않은 따옴표는 문자열이 아니다. 닫히지 않은 여닫는 주석과 세 겹 따옴표는 끝까지다
        assert_eq!(hl("js", "it's \"열림\nlet"), "it&#x27;s &quot;열림\n<span class=\"hk\">let</span>");
        assert_eq!(hl("c", "int /* 끝 없음"), "<span class=\"hk\">int</span> <span class=\"hc\">/* 끝 없음</span>");
        assert_eq!(hl("python", "\"\"\"열림\nx = 1"), "<span class=\"hs\">&quot;&quot;&quot;열림\nx = 1</span>");
    }

    #[test]
    fn unknown_languages_are_left_alone() {
        for name in ["", "mermaid", "html", "없는말", "<script>"] {
            assert!(code(name, "let x").is_none(), "{name}");
        }
        assert_eq!(lang_of(" Rust title=\"x\""), "rust");
        assert_eq!(lang_of("{.python}"), "python");
        assert_eq!(lang_of("js,linenos"), "js");
        assert_eq!(lang_of(""), "");
    }

    /// 어떤 글이든 태그를 떼면 `e(원문)` 이다: 입력 글자가 태그나 속성이 되지 않고, 한 글자도 빠지거나 겹치지 않는다.
    #[test]
    fn stripping_tags_gives_back_the_escaped_source() {
        let nasty = [
            "</code></pre><script>alert(1)</script>",
            "\"><img src=x onerror=alert(1)>",
            "'\\",
            "'",
            "\"\"\"",
            "/*",
            "`",
            "a'b'c \\",
            "한글 'ㄱ' \"글\" 1.2.3 0b1_0 #!/bin/sh\n--x\n// y\n# z\n'\\u{1f600}' '😀'",
            "+<b>\n-&\n@@\n\n",
            "x = \"a\\\n",
        ];
        for name in ["rust", "c", "go", "java", "swift", "js", "css", "python", "sh", "toml", "json", "sql", "diff"] {
            for text in nasty {
                assert_eq!(bare(&hl(name, text)), e(text), "{name}: {text:?}");
            }
        }
    }
}
