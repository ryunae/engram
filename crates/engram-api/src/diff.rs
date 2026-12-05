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
}
