//! 줄 단위 비교. 원고 제안·스냅샷 비교(`ms.rs`)와 노트 옛 판 비교(`reads.rs` 의 `/item/version/compare`)가 같이 쓴다.

use engram_core::json::Value;

/// 줄 수의 곱이 이보다 크면 가운데를 조각 하나로 본다(표 4MB).
const DIFF_CELLS: usize = 1_000_000;

/// 바뀐 줄 묶음 하나. 앞 글의 `at` 줄(0부터)에서 `del` 줄이 빠지고 `add` 가 들어온다.
#[derive(Debug, PartialEq)]
pub(crate) struct Piece<'a> {
    pub(crate) at: usize,
    pub(crate) del: usize,
    pub(crate) add: Vec<&'a str>,
}

/// 줄 단위 비교. 문단이 한 줄인 글이라 조각 하나가 고친 문단 묶음이다.
pub(crate) fn pieces<'a>(before: &'a str, after: &'a str) -> Vec<Piece<'a>> {
    let (a, b): (Vec<&str>, Vec<&str>) = (before.split('\n').collect(), after.split('\n').collect());
    let pre = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let suf = a[pre..].iter().rev().zip(b[pre..].iter().rev()).take_while(|(x, y)| x == y).count();
    let (a, b) = (&a[pre..a.len() - suf], &b[pre..b.len() - suf]);
    let (n, m) = (a.len(), b.len());
    if n + m == 0 {
        return Vec::new();
    }
    // ponytail: 표를 통째로 채우는 LCS 다. 한도를 넘는 긴 글은 조각이 하나로 뭉친다. 그게 불편해지면 Myers 로 바꾼다
    if n.saturating_mul(m) > DIFF_CELLS {
        return vec![Piece { at: pre, del: n, add: b.to_vec() }];
    }
    let w = m + 1;
    let mut t = vec![0u32; (n + 1) * w];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            t[i * w + j] = if a[i] == b[j] { t[(i + 1) * w + j + 1] + 1 } else { t[(i + 1) * w + j].max(t[i * w + j + 1]) };
        }
    }
    let (mut out, mut open): (Vec<Piece>, Option<Piece>) = (Vec::new(), None);
    let (mut i, mut j) = (0, 0);
    while i < n || j < m {
        if i < n && j < m && a[i] == b[j] {
            out.extend(open.take());
            (i, j) = (i + 1, j + 1);
            continue;
        }
        let p = open.get_or_insert(Piece { at: pre + i, del: 0, add: Vec::new() });
        if i < n && (j == m || t[(i + 1) * w + j] >= t[i * w + j + 1]) {
            p.del += 1;
            i += 1;
        } else {
            p.add.push(b[j]);
            j += 1;
        }
    }
    out.extend(open);
    out
}

/// 줄 안에서 이보다 많이 바뀌면(글자 비율 `REWRITE_IN / REWRITE_OF`, 70%) 줄 전체가 바뀐 것으로 본다.
const REWRITE_IN: usize = 7;
const REWRITE_OF: usize = 10;

/// 한 응답(`marks_json` 한 번)에서 줄 안 비교에 쓰는 표 칸의 합의 끝. 다 쓰면 남은 줄은 줄 전체로 그린다.
const MARK_CELLS: usize = 2 * DIFF_CELLS;

/// 한글 음절, 한자, 가나는 한 글자가 한 토큰이다. 조사 하나, 어미 하나가 바뀐 것만 보이게 한다.
fn syllable(c: char) -> bool {
    matches!(c as u32, 0xAC00..=0xD7A3 | 0x1100..=0x115F | 0x3130..=0x318F | 0x3040..=0x30FF | 0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xF900..=0xFAFF)
}

/// 앞 글자에 붙어 한 덩어리로 보이는 글자: 결합 부호, 이체 선택자, ZWJ, 피부색, 태그, 풀어 쓴 한글의 중성·종성.
fn joins(c: char) -> bool {
    matches!(c as u32,
        0x0300..=0x036F | 0x1AB0..=0x1AFF | 0x1DC0..=0x1DFF | 0x20D0..=0x20FF | 0xFE20..=0xFE2F
        | 0xFE00..=0xFE0F | 0xE0100..=0xE01EF | 0x200D | 0x1F3FB..=0x1F3FF | 0xE0020..=0xE007F
        | 0x1160..=0x11FF | 0xD7B0..=0xD7FF)
}

