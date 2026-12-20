//! 길이 한도와 자르기. 글자 수는 코드포인트다.

use engram_core::json::Value;
use engram_core::py::{re_iscased, re_lower, slice, strip};
use engram_core::{nfc, py};

use crate::fail::{D, Fail, R};

const EXCERPT_CHARS: i64 = 160;
const VIEW_TEXT_CHARS: usize = 300;
pub const ITEM_PAGE_CHARS: usize = 8000;

/// 소문자가 달라도 대문자가 같은 글자들이다.
const CASE_FIXES: &[(u32, &[u32])] = &[
    (0x69, &[0x131]),
    (0x73, &[0x17F]),
    (0xB5, &[0x3BC]),
    (0x131, &[0x69]),
    (0x17F, &[0x73]),
    (0x345, &[0x3B9, 0x1FBE]),
    (0x390, &[0x1FD3]),
    (0x3B0, &[0x1FE3]),
    (0x3B2, &[0x3D0]),
    (0x3B5, &[0x3F5]),
    (0x3B8, &[0x3D1]),
    (0x3B9, &[0x345, 0x1FBE]),
    (0x3BA, &[0x3F0]),
    (0x3BC, &[0xB5]),
    (0x3C0, &[0x3D6]),
    (0x3C1, &[0x3F1]),
    (0x3C2, &[0x3C3]),
    (0x3C3, &[0x3C2]),
    (0x3C6, &[0x3D5]),
    (0x3D0, &[0x3B2]),
    (0x3D1, &[0x3B8]),
    (0x3D5, &[0x3C6]),
    (0x3D6, &[0x3C0]),
    (0x3F0, &[0x3BA]),
    (0x3F1, &[0x3C1]),
    (0x3F5, &[0x3B5]),
    (0x432, &[0x1C80]),
    (0x434, &[0x1C81]),
    (0x43E, &[0x1C82]),
    (0x441, &[0x1C83]),
    (0x442, &[0x1C84, 0x1C85]),
    (0x44A, &[0x1C86]),
    (0x463, &[0x1C87]),
    (0x1C80, &[0x432]),
    (0x1C81, &[0x434]),
    (0x1C82, &[0x43E]),
    (0x1C83, &[0x441]),
    (0x1C84, &[0x442, 0x1C85]),
    (0x1C85, &[0x442, 0x1C84]),
    (0x1C86, &[0x44A]),
    (0x1C87, &[0x463]),
    (0x1C88, &[0xA64B]),
    (0x1E61, &[0x1E9B]),
    (0x1E9B, &[0x1E61]),
    (0x1FBE, &[0x345, 0x3B9]),
    (0x1FD3, &[0x390]),
    (0x1FE3, &[0x3B0]),
    (0xA64B, &[0x1C88]),
    (0xFB05, &[0xFB06]),
    (0xFB06, &[0xFB05]),
];

/// `re.compile(re.escape(want), re.IGNORECASE)` 의 한 글자 비교.
fn same(want: char, got_lower: char, got: char) -> bool {
    if !re_iscased(want) {
        return want == got;
    }
    let lo = re_lower(want);
    lo == got_lower
        || CASE_FIXES.binary_search_by_key(&(lo as u32), |row| row.0).is_ok_and(|i| CASE_FIXES[i].1.contains(&(got_lower as u32)))
}

/// 찾은 자리(글자 수)의 시작.
fn search(want: &[char], text: &[char], lower: &[char]) -> Option<usize> {
    let last = text.len().checked_sub(want.len())?;
    (0..=last).find(|&at| want.iter().enumerate().all(|(i, &w)| same(w, lower[at + i], text[at + i])))
}

pub struct Hit {
    pub index: usize,
    pub start: usize,
    pub end: usize,
}

pub fn first_match(texts: &[String], term: &str) -> Option<Hit> {
    let term = nfc(term);
    let texts: Vec<Vec<char>> = texts.iter().map(|t| nfc(t).chars().collect()).collect();
    let lowers: Vec<Vec<char>> = texts.iter().map(|t| t.iter().map(|&c| re_lower(c)).collect()).collect();
    let mut words = py::split(&term);
    words.sort_by_key(|w| std::cmp::Reverse(w.chars().count()));
    let mut seen: Vec<&str> = Vec::new();
    for want in std::iter::once(term.as_str()).chain(words) {
        if seen.contains(&want) {
            continue;
        }
        seen.push(want);
        let chars: Vec<char> = want.chars().collect();
        for (index, (text, lower)) in texts.iter().zip(&lowers).enumerate() {
            if let Some(start) = search(&chars, text, lower) {
                return Some(Hit { index, start, end: start + chars.len() });
            }
        }
    }
    None
}

