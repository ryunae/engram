//! 화면에 나오는 글자는 키보드로 바로 칠 수 있는 것만 쓴다(2026-12-02 주인 결정).
//! 화면 코드(src, assets, engram/static)와 화면 밖으로 옮긴 크레이트(본문 변환기, 공유 서버, 복원 점검, 일정 구독, 공용 조각, 공용 화면 부품)의
//! 주석 밖 글에서 한글과 ASCII 가 아닌 글자를 찾는다.
//! 걸리면: 칸을 나누는 가운뎃점은 세로줄( | ), 낱말을 잇는 가운뎃점은 쉼표나 /, 낫표는 ', 말줄임표는 ..., 화살표는 -> 나 >, 줄표는 - 나 ~ 로 쓴다.
//! 그런 글자를 입력으로 받아 읽어야 하는 코드는 `'\u{b7}'` 처럼 적는다. 주석은 보지 않는다.
//! 바깥 모듈은 프로젝트 이름이 아니라 하는 일로 적는다(2027-01-02 주인 결정): 리베레토는 「블로그」, 론도는 「오케스트레이터」.

use std::path::{Path, PathBuf};

/// 그대로 두는 곳. `(경로 끝, 그 파일에서 봐주는 글자)`. 빈 글이면 파일 전체를 본다.
const KEPT: [(&str, &str); 5] = [
    // 들여온 Mermaid(남이 쓴 글 그대로, 틀 안에서만 돈다)
    ("static/mermaid.min.js", ""),
    // 수식 기호 표
    ("src/mathml.rs", ""),
    // 불릿 저널 표시(할 일, 완료, 일정, 노트, 루틴 칸)
    ("src/pages/mod.rs", "\u{2022}\u{d7}\u{25cb}\u{2013}"),
    ("assets/page.css", "\u{2022}\u{d7}"),
    ("assets/edit.js", "\u{d7}\u{2022}"),
];
/// 수식 입력 도움 목록 한 줄.
const KEPT_LINE: (&str, &str) = ("assets/compose.js", "const TEX=");

fn typed(c: char) -> bool {
    matches!(c, '\t' | '\n' | '\r' | ' '..='~' | '가'..='힣' | 'ㄱ'..='ㅣ')
}

fn files(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            files(&p, out);
        } else if p.extension().and_then(|x| x.to_str()).is_some_and(|x| matches!(x, "rs" | "js" | "css" | "html" | "webmanifest")) {
            out.push(p);
        }
    }
}

/// 주석을 빈칸으로 바꾼 글. 줄 수는 그대로다.
fn code_only(text: &str, ext: &str) -> String {
    let (slash, block) = (matches!(ext, "rs" | "js"), matches!(ext, "rs" | "js" | "css"));
    let s: Vec<char> = text.chars().collect();
    let at = |i: usize, w: &str| w.chars().enumerate().all(|(k, c)| s.get(i + k) == Some(&c));
    let blank = |out: &mut String, part: &[char]| out.extend(part.iter().map(|c| if *c == '\n' { '\n' } else { ' ' }));
    let (mut out, mut i, mut quote) = (String::new(), 0, None::<char>);
    let mut line_start = true;
    while i < s.len() {
        let c = s[i];
        if c == '\n' {
            // js 의 ' 와 " 글은 줄을 넘지 못한다. 정규식 안의 따옴표로 어긋난 것을 여기서 바로잡는다
            if ext == "js" && matches!(quote, Some('\'' | '"')) {
                quote = None;
            }
            (line_start, i) = (true, i + 1);
            out.push(c);
            continue;
        }
        let first = line_start && !c.is_whitespace();
        if !c.is_whitespace() {
            line_start = false;
        }
        let comment_line = ext == "js" && first && at(i, "//");
        if quote.is_none() || comment_line {
            let end = if comment_line || (slash && at(i, "//") && (i == 0 || s[i - 1] != ':')) {
                Some(s[i..].iter().position(|c| *c == '\n').map_or(s.len(), |n| i + n))
            } else if block && at(i, "/*") {
                Some((i + 2..s.len()).find(|j| at(*j, "*/")).map_or(s.len(), |j| j + 2))
            } else if ext == "html" && at(i, "<!--") {
                Some((i + 4..s.len()).find(|j| at(*j, "-->")).map_or(s.len(), |j| j + 3))
            } else {
                None
            };
            if let Some(end) = end {
                blank(&mut out, &s[i..end]);
                i = end;
                continue;
            }
            if ext == "rs" && c == 'r' && (at(i, "r\"") || at(i, "r#")) && (i == 0 || !(s[i - 1].is_alphanumeric() || s[i - 1] == '_')) {
                let hashes = s[i + 1..].iter().take_while(|c| **c == '#').count();
                if s.get(i + 1 + hashes) == Some(&'"') {
                    let close: String = std::iter::once('"').chain(std::iter::repeat_n('#', hashes)).collect();
                    let end = (i + 2 + hashes..s.len()).find(|j| at(*j, &close)).map_or(s.len(), |j| j + close.len());
                    out.extend(&s[i..end]);
                    i = end;
                    continue;
                }
            }
            if ext == "rs" && c == '\'' {
                // 글자 리터럴('"', '\n')은 통째로 넘긴다. 수명('a)은 닫는 따옴표가 없다
                let end = if s.get(i + 1) == Some(&'\\') { (i + 3..s.len().min(i + 12)).find(|j| s[*j] == '\'') } else { Some(i + 2) };
                if let Some(end) = end.filter(|j| s.get(*j) == Some(&'\'')) {
                    out.extend(&s[i..=end]);
                    i = end + 1;
                    continue;
                }
            }
            if c == '"' || (ext != "rs" && ext != "html" && matches!(c, '\'' | '`')) {
                quote = Some(c);
            }
        } else if c == '\\' {
            out.extend(&s[i..(i + 2).min(s.len())]);
            i += 2;
            continue;
        } else if Some(c) == quote {
            quote = None;
        }
        out.push(c);
        i += 1;
    }
    out
}