fn regional(c: char) -> bool {
    matches!(c as u32, 0x1F1E6..=0x1F1FF)
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Word,
    Space,
    One,
}

/// 줄을 토큰으로 나눈다. `(시작 글자 위치, 끝 글자 위치)`. 같은 글이면 같은 토큰이다.
/// 영문·숫자는 이어진 낱말, 빈칸은 이어진 묶음, 한글 음절과 그 밖의 글자(구두점, 그림 글자)는 한 글자씩이고,
/// 붙는 글자(`joins`)와 ZWJ 다음 글자, 국기 두 글자는 앞 토큰에 붙인다.
fn tokens(cs: &[char]) -> Vec<(usize, usize)> {
    let mut out: Vec<(usize, usize, Kind)> = Vec::new();
    for (i, &c) in cs.iter().enumerate() {
        let kind = if c.is_whitespace() {
            Kind::Space
        } else if (c.is_alphanumeric() || c == '_') && !syllable(c) {
            Kind::Word
        } else {
            Kind::One
        };
        if let Some(last) = out.last_mut() {
            let prev = cs[i - 1];
            let flag = regional(c) && last.1 - last.0 == 1 && regional(prev);
            if (kind != Kind::Space && (joins(c) || prev == '\u{200d}')) || flag || (kind == last.2 && kind != Kind::One) {
                last.1 = i + 1;
                continue;
            }
        }
        out.push((i, i + 1, kind));
    }
    out.into_iter().map(|(a, b, _)| (a, b)).collect()
}

/// 바뀐 토큰을 이어 붙인 범위.
fn spans(tok: &[(usize, usize)], kept: &[bool]) -> Vec<(usize, usize)> {
    let mut out: Vec<(usize, usize)> = Vec::new();
    for (&(a, b), &k) in tok.iter().zip(kept) {
        if k {
            continue;
        }
        match out.last_mut() {
            Some(last) if last.1 == a => last.1 = b,
            _ => out.push((a, b)),
        }
    }
    out
}

/// 한 줄 안에서 바뀐 범위(글자 위치, 끝 제외). `(앞 줄의 범위, 뒤 줄의 범위)`.
/// 줄의 70% 넘게 바뀌었거나, 한쪽이 비었거나, 계산이 너무 크면 `None`(줄 전체가 바뀐 것으로 본다).
pub(crate) fn line_marks(before: &str, after: &str, budget: &mut usize) -> Option<Marks> {
    let (x, y): (Vec<char>, Vec<char>) = (before.chars().collect(), after.chars().collect());
    if x.is_empty() || y.is_empty() {
        return None;
    }
    let (tx, ty) = (tokens(&x), tokens(&y));
    let a: Vec<&[char]> = tx.iter().map(|&(s, e)| &x[s..e]).collect();
    let b: Vec<&[char]> = ty.iter().map(|&(s, e)| &y[s..e]).collect();
    // 앞뒤로 같은 토큰은 표 없이 「같음」이다. 긴 문단의 한 글자 고침도 가운데만 표를 채운다
    let pre = a.iter().zip(&b).take_while(|(p, q)| p == q).count();
    let suf = a[pre..].iter().rev().zip(b[pre..].iter().rev()).take_while(|(p, q)| p == q).count();
    let (n, m) = (a.len() - pre - suf, b.len() - pre - suf);
    let cells = n.saturating_mul(m);
    if cells > DIFF_CELLS || cells > *budget {
        return None;
    }
    *budget -= cells;
    let (ma, mb) = (&a[pre..pre + n], &b[pre..pre + m]);
    let w = m + 1;
    let mut t = vec![0u32; (n + 1) * w];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            t[i * w + j] = if ma[i] == mb[j] { t[(i + 1) * w + j + 1] + 1 } else { t[(i + 1) * w + j].max(t[i * w + j + 1]) };
        }
    }
    let (mut ka, mut kb) = (vec![true; a.len()], vec![true; b.len()]);
    ka[pre..pre + n].fill(false);
    kb[pre..pre + m].fill(false);
    let (mut i, mut j) = (0, 0);
    while i < n && j < m {
        if ma[i] == mb[j] {
            (ka[pre + i], kb[pre + j]) = (true, true);
            (i, j) = (i + 1, j + 1);
        } else if t[(i + 1) * w + j] >= t[i * w + j + 1] {
            i += 1;
        } else {
            j += 1;
        }
    }
    let (sa, sb) = (spans(&tx, &ka), spans(&ty, &kb));
    let changed: usize = sa.iter().chain(&sb).map(|(s, e)| e - s).sum();
    // 정수로 비교한다. f64 의 0.7 * 180.0 은 125.99999999999999 라 정확히 70% 인 줄을 넘는다고 본다
    if changed.saturating_mul(REWRITE_OF) > REWRITE_IN.saturating_mul(x.len() + y.len()) {
        return None;
    }
    Some((sa, sb))
}

