//! 노트 본문(`.md`)은 어느 자리에 들어가도 같은 모양이어야 한다(2026-11-23). 카드·줄 편집기·시트·편집 폼 규칙이
//! 후손 선택자(`.card a`, `.card details>summary`, `.editor button` 같은)로 본문 안 태그까지 닿아, 카드 안 링크가
//! 그냥 글자처럼 보이고 접는 문단 속 목록 글머리가 사라지는 일이 거듭 났다(PR 366 도 같은 종류).
//!
//! 막는 방법은 하나로 정했다. 본문을 품을 수 있는 틀의 규칙이 본문에 나올 수 있는 태그를 고를 때는 그 태그에
//! `:not(:where(.md *))` 를 붙인다. `:where` 라 우선순위(specificity)가 바뀌지 않고 본문 밖 모양도 그대로다.
//! 이 시험은 CSS 를 읽어 그 표시 없이 본문 안까지 닿는 규칙을 찾는다. 실제 계산된 모양 비교는 `browser_md_places.rs`.

mod common;

use common::md_check::TAGS;

const CSS: [(&str, &str); 3] = [
    ("ui.css", include_str!("../../engram-ui/assets/ui.css")),
    ("page.css", include_str!("../assets/page.css")),
    ("compose.css", include_str!("../assets/compose.css")),
];

/// 본문(`.md`)을 품을 수 있는 틀. 카드 노트 줄·회고 카드, 시트(`.val.md`), 줄 편집기(`li.ed` 안 `form.editor` 의 `.pv`),
/// 일지·노트 쓰는 칸(`form.log`, `form.note` 의 `.pv`), 문서형 노트(`.doc`), 그리고 이들을 감싸는 날·주 칸.
const HOSTS: [&str; 16] = [
    ".card",
    "main",
    ".sheet",
    "ul.log",
    "li.ed",
    ".doc",
    ".editor",
    "form.editor",
    ".fld",
    "form.iedit",
    "form.pedit",
    "form.log",
    "form.note",
    ".day",
    ".week",
    ".grid",
];

/// 본문 안까지 닿아도 되는 규칙. 까닭을 적는다.
const ALLOWED: [&str; 6] = [
    "main details::details-content",            // 접고 펼 때 움직임. 본문의 접는 문단도 같은 움직임을 받는다
    "main details:not(.find)::details-content", // 위와 같음
    "main details:not(.find)[open]::details-content", // 위와 같음
    ".card.picking details",                    // 고르기 중 카드 전체를 흐리게. 본문도 같이 흐려진다
    ".card.picking li[data-id]:not(.carried)",  // data-id 는 할 일 줄에만 있다
    ":is(form.pedit,form.iedit) input:is([type=date],[type=time])", // 본문에는 날짜 칸이 없다
];

/// 본문에 나오는 태그. 변환기가 내는 태그(`md_check` 허용 목록)와 화면 JS 가 본문 안에 다는 단추(코드 「복사」).
fn md_tag(t: &str) -> bool {
    t == "button" || TAGS.contains(&t)
}

/// 괄호·대괄호 밖의 `seps` 글자로 쪼갠다. 쪼갠 글자도 함께 돌려준다.
fn split_top(s: &str, seps: &[char]) -> (Vec<String>, Vec<char>) {
    let (mut parts, mut by, mut cur, mut depth) = (Vec::new(), Vec::new(), String::new(), 0i32);
    for ch in s.chars() {
        match ch {
            '(' | '[' => depth += 1,
            ')' | ']' => depth -= 1,
            _ => {}
        }
        if depth == 0 && seps.contains(&ch) {
            parts.push(std::mem::take(&mut cur));
            by.push(ch);
        } else {
            cur.push(ch);
        }
    }
    parts.push(cur);
    (parts, by)
}

/// 맨 앞 `:is(...)` 를 갈래마다 풀어 쓴다(`:is(a,b)>c` → `a>c`, `b>c`).
fn expand_is(s: &str) -> Vec<String> {
    let Some(rest) = s.strip_prefix(":is(") else { return vec![s.to_owned()] };
    let mut depth = 1;
    let end = rest
        .char_indices()
        .find(|&(_, c)| {
            depth += match c {
                '(' => 1,
                ')' => -1,
                _ => 0,
            };
            depth == 0
        })
        .map(|(i, _)| i)
        .unwrap();
    let tail = &rest[end + 1..];
    split_top(&rest[..end], &[',']).0.into_iter().map(|alt| format!("{alt}{tail}")).collect()
}

