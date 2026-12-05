//! 줄 비교 칸 그리기. 원고 제안·스냅샷 비교(`manuscript/write.rs`)와 노트 옛 판 비교(`item.rs`)가 같이 쓴다.
//! 조각(`pieces`)은 API 가 센다(`engram-api` 의 `diff.rs`). 모양은 page.css 의 `.ccols` `.csame` `.cpiece`.

use super::*;

/// 비교 화면에서 같은 글이 이보다 길면 조각 곁의 `NEAR` 줄씩만 보이고 가운데는 접는다.
const SAME_MOST: usize = 6;
const NEAR: usize = 2;

/// 비교 칸의 글. 줄바꿈은 그대로 보인다(page.css 의 pre-wrap). 빈 쪽은 흐린 글로 알린다.
pub(crate) fn side(class: &str, text: &str, lines: usize) -> String {
    let inner = if lines == 0 {
        r#"<span class="m">없음</span>"#.to_owned()
    } else if text.trim().is_empty() {
        format!(r#"<span class="m">빈 줄 {lines}</span>"#)
    } else {
        e(text)
    };
    format!(r#"<div class="ctext {class}">{inner}</div>"#)
}

/// 양쪽이 같은 글 한 묶음. 좁은 화면에서는 한쪽만 보인다.
fn same_row(lines: &[&str]) -> String {
    if lines.is_empty() {
        return String::new();
    }
    let text = e(&lines.join("\n"));
    format!(r#"<div class="csame"><div class="ctext">{text}</div><div class="ctext" aria-hidden="true">{text}</div></div>"#)
}

/// 조각 사이의 같은 글. `before`·`after` 는 그 앞뒤에 조각이 있는지다.
fn same_rows(lines: &[&str], before: bool, after: bool) -> String {
    if lines.len() <= SAME_MOST {
        return same_row(lines);
    }
    let (head, tail) = (if before { NEAR } else { 0 }, if after { NEAR } else { 0 });
    let mid = &lines[head..lines.len() - tail];
    format!(
        r#"{}<details class="cskip"><summary>같은 글 {}줄</summary>{}</details>{}"#,
        same_row(&lines[..head]),
        mid.len(),
        same_row(mid),
        same_row(&lines[lines.len() - tail..])
    )
}

/// 바뀐 조각 하나. 왼쪽이 앞 글(제안이면 지금 글, 옛 판이면 그때 글), 오른쪽이 뒤 글이다. 고를 수 있으면 체크 칸이 붙는다(처음에는 모두 고른 채).
pub(crate) fn piece_row(p: &Value, pick: bool) -> R<String> {
    let n = int_of(at(p, "n")?)?;
    let (del, add) = (num(at(p, "removed")?)? as usize, num(at(p, "added")?)? as usize);
    let what = match (del, add) {
        (0, a) => format!("{a}줄 추가"),
        (d, 0) => format!("{d}줄 삭제"),
        (d, a) => format!("{d}줄을 {a}줄로"),
    };
    let head = format!(r#"<b>변경 {n}</b> <span class="m">{}번째 줄 | {what}</span>"#, int_of(at(p, "line")?)?);
    let head = if pick {
        format!(r#"<label class="cpick"><input type="checkbox" data-n="{n}" checked>{head}</label>"#)
    } else {
        format!(r#"<p class="cpick">{head}</p>"#)
    };
    Ok(format!(
        r#"<div class="cpiece">{head}{}{}</div>"#,
        side("cold", s_of(at(p, "before")?)?, del),
        side("cnew", s_of(at(p, "after")?)?, add)
    ))
}

/// 앞 글(`before`)을 따라가며 같은 글과 바뀐 조각을 차례로 그린다.
pub(crate) fn diff_rows(before: &str, pieces: &[Value], pick: bool) -> R<String> {
    let lines: Vec<&str> = before.split('\n').collect();
    let (mut out, mut i) = (String::new(), 0);
    for (k, piece) in pieces.iter().enumerate() {
        let from = (num(at(piece, "line")?)? as usize).saturating_sub(1).clamp(i, lines.len());
        out += &same_rows(&lines[i..from], k > 0, true);
        out += &piece_row(piece, pick)?;
        i = (from + num(at(piece, "removed")?)? as usize).min(lines.len());
    }
    Ok(out + &same_rows(&lines[i..], !pieces.is_empty(), false))
}