/// 같은 줄 수로 바뀐 조각은 줄끼리 짝지어 줄 안 범위를 센다. 위치는 조각 글(`\n` 으로 이은 것)의 글자 위치다.
/// 짝 가운데 하나도 줄 안 범위가 없으면(모두 거의 다시 씀) `None` 이고 화면은 줄 전체를 바뀐 것으로 그린다.
fn piece_marks(old: &[&str], new: &[&str], budget: &mut usize) -> Option<Marks> {
    if old.is_empty() || old.len() != new.len() {
        return None;
    }
    let (mut out, mut any, mut at) = ((Vec::new(), Vec::new()), false, (0, 0));
    for (x, y) in old.iter().zip(new) {
        let (lx, ly) = (x.chars().count(), y.chars().count());
        let (sx, sy) = match line_marks(x, y, budget) {
            Some(got) => {
                // 바뀐 곳이 없는 짝(같은 빈칸 줄 등)은 줄 안 강조가 있다고 치지 않는다
                any |= !(got.0.is_empty() && got.1.is_empty());
                got
            }
            None => (if lx > 0 { vec![(0, lx)] } else { vec![] }, if ly > 0 { vec![(0, ly)] } else { vec![] }),
        };
        out.0.extend(sx.into_iter().map(|(s, e)| (s + at.0, e + at.0)));
        out.1.extend(sy.into_iter().map(|(s, e)| (s + at.1, e + at.1)));
        at = (at.0 + lx + 1, at.1 + ly + 1);
    }
    any.then_some(out)
}

/// 글자 위치 범위 목록.
pub(crate) type Marks = (Vec<(usize, usize)>, Vec<(usize, usize)>);

/// 조각 목록의 JSON. `n` 은 수락할 때 고르는 번호(1부터), `line` 은 앞 글의 줄(1부터)이다.
pub(crate) fn pieces_json(before: &str, all: &[Piece]) -> Value {
    let a: Vec<&str> = before.split('\n').collect();
    let row = |(k, p): (usize, &Piece)| {
        Value::dict([
            ("n", Value::int(k as i128 + 1)),
            ("line", Value::int(p.at as i128 + 1)),
            ("removed", Value::int(p.del as i128)),
            ("added", Value::int(p.add.len() as i128)),
            ("before", Value::Str(a[p.at..p.at + p.del].join("\n"))),
            ("after", Value::Str(p.add.join("\n"))),
        ])
    };
    Value::List(all.iter().enumerate().map(row).collect())
}

/// 조각마다 줄 안 바뀐 범위. `pieces_json` 과 같은 차례의 목록이고, 응답에서 `pieces` 옆 `marks` 로 싣는다.
/// 한 칸은 `{"before": [[시작, 끝], …], "after": […]}`(조각 글의 글자 위치, 끝 제외)이거나 `null`(줄 전체로 그림)이다.
pub(crate) fn marks_json(before: &str, all: &[Piece]) -> Value {
    let a: Vec<&str> = before.split('\n').collect();
    let list = |v: Vec<(usize, usize)>| {
        Value::List(v.into_iter().map(|(s, e)| Value::List(vec![Value::int(s as i128), Value::int(e as i128)])).collect())
    };
    let mut budget = MARK_CELLS;
    let one = |p: &Piece| match piece_marks(&a[p.at..p.at + p.del], &p.add, &mut budget) {
        Some((x, y)) => Value::dict([("before", list(x)), ("after", list(y))]),
        None => Value::Null,
    };
    Value::List(all.iter().map(one).collect())
}