pub fn excerpt(text: &str, term: &str) -> String {
    let (text, term) = (nfc(text), nfc(term));
    let lines: Vec<String> = text.split('\n').map(strip).filter(|s| !s.is_empty()).map(str::to_owned).collect();
    let width = EXCERPT_CHARS;
    // 콜아웃 머리 줄(> [!summary] …)은 글마다 같아 미리보기가 안 된다. 다른 줄이 있으면 건너뛴다
    let head = |l: &String| l.starts_with('>') && l.trim_start_matches(['>', ' ', '\t']).starts_with("[!");
    let lines = if lines.iter().all(head) { lines } else { lines.into_iter().filter(|l| !head(l)).collect() };
    // 찾는 말이 없거나 어느 줄에도 없으면 글의 첫 줄을 보인다. 그때 노트 첫 줄 「# 제목」은 제목과 같아(core.title_line) 건너뛰고,
    // 그 밖의 제목 줄(「## 내용」, 「## 재료」)도 노트마다 같은 말이라 글 줄이 하나라도 있으면 건너뛴다
    let lines = if !term.is_empty() && first_match(&lines, &term).is_some() {
        lines
    } else {
        let titled = lines.len() > 1 && (lines[0].starts_with("# ") || lines[0].starts_with("#\t"));
        let rest = if titled { lines[1..].to_vec() } else { lines };
        let heading = |l: &String| {
            let text = l.trim_start_matches('#');
            (1..=6).contains(&(l.len() - text.len())) && text.starts_with([' ', '\t'])
        };
        if rest.iter().all(heading) { rest } else { rest.into_iter().filter(|l| !heading(l)).collect() }
    };
    let Some(hit) = first_match(&lines, &term) else {
        return lines.first().map_or(String::new(), |l| slice(l, 0, width as usize));
    };
    let line = &lines[hit.index];
    let len = line.chars().count() as i64;
    if len <= width {
        return line.clone();
    }
    let middle = ((hit.start + hit.end) / 2) as i64 - width / 2;
    let start = middle.min(len - width).max(0);
    let end = start + width;
    format!("{}{}{}", if start > 0 { "..." } else { "" }, slice(line, start as usize, end as usize), if end < len { "..." } else { "" })
}

/// `row[key] = excerpt(row.pop(body), term)`.
pub fn excerpt_rows(rows: &mut Value, term: &str) -> R<()> {
    let Value::List(rows) = rows else { return Err(Fail::Crash("TypeError")) };
    for row in rows {
        let Value::Dict(row) = row else { return Err(Fail::Crash("TypeError")) };
        let Some(Value::Str(body)) = row.shift_remove("body") else { return Err(Fail::Crash("TypeError")) };
        row.insert("excerpt".into(), Value::Str(excerpt(&body, term)));
    }
    Ok(())
}

pub fn trim_view(view: Value) -> Value {
    match view {
        Value::List(items) => Value::List(items.into_iter().map(trim_view).collect()),
        Value::Dict(m) => {
            let mut out: D = m.into_iter().map(|(k, v)| (k, trim_view(v))).collect();
            for k in ["body", "text", "summary"] {
                let cut = match out.get(k) {
                    Some(Value::Str(s)) if s.chars().count() > VIEW_TEXT_CHARS => slice(s, 0, VIEW_TEXT_CHARS),
                    _ => continue,
                };
                out.insert(k.to_owned(), Value::Str(cut));
                out.insert(format!("{k}_cut"), Value::Bool(true));
            }
            Value::Dict(out)
        }
        other => other,
    }
}