/// 클래스·아이디 없이 태그로만 고르는 조각인가(`a`, `a:hover`, `details[open]`, `ul:not([class])`).
fn bare(compound: &str) -> bool {
    expand_is(compound).iter().any(|c| {
        let tag: String = c.chars().take_while(|ch| ch.is_ascii_alphanumeric()).collect();
        if tag.is_empty() || !md_tag(&tag) {
            return false;
        }
        // 괄호 안(:not(...) 등)은 빼고 본다
        let (mut depth, mut plain) = (0, String::new());
        for ch in c[tag.len()..].chars() {
            match ch {
                '(' => depth += 1,
                ')' => depth -= 1,
                _ if depth == 0 => plain.push(ch),
                _ => {}
            }
        }
        !plain.contains('.') && !plain.contains('#')
    })
}

fn host(compound: &str) -> bool {
    HOSTS.iter().any(|h| compound.strip_prefix(h).is_some_and(|r| r.is_empty() || r.starts_with(['.', ':', '['])))
}

/// 본문 안 태그까지 닿을 수 있는데 `.md` 를 빼는 표시가 없는 선택자.
fn leaks(css: &str) -> Vec<String> {
    let mut out = Vec::new();
    // 가장 안쪽 규칙 `선택자{...}` 만 본다. @media 안 규칙은 `{` 뒤 조각이 선택자다
    for block in css.split('}') {
        let Some(i) = block.rfind('{') else { continue };
        let head = block[..i].rsplit('{').next().unwrap_or_default().trim();
        if head.starts_with('@') || head.is_empty() {
            continue;
        }
        for sel in split_top(head, &[',']).0 {
            let sel = sel.trim();
            if sel.contains(".md") || ALLOWED.contains(&sel) {
                continue;
            }
            for alt in expand_is(sel) {
                let (comps, by) = split_top(&alt, &[' ', '>', '+', '~']);
                if comps.len() < 2 || !comps[..comps.len() - 1].iter().any(|c| host(c)) {
                    continue;
                }
                let n = comps.len();
                if !bare(&comps[n - 1]) || !(host(&comps[n - 2]) || bare(&comps[n - 2])) {
                    continue;
                }
                // 본문 안 태그끼리 `>` 로 이어진 끝에서 거슬러 올라가 후손 결합자를 만나면 본문 안까지 닿는다
                let mut i = n - 1;
                let reach = loop {
                    if by[i - 1] == ' ' {
                        break true;
                    }
                    i -= 1;
                    if i == 0 || !bare(&comps[i]) {
                        break false;
                    }
                };
                if reach && !out.contains(&sel.to_owned()) {
                    out.push(sel.to_owned());
                }
            }
        }
    }
    out
}

#[test]
fn frame_rules_do_not_reach_into_note_body() {
    for (name, css) in CSS {
        assert_eq!(leaks(css), Vec::<String>::new(), "{name}: 본문(.md) 안까지 닿는 틀 규칙. 고르는 태그에 :not(:where(.md *)) 를 붙인다");
    }
}

#[test]
fn guard_catches_the_old_leaks() {
    // 고치기 전 규칙들. 가드가 이들을 잡아야 이 시험이 뜻이 있다
    let old = ".card a{color:inherit}.card a:hover{x:y}:is(.card,.card details)>ul:not([class]){list-style:none}\
               .card details>summary{x:y}main details{margin-top:1.8em}.editor :is(input,select,textarea,button){x:y}\
               @media (pointer:coarse){.card details>summary{x:y}}.sheet ul.log a{x:y}.card.day h2 a{x:y}.card .rv button{x:y}";
    assert_eq!(
        leaks(old),
        [
            ".card a",
            ".card a:hover",
            ":is(.card,.card details)>ul:not([class])",
            ".card details>summary",
            "main details",
            ".editor :is(input,select,textarea,button)",
            ".sheet ul.log a"
        ]
    );
    // 표시를 붙이면 잡지 않는다
    assert!(leaks(".card a:not(:where(.md *)){x:y}.card details:not(:where(.md *))>summary{x:y}").is_empty());
}

/// 세 파일은 규칙마다 한 줄이다. 한 줄에 다시 몰아 적으면 한 글자만 고쳐도 diff 가 파일 전체가 되고 충돌을 손으로 못 푼다
/// (2026-11-27 까지 `page.css` 는 75KB 가 4줄, 한 줄이 41,547자였다).
#[test]
fn css_sources_keep_one_rule_per_line() {
    for (name, css) in CSS {
        for (n, line) in css.lines().enumerate() {
            assert!(line.chars().count() <= 1000, "{name} {}번째 줄이 {}자다. 규칙마다 줄을 바꾼다", n + 1, line.chars().count());
            assert!(!line.contains("} "), "{name} {}번째 줄: `}}` 뒤 빈칸은 내보낼 때 지워진다", n + 1);
        }
    }
}