/// 「달라진 곳」에 보이는 조각 수의 끝. 넘는 조각은 수만 센다(`more`).
#[cfg(feature = "libretto")]
const WEAVE_MAX: usize = 60;

/// 고친 글을 한 흐름으로: 같은 글(`cx`), 빠진 글(`del`), 들어온 글(`ins`). 리베레토로 다시 보내기의 「달라진 곳」(지난번에 보낸
/// 글과 지금 나갈 글)이 쓴다. 답은 `{"pieces": [{"line": 앞 글의 줄(1부터), "parts": [{"k": "cx"|"del"|"ins", "t": 글}, …]}, …],
/// "count": 조각 수, "more": 싣지 않은 조각 수}` 다. 같은 줄 수로 바뀐 조각은 줄 안 범위([`piece_marks`])로 엮고, 그 밖이나 거의 다시
/// 쓴 조각은 빠진 줄 전체와 들어온 줄 전체다.
#[cfg(feature = "libretto")]
pub(crate) fn weave_json(before: &str, after: &str) -> Value {
    let all = pieces(before, after);
    let a: Vec<&str> = before.split('\n').collect();
    let mut budget = MARK_CELLS;
    let one = |p: &Piece, budget: &mut usize| {
        let (old, new) = (a[p.at..p.at + p.del].join("\n"), p.add.join("\n"));
        let parts =
            piece_marks(&a[p.at..p.at + p.del], &p.add, budget).and_then(|m| weave(&old, &new, &m)).unwrap_or_else(|| whole(&old, &new));
        let parts = parts.into_iter().map(|(k, t)| Value::dict([("k", Value::str(k)), ("t", Value::Str(t))])).collect();
        Value::dict([("line", Value::int(p.at as i128 + 1)), ("parts", Value::List(parts))])
    };
    let list = all.iter().take(WEAVE_MAX).map(|p| one(p, &mut budget)).collect();
    Value::dict([
        ("pieces", Value::List(list)),
        ("count", Value::int(all.len() as i128)),
        ("more", Value::int(all.len().saturating_sub(WEAVE_MAX) as i128)),
    ])
}

/// 빠진 글 전체와 들어온 글 전체.
#[cfg(feature = "libretto")]
fn whole(old: &str, new: &str) -> Vec<(&'static str, String)> {
    [("del", old), ("ins", new)].into_iter().filter(|(_, t)| !t.is_empty()).map(|(k, t)| (k, t.to_owned())).collect()
}