#[test]
fn screen_text_uses_only_keyboard_characters() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut list = Vec::new();
    for dir in [
        "src",
        "assets",
        "../../engram/static",
        "../engram-base/src",
        "../engram-ics/src",
        "../engram-mdhtml/src",
        "../engram-restore/src",
        "../engram-share/src",
        "../engram-share/assets",
        "../engram-ui/src",
        "../engram-ui/assets",
    ] {
        files(&root.join(dir), &mut list);
    }
    list.sort();
    assert!(list.len() > 50, "화면 코드를 못 찾음: {}", list.len());
    let mut found = Vec::new();
    for p in list {
        let name = p.to_string_lossy().replace('\\', "/");
        let kept = KEPT.iter().find(|k| name.ends_with(k.0)).map(|k| k.1);
        if kept == Some("") {
            continue;
        }
        let ext = p.extension().unwrap().to_str().unwrap().to_owned();
        let mut text = std::fs::read_to_string(&p).unwrap();
        if let Some(n) = text.find("#[cfg(test)]\nmod ").filter(|_| ext == "rs") {
            text.truncate(n);
        }
        for (n, line) in code_only(&text, &ext).lines().enumerate() {
            if name.ends_with(KEPT_LINE.0) && line.trim_start().starts_with(KEPT_LINE.1) {
                continue;
            }
            let bad: String = line.chars().filter(|c| !typed(*c) && !kept.is_some_and(|k| k.contains(*c))).collect();
            if !bad.is_empty() {
                let codes: Vec<String> = bad.chars().map(|c| format!("U+{:04X}", u32::from(c))).collect();
                found.push(format!("{}:{} {bad} ({})", name.rsplit("engram-statuspage/").next().unwrap(), n + 1, codes.join(" ")));
            }
        }
    }
    assert!(found.is_empty(), "키보드에 없는 글자가 화면 글에 있어요(이 파일 머리말 참고):\n{}", found.join("\n"));
}

#[test]
fn comments_are_skipped_and_strings_are_read() {
    let rs = "let a = \"x\u{b7}y\"; // 주석\u{b7}\n/* \u{2192} */ let b = r#\"\u{300c}\"#; let c = ['\"', '\\'', 'a']; // \u{b7}\n";
    assert_eq!(code_only(rs, "rs").chars().filter(|c| !typed(*c)).collect::<String>(), "\u{b7}\u{300c}");
    let js = "const r=/[\"']/;\n// \u{b7}\nconst t=`a\u{203a}`,u='http://x';// \u{2192}\n";
    assert_eq!(code_only(js, "js").chars().filter(|c| !typed(*c)).collect::<String>(), "\u{203a}");
    assert_eq!(code_only("a{content:\"\u{b7}\"}/* \u{b7} */", "css").matches('\u{b7}').count(), 1);
}

/// 옛 화면의 글에 바깥 모듈의 프로젝트 이름이 나오지 않는다. 기억에 다는 태그 `론도`는 DB 값이라 그 글자 하나만 적힌 자리는 둔다.
#[test]
fn screen_text_names_modules_by_their_work() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut list = Vec::new();
    for dir in ["src", "assets", "../engram-ui/src", "../engram-ui/assets"] {
        files(&root.join(dir), &mut list);
    }
    let mut found = Vec::new();
    for p in list {
        let ext = p.extension().unwrap().to_str().unwrap().to_owned();
        let text = std::fs::read_to_string(&p).unwrap();
        for (n, line) in code_only(&text, &ext).lines().enumerate() {
            let line = line.replace("\"론도\"", "");
            if ["론도", "리베레토"].iter().any(|x| line.contains(x)) {
                found.push(format!("{}:{} {}", p.display(), n + 1, line.trim()));
            }
        }
    }
    found.sort();
    assert!(found.is_empty(), "프로젝트 이름이 화면 글에 있음(블로그, 오케스트레이터로 적는다):\n{}", found.join("\n"));
}