/// 본문의 part 쪽과 전체 쪽 수. 범위 밖이면 Err 에 오류 글이 온다.
pub fn page(text: &str, part: i128) -> Result<(String, usize), String> {
    let chars = text.chars().count();
    let total = chars.div_ceil(ITEM_PAGE_CHARS).max(1);
    if !(1..=total as i128).contains(&part) {
        return Err(format!("part 는 1부터 {total}까지"));
    }
    let part = part as usize;
    Ok((slice(text, (part - 1) * ITEM_PAGE_CHARS, part * ITEM_PAGE_CHARS), total))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_like_re_ignorecase() {
        let hit = |text: &str, term: &str| first_match(&[text.to_owned()], term).map(|h| (h.start, h.end));
        assert_eq!(hit("abc DEF", "def"), Some((4, 7)));
        assert_eq!(hit("가나다", "나"), Some((1, 2)));
        assert_eq!(hit("straße", "STRASSE"), None);
        assert_eq!(hit("ſ", "S"), Some((0, 1)));
        assert_eq!(hit("Kelvin \u{212a}", "k"), Some((0, 1)));
        assert_eq!(hit("ΣΑΣ", "ς"), Some((0, 1)));
        assert_eq!(hit("x y", ""), Some((0, 0)));
        assert_eq!(hit("맥미니 메모", "메모 없음 맥미니"), Some((0, 3)));
        assert_eq!(hit("가\u{1100}\u{1161}", "가가"), Some((0, 2)));
        assert!(hit("abc", "zzz").is_none());
    }

    #[test]
    fn excerpts_like_python() {
        let long = format!("{}표적{}", "가".repeat(200), "나".repeat(200));
        let got = excerpt(&long, "표적");
        assert_eq!(got.chars().count(), 166);
        assert!(got.starts_with("...") && got.ends_with("...") && got.contains("표적"));
        assert_eq!(excerpt("\n  첫 줄 \n둘째", "없는 말"), "첫 줄");
        assert_eq!(excerpt("   \n", "x"), "");
        assert_eq!(excerpt("한 줄", ""), "한 줄");
        assert_eq!(excerpt("# 제목\n\n둘째 줄", ""), "둘째 줄");
        assert_eq!(excerpt("# 제목\n둘째 줄", "없는 말"), "둘째 줄");
        assert_eq!(excerpt("# 제목\n둘째 줄", "제목"), "# 제목");
        assert_eq!(excerpt("# 제목만", ""), "# 제목만");
        assert_eq!(excerpt("# 닭도리탕\n\n## 재료\n\n- 닭 1kg\n## 만드는 법", ""), "- 닭 1kg");
        assert_eq!(excerpt("## 내용\n### 속 제목\n첫 글 줄", "없는 말"), "첫 글 줄");
        assert_eq!(excerpt("## 내용\n첫 글 줄", "내용"), "## 내용", "찾는 말이 제목 줄에 있으면 그 줄이다");
        assert_eq!(excerpt("## 제목뿐\n### 또 제목", ""), "## 제목뿐");
        assert_eq!(excerpt("#태그 로 시작하는 글\n둘째", ""), "#태그 로 시작하는 글");
        assert_eq!(excerpt("# 제목\n> [!summary] 요약\n> 안쪽 첫 줄\n> 둘째", ""), "> 안쪽 첫 줄");
        assert_eq!(excerpt("> [!note]- 접힘\n> > [!tip]\n> > 속 내용", "없는 말"), "> > 속 내용");
        assert_eq!(excerpt("> [!summary] 요약\n본문에 표적", "표적"), "본문에 표적");
        assert_eq!(excerpt("> [!summary] 머리만", ""), "> [!summary] 머리만");
        assert_eq!(excerpt("> 그냥 인용\n[!아님] 줄", ""), "> 그냥 인용");
    }

    #[test]
    fn pages_and_trims() {
        assert_eq!(page("", 1), Ok((String::new(), 1)));
        assert_eq!(page("", 2), Err("part 는 1부터 1까지".to_owned()));
        assert_eq!(page(&"가".repeat(8001), 2), Ok(("가".to_owned(), 2)));
        assert_eq!(page("a", 0), Err("part 는 1부터 1까지".to_owned()));
        let v = trim_view(Value::dict([
            ("body", Value::Str("가".repeat(301))),
            ("a", Value::List(vec![Value::dict([("text", Value::str("짧음"))])])),
        ]));
        assert_eq!(
            engram_core::json::dumps(&v, false, false),
            format!("{{\"body\": \"{}\", \"a\": [{{\"text\": \"짧음\"}}], \"body_cut\": true}}", "가".repeat(300))
        );
    }

    const W: usize = EXCERPT_CHARS as usize;

    /// `unicodedata.normalize("NFD", s)` 의 한글 음절 부분.
    fn nfd_hangul(s: &str) -> String {
        let mut out = String::new();
        for c in s.chars() {
            let i = c as u32;
            if !(0xAC00..=0xD7A3).contains(&i) {
                out.push(c);
                continue;
            }
            let n = i - 0xAC00;
            out.extend([0x1100 + n / 588, 0x1161 + n % 588 / 28].map(|u| char::from_u32(u).unwrap()));
            if !n.is_multiple_of(28) {
                out.push(char::from_u32(0x11A7 + n % 28).unwrap());
            }
        }
        out
    }

    fn json(v: &Value) -> String {
        engram_core::json::dumps(v, false, false)
    }

    fn view(text: &str) -> Value {
        engram_core::json::loads(text).unwrap()
    }

    #[test]
    fn test_excerpt_line_with_term() {
        assert_eq!(excerpt("첫 줄\n둘째 줄에 엔그램이 있다\n셋째", "엔그램"), "둘째 줄에 엔그램이 있다");
    }

    #[test]
    fn test_excerpt_cuts_long_line() {
        let e = excerpt(&format!("{}엔그램{}", "가".repeat(50000), "나".repeat(50000)), "엔그램");
        assert!(e.contains("엔그램") && e.chars().count() <= W + 6 && e.starts_with("...") && e.ends_with("..."), "{e}");
    }

    #[test]
    fn test_excerpt_nfd_text() {
        let text = nfd_hangul("회의록\n엔그램 회의 메모");
        assert_ne!(text, "회의록\n엔그램 회의 메모");
        assert_eq!(excerpt(&text, "엔그램"), "엔그램 회의 메모");
    }

    #[test]
    fn test_excerpt_casefold() {
        assert_eq!(excerpt("Engram Notes", "engram"), "Engram Notes");
        // 맞은 줄이 첫 줄이 아니어야 한다. 첫 줄이면 못 찾고 첫 줄로 돌아간 경우와 구별되지 않는다
        assert_eq!(excerpt("첫 줄\nEngram Notes", "engram"), "Engram Notes");
    }

    #[test]
    fn test_excerpt_no_match_first_line() {
        assert_eq!(excerpt("\n\n첫 내용 줄\n둘째", "없는말"), "첫 내용 줄");
    }

    #[test]
    fn test_excerpt_edges() {
        // 낱말이 긴 줄의 끝에 붙어 있으면 자른 쪽에만 …가 붙는다
        assert_eq!(excerpt(&format!("엔그램{}", "가".repeat(1000)), "엔그램"), format!("엔그램{}...", "가".repeat(W - 3)));
        assert_eq!(excerpt(&format!("{}엔그램", "가".repeat(1000)), "엔그램"), format!("...{}엔그램", "가".repeat(W - 3)));
        // 맞는 줄이 없으면 첫 내용 줄의 앞 EXCERPT_CHARS 자. 들여쓰기와 줄 끝 \r 은 뺀다
        assert_eq!(excerpt(&format!("\r\n  {}\r\n엔그램", "나".repeat(1000)), "없는말"), "나".repeat(W));
    }

    #[test]
    fn test_excerpt_splits_lines_only_at_newline() {
        assert_eq!(excerpt("첫 줄\n앞말 엔그램 뒤", "엔그램"), "앞말 엔그램 뒤");
        assert_eq!(excerpt("앞말 둘\u{b}셋\u{c}넷\n엔그램", "없는말"), "앞말 둘\u{b}셋\u{c}넷");
        assert_eq!(
            excerpt(&format!("{} 엔그램{}", "가".repeat(1000), "나".repeat(1000)), "엔그램"),
            format!("...{} 엔그램{}...", "가".repeat(78), "나".repeat(78))
        );
        assert_eq!(excerpt("첫 줄\r\n둘째 엔그램\r\n셋째", "엔그램"), "둘째 엔그램");
    }

    #[test]
    fn test_excerpt_multi_word_falls_back_to_word() {
        assert_eq!(excerpt("첫 줄\n회의는 내일\n엔그램 설계 메모", "엔그램 회의록"), "엔그램 설계 메모");
        // 긴 낱말부터, 길이가 같으면 쓴 순서다. 먼저 나온 줄이 이기는 게 아니다
        assert_eq!(excerpt("회의 짧음\n회의록 메모\n엔그램 메모", "회의 엔그램 회의록"), "엔그램 메모");
    }

    #[test]
    fn test_trim_view_cuts_long_fields() {
        let r = trim_view(view(&format!(
            r#"{{"open": [{{"body": "{}"}}, {{"body": "짧음"}}], "changes": [{{"text": "{}"}}]}}"#,
            "x".repeat(1000),
            "y".repeat(1000)
        )));
        let want = format!(
            r#"{{"open": [{{"body": "{}", "body_cut": true}}, {{"body": "짧음"}}], "changes": [{{"text": "{}", "text_cut": true}}]}}"#,
            "x".repeat(300),
            "y".repeat(300)
        );
        assert_eq!(json(&r), want);
    }

    #[test]
    fn test_trim_view_cuts_summary() {
        let r = trim_view(view(&format!(r#"{{"project": {{"summary": "{}"}}, "rows": [{{"summary": "짧은 요약"}}]}}"#, "요".repeat(400))));
        let want =
            format!(r#"{{"project": {{"summary": "{}", "summary_cut": true}}, "rows": [{{"summary": "짧은 요약"}}]}}"#, "요".repeat(300));
        assert_eq!(json(&r), want);
    }

    #[test]
    fn test_page_parts() {
        assert_eq!(page(&"a".repeat(20000), 1), Ok(("a".repeat(8000), 3)));
        assert_eq!(page(&"a".repeat(20000), 3).map(|p| p.0), Ok("a".repeat(4000)));
        // 빈 글도 한 쪽이다. 본문 칸이 없으면 부르는 쪽이 "" 를 넘긴다
        assert_eq!(page("", 1), Ok((String::new(), 1)));
        for bad in [0, 2] {
            assert!(page("a", bad).is_err(), "{bad}");
        }
    }
}