/// 줄 안 범위(`m`: 앞 글과 뒤 글의 바뀐 글자 범위)로 두 글을 한 흐름으로 엮는다. 바뀌지 않은 글자는 두 글에서 차례가 같다.
/// 어긋나면(그럴 일은 없지만) `None` 이고 부르는 쪽이 줄 전체로 그린다. 같은 자리에서는 빠진 글이 먼저다.
#[cfg(feature = "libretto")]
fn weave(old: &str, new: &str, m: &Marks) -> Option<Vec<(&'static str, String)>> {
    let (x, y): (Vec<char>, Vec<char>) = (old.chars().collect(), new.chars().collect());
    let (mut i, mut j, mut ri, mut rj) = (0, 0, 0, 0);
    let mut out: Vec<(&'static str, String)> = Vec::new();
    let mut push = |k: &'static str, t: &[char]| {
        if t.is_empty() {
            return;
        }
        match out.last_mut() {
            Some((lk, lt)) if *lk == k => lt.extend(t),
            _ => out.push((k, t.iter().collect())),
        }
    };
    while i < x.len() || j < y.len() {
        if let Some(&(s, e)) = m.0.get(ri).filter(|r| r.0 == i) {
            push("del", x.get(s..e)?);
            (i, ri) = (e, ri + 1);
        } else if let Some(&(s, e)) = m.1.get(rj).filter(|r| r.0 == j) {
            push("ins", y.get(s..e)?);
            (j, rj) = (e, rj + 1);
        } else if i < x.len() && j < y.len() && x[i] == y[j] {
            push("cx", &x[i..=i]);
            (i, j) = (i + 1, j + 1);
        } else {
            return None;
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use engram_core::json;

    #[test]
    fn pieces_json_counts_lines_from_one() {
        let before = "가\n나\n다";
        let all = pieces(before, "가\n나2\n다\n라");
        let got = json::dumps(&pieces_json(before, &all), false, false);
        assert_eq!(
            got,
            r#"[{"n": 1, "line": 2, "removed": 1, "added": 1, "before": "나", "after": "나2"}, {"n": 2, "line": 4, "removed": 0, "added": 1, "before": "", "after": "라"}]"#
        );
    }

    fn m(b: &str, a: &str) -> Option<Marks> {
        let mut plenty = usize::MAX;
        line_marks(b, a, &mut plenty)
    }

    /// 한글 음절 `n` 개. `from` 부터 차례로 서로 다른 글자다.
    fn syl(from: u32, n: u32) -> String {
        (from..from + n).map(|c| char::from_u32(c).unwrap()).collect()
    }

    #[test]
    fn one_particle_changes_one_syllable() {
        assert_eq!(m("민수가 왔다", "민수는 왔다"), Some((vec![(2, 3)], vec![(2, 3)])));
        assert_eq!(m("지수는 문을 닫았다.", "지수는 문을 열었다."), Some((vec![(7, 9)], vec![(7, 9)])));
    }

    #[test]
    fn latin_words_change_whole() {
        assert_eq!(m("I like red apples", "I like green apples"), Some((vec![(7, 10)], vec![(7, 12)])));
    }

    #[test]
    fn added_words_mark_only_the_new_side() {
        assert_eq!(m("눈이 내렸다.", "밤새 눈이 내렸다."), Some((vec![], vec![(0, 3)])));
    }

    #[test]
    fn empty_side_is_whole() {
        assert_eq!(m("", "새 글"), None);
        assert_eq!(m("가나다", ""), None);
        assert_eq!(m("", ""), None);
    }

    #[test]
    fn emoji_and_combining_marks_stay_whole() {
        // 피부색이 붙은 그림 글자, 결합 악센트, ZWJ 로 이은 가족 그림 글자는 한 덩어리다
        assert_eq!(m("좋아요 👍🏽 끝", "좋아요 👍🏿 끝"), Some((vec![(4, 6)], vec![(4, 6)])));
        assert_eq!(m("cafe\u{301} 메뉴판", "cafe 메뉴판"), Some((vec![(0, 5)], vec![(0, 4)])));
        assert_eq!(m("👨\u{200d}👩\u{200d}👧 우리 가족 사진", "👨\u{200d}👩\u{200d}👦 우리 가족 사진"), Some((vec![(0, 5)], vec![(0, 5)])));
        assert_eq!(m("한글 가\u{1161} 끝말", "한글 나\u{1161} 끝말"), Some((vec![(3, 5)], vec![(3, 5)])));
    }

    #[test]
    fn too_long_line_is_whole() {
        // 양 끝이 달라 앞뒤 같은 글을 떼어도 가운데 토큰이 1003 × 1003 이라 표가 DIFF_CELLS 를 넘는다
        let b = format!("다{}라", "가".repeat(1001));
        let a = format!("마{}바", "가".repeat(1001));
        assert_eq!(m(&b, &a), None);
    }

    #[test]
    fn one_fix_in_long_paragraph_is_marked() {
        // 한 줄짜리 긴 문단에서 한 글자만 고친 것. 앞뒤 같은 글은 표를 만들기 전에 뗀다
        let b = "가".repeat(1001);
        let a = format!("{}나", "가".repeat(1000));
        assert_eq!(m(&b, &a), Some((vec![(1000, 1001)], vec![(1000, 1001)])));
        let b = format!("{}다{}", "가".repeat(3000), "나".repeat(3000));
        let a = format!("{}라{}", "가".repeat(3000), "나".repeat(3000));
        assert_eq!(m(&b, &a), Some((vec![(3000, 3001)], vec![(3000, 3001)])));
    }

    #[test]
    fn rewrite_boundary_is_seventy_percent() {
        // 바뀐 글자 / 양쪽 글자 합. 70% 까지는 줄 안 강조, 넘으면 줄 전체
        let near = |common: u32, left: u32, right: u32| {
            let head = syl(0xAC00, common);
            m(&format!("{head}{}", syl(0xB000, left)), &format!("{head}{}", syl(0xC000, right)))
        };
        assert!(near(2, 5, 4).is_some(), "9/13 = 69.2%");
        assert!(near(3, 7, 7).is_some(), "14/20 = 70%");
        assert!(near(27, 63, 63).is_some(), "126/180 = 70% (0.7 * 180.0 은 f64 에서 125.99999999999999)");
        assert_eq!(near(3, 7, 8), None, "15/21 = 71.4%");
        assert_eq!(near(27, 63, 64), None, "127/181 = 70.2%");
    }

    #[test]
    fn piece_marks_share_one_cell_budget() {
        // 줄마다 가운데가 600 × 600 = 360000 칸이다. 예산 500000 이면 첫 줄만 줄 안으로 세고 둘째 줄은 줄 전체다
        let line = |l: char, r: char| format!("{l}{}{r}", "가".repeat(598));
        let (b1, b2, a1, a2) = (line('다', '라'), line('마', '바'), line('사', '아'), line('자', '차'));
        let mut budget = 500_000;
        let got = piece_marks(&[&b1, &b2], &[&a1, &a2], &mut budget);
        assert_eq!(got, Some((vec![(0, 1), (599, 600), (601, 1201)], vec![(0, 1), (599, 600), (601, 1201)])));
        assert_eq!(budget, 500_000 - 360_000);
        // 처음부터 모자라면 계산하지 않고 null
        assert_eq!(piece_marks(&[&b1], &[&a1], &mut 1000), None);
    }

    #[test]
    fn unchanged_pair_alone_does_not_turn_on_marks() {
        // 다른 줄은 다 다시 썼고 같은 빈칸 줄만 짝이 맞으면 조각 전체를 줄 단위로 그린다
        let mut plenty = usize::MAX;
        assert_eq!(piece_marks(&["비가 내렸다", "  "], &["눈부신 아침!", "  "], &mut plenty), None);
    }

    #[test]
    fn mostly_rewritten_line_is_whole() {
        assert_eq!(m("비가 내렸다", "눈부신 아침!"), None);
    }

    #[test]
    fn zwj_does_not_swallow_a_following_space() {
        // ZWJ 다음 글자는 앞 토큰에 붙지만 빈칸은 붙이지 않는다
        assert_eq!(m("가\u{200d} 나다라마", "가\u{200d}  나다라마"), Some((vec![(2, 3)], vec![(2, 4)])));
    }

    #[test]
    fn decomposed_hangul_and_flags_stay_whole() {
        // 풀어 쓴(NFD) 한글 한 음절: 초성 + 중성 + 종성. 각 → 낙
        assert_eq!(m("한 \u{1100}\u{1161}\u{11a8} 끝", "한 \u{1102}\u{1161}\u{11a8} 끝"), Some((vec![(2, 5)], vec![(2, 5)])));
        // 국기는 지역 글자 두 개가 한 덩어리, 이어 붙은 국기는 두 개씩 나뉜다
        assert_eq!(m("🇰🇷 여행 계획", "🇺🇸 여행 계획"), Some((vec![(0, 2)], vec![(0, 2)])));
        assert_eq!(m("🇰🇷🇺🇸 회의 메모", "🇰🇷🇯🇵 회의 메모"), Some((vec![(2, 4)], vec![(2, 4)])));
    }

    #[test]
    fn marks_json_is_a_list_beside_pieces() {
        let before = "가\n나\n다";
        let got = json::dumps(&marks_json(before, &pieces(before, "가\n나2\n다\n라")), false, false);
        assert_eq!(got, r#"[{"before": [], "after": [[1, 2]]}, null]"#);
    }

    #[test]
    fn equal_sized_piece_pairs_lines_and_offsets_cross_newlines() {
        let before = "민수가 왔다\n비가 내렸다";
        let after = "민수는 왔다\n눈부신 아침!";
        let got = json::dumps(&marks_json(before, &pieces(before, after)), false, false);
        // 둘째 짝은 거의 다 바뀌어 그 줄 전체가 한 범위다. 위치는 "\n" 으로 이은 조각 글에서 센다
        assert_eq!(got, r#"[{"before": [[2, 3], [7, 13]], "after": [[2, 3], [7, 14]]}]"#);
    }

    #[test]
    fn unequal_or_whole_pieces_have_no_marks() {
        let got = json::dumps(&marks_json("가\n나", &pieces("가\n나", "가\n다\n라")), false, false);
        assert_eq!(got, "[null]");
        let got = json::dumps(&marks_json("비가 내렸다", &pieces("비가 내렸다", "눈부신 아침!")), false, false);
        assert_eq!(got, "[null]");
    }

    /// 조각 하나의 흐름을 `종류:글` 로 이어 본다.
    #[cfg(feature = "libretto")]
    fn woven(before: &str, after: &str) -> Vec<String> {
        let v = weave_json(before, after);
        let Value::Dict(d) = &v else { panic!() };
        let Some(Value::List(ps)) = d.get("pieces") else { panic!() };
        ps.iter()
            .map(|p| {
                let Value::Dict(p) = p else { panic!() };
                let Some(Value::List(parts)) = p.get("parts") else { panic!() };
                parts
                    .iter()
                    .map(|x| {
                        let Value::Dict(x) = x else { panic!() };
                        match (x.get("k"), x.get("t")) {
                            (Some(Value::Str(k)), Some(Value::Str(t))) => format!("{k}:{t}"),
                            _ => panic!(),
                        }
                    })
                    .collect::<Vec<_>>()
                    .join(" / ")
            })
            .collect()
    }

    #[cfg(feature = "libretto")]
    #[test]
    fn weave_keeps_unchanged_words_as_context() {
        // 한 문단 안: 같은 글은 cx, 빠진 글과 들어온 글은 그 자리에
        assert_eq!(
            woven("가루는 색으로 가리기 어렵습니다.", "가루는 색으로 가리기 어렵습니다. 원산지를 보세요."),
            ["cx:가루는 색으로 가리기 어렵습니다. / ins: 원산지를 보세요."]
        );
        assert_eq!(woven("차는 70도 물에 우립니다", "차는 85도 물에 우립니다"), ["cx:차는  / del:70 / ins:85 / cx:도 물에 우립니다"]);
        // 줄 수가 다르거나 거의 다시 쓴 조각은 줄 전체, 지운 문단은 del 하나, 새 문단은 ins 하나
        assert_eq!(woven("가\n나\n다", "가\n다"), ["del:나"]);
        assert_eq!(woven("가\n다", "가\n나\n다"), ["ins:나"]);
        assert_eq!(woven("비가 내렸다", "눈부신 아침!"), ["del:비가 내렸다 / ins:눈부신 아침!"]);
        // 같은 글이면 조각이 없다
        assert!(woven("같은 글", "같은 글").is_empty());
        let v = weave_json("가", "나");
        assert_eq!(
            json::dumps(&v, false, false),
            r#"{"pieces": [{"line": 1, "parts": [{"k": "del", "t": "가"}, {"k": "ins", "t": "나"}]}], "count": 1, "more": 0}"#
        );
    }

    #[cfg(feature = "libretto")]
    #[test]
    fn weave_counts_pieces_past_the_limit() {
        let before: Vec<String> = (0..70).map(|n| format!("줄 {n}")).collect();
        let after: Vec<String> = (0..70).map(|n| if n % 2 == 0 { format!("고친 줄 {n} 끝") } else { format!("줄 {n}") }).collect();
        let v = weave_json(&before.join("\n"), &after.join("\n"));
        let Value::Dict(d) = &v else { panic!() };
        assert_eq!((d.get("count"), d.get("more")), (Some(&Value::int(35)), Some(&Value::int(0))));
        let after: Vec<String> = (0..140).map(|n| format!("새 {n}")).collect();
        let before: Vec<String> = (0..140).map(|n| if n % 2 == 0 { format!("옛 {n}") } else { format!("새 {n}") }).collect();
        let v = weave_json(&before.join("\n"), &after.join("\n"));
        let Value::Dict(d) = &v else { panic!() };
        assert_eq!((d.get("count"), d.get("more")), (Some(&Value::int(70)), Some(&Value::int(10))));
    }
}
