//! 줄 비교 칸 그리기. 원고 제안·스냅샷 비교(`manuscript/write.rs`)와 노트 옛 판 비교(`item.rs`)가 같이 쓴다.
//! 조각(`pieces`)은 API 가 센다(`engram-api` 의 `diff.rs`). 줄 안 바뀐 범위는 그 옆 `marks` 목록으로 같은 차례로 온다.
//! 모양은 page.css 의 `.ccols` `.csame` `.cpiece` `.cw`.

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

/// `marks` 의 한쪽(`[[시작, 끝], …]`, 글자 위치)을 읽는다. 차례대로 겹치지 않고 글 안에 있어야 한다. 아니면 `None`(줄 전체로 그림).
fn ranges(v: &Value, len: usize) -> Option<Vec<(usize, usize)>> {
    let Value::List(list) = v else { return None };
    let mut out: Vec<(usize, usize)> = Vec::new();
    for r in list {
        let Value::List(pair) = r else { return None };
        let [Value::Int(a), Value::Int(b)] = pair.as_slice() else { return None };
        let (a, b): (usize, usize) = (a.parse().ok()?, b.parse().ok()?);
        if a >= b || b > len || out.last().is_some_and(|&(_, end)| end > a) {
            return None;
        }
        out.push((a, b));
    }
    Some(out)
}

/// 바뀐 조각의 한쪽. `marks` 가 맞으면 그 범위만 `mark` 로 강조하고 칸 바탕은 뺀다(`.cw`). 아니면 `side` 그대로다.
fn marked_side(class: &str, text: &str, lines: usize, marks: &Value) -> String {
    let cs: Vec<char> = text.chars().collect();
    let Some(rs) = ranges(marks, cs.len()).filter(|_| lines > 0 && !text.trim().is_empty()) else {
        return side(class, text, lines);
    };
    let (mut out, mut i) = (String::new(), 0);
    for (a, b) in rs {
        out += &e(&cs[i..a].iter().collect::<String>());
        out += &format!("<mark>{}</mark>", e(&cs[a..b].iter().collect::<String>()));
        i = b;
    }
    out += &e(&cs[i..].iter().collect::<String>());
    format!(r#"<div class="ctext {class} cw">{out}</div>"#)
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
/// `marks` 는 이 조각의 줄 안 바뀐 범위(API `marks` 목록의 한 칸)다. `null` 이거나 모양이 틀리면 줄 전체로 그린다.
pub(crate) fn piece_row(p: &Value, marks: &Value, pick: bool) -> R<String> {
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
    let marks = |k: &str| match marks {
        Value::Dict(m) => m.get(k).unwrap_or(&Value::Null),
        _ => &Value::Null,
    };
    Ok(format!(
        r#"<div class="cpiece">{head}{}{}</div>"#,
        marked_side("cold", s_of(at(p, "before")?)?, del, marks("before")),
        marked_side("cnew", s_of(at(p, "after")?)?, add, marks("after"))
    ))
}

/// `marks`(API 가 `pieces` 옆에 같은 차례로 주는 목록)의 `k` 번째. 목록이 없으면(옛 API) `null` 이다.
pub(crate) fn marks_at(marks: &Value, k: usize) -> &Value {
    match marks {
        Value::List(list) => list.get(k).unwrap_or(&Value::Null),
        _ => &Value::Null,
    }
}

/// 앞 글(`before`)을 따라가며 같은 글과 바뀐 조각을 차례로 그린다.
pub(crate) fn diff_rows(before: &str, pieces: &[Value], marks: &Value, pick: bool) -> R<String> {
    let lines: Vec<&str> = before.split('\n').collect();
    let (mut out, mut i) = (String::new(), 0);
    for (k, piece) in pieces.iter().enumerate() {
        let from = (num(at(piece, "line")?)? as usize).saturating_sub(1).clamp(i, lines.len());
        out += &same_rows(&lines[i..from], k > 0, true);
        out += &piece_row(piece, marks_at(marks, k), pick)?;
        i = (from + num(at(piece, "removed")?)? as usize).min(lines.len());
    }
    Ok(out + &same_rows(&lines[i..], !pieces.is_empty(), false))
}

/// 한 흐름으로 엮은 비교(`.cweave`). 리베레토 다시 보내기의 「달라진 곳」(지난번에 보낸 글과 지금 나갈 글)이 쓴다.
/// 조각은 API(`engram-api` 의 `diff::weave_json`)가 센다: `[{"line": 줄, "parts": [{"k": "cx"|"del"|"ins", "t": 글}, …]}, …]`.
/// 한 곳이 한 문단이고 모르는 조각은 버린다. 빠진 글과 들어간 글은 화면 읽기 프로그램에도 말로 알린다(`.vh`).
/// `title` 은 바뀐 제목(앞, 뒤), `more` 는 싣지 않은 곳의 수다.
pub(crate) fn weave(title: Option<(&str, &str)>, pieces: &[Value], more: usize) -> String {
    let del = |t: &str| if t.is_empty() { String::new() } else { format!(r#"<del><span class="vh">빠진 글 </span>{}</del>"#, e(t)) };
    let ins = |t: &str| if t.is_empty() { String::new() } else { format!(r#"<ins><span class="vh">들어간 글 </span>{}</ins>"#, e(t)) };
    let mut out = String::new();
    if let Some((before, after)) = title {
        out += &format!(r#"<p><span class="m">제목 </span>{}{}</p>"#, del(before), ins(after));
    }
    for p in pieces {
        let Value::Dict(m) = p else { continue };
        let Some(Value::List(parts)) = m.get("parts") else { continue };
        let line: String = parts
            .iter()
            .filter_map(|x| {
                let Value::Dict(x) = x else { return None };
                let (Some(Value::Str(k)), Some(Value::Str(t))) = (x.get("k"), x.get("t")) else { return None };
                match k.as_str() {
                    "cx" => Some(e(t)),
                    "del" => Some(del(t)),
                    "ins" => Some(ins(t)),
                    _ => None,
                }
            })
            .collect();
        if !line.is_empty() {
            out += &format!("<p>{line}</p>");
        }
    }
    if out.is_empty() {
        out += r#"<p class="m">제목과 본문이 지난번에 보낸 글과 같아요.</p>"#;
    }
    if more > 0 {
        out += &format!(r#"<p class="m">그 밖에 {more}곳이 더 달라졌어요. 글 전체에서 보세요.</p>"#);
    }
    format!(r#"<div class="cweave">{out}</div>"#)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(src: &str) -> Value {
        json::loads(src).unwrap()
    }

    #[test]
    fn marked_piece_highlights_only_changed_parts_and_escapes() {
        let got = piece_row(
            &p(r#"{"n": 1, "line": 3, "removed": 1, "added": 1, "before": "a<b 가&", "after": "a<b 나&"}"#),
            &p(r#"{"before": [[4, 5]], "after": [[4, 5]]}"#),
            false,
        )
        .unwrap();
        assert!(got.contains(r#"<div class="ctext cold cw">a&lt;b <mark>가</mark>&amp;</div>"#), "{got}");
        assert!(got.contains(r#"<div class="ctext cnew cw">a&lt;b <mark>나</mark>&amp;</div>"#), "{got}");
    }

    #[test]
    fn empty_mark_list_keeps_side_plain_and_offsets_count_chars() {
        let got = piece_row(
            &p(r#"{"n": 1, "line": 1, "removed": 1, "added": 1, "before": "x 👍🏽", "after": "x 👍🏽 <끝>"}"#),
            &p(r#"{"before": [], "after": [[4, 8]]}"#),
            false,
        )
        .unwrap();
        assert!(got.contains(r#"<div class="ctext cold cw">x 👍🏽</div>"#), "{got}");
        assert!(got.contains(r#"<div class="ctext cnew cw">x 👍🏽<mark> &lt;끝&gt;</mark></div>"#), "{got}");
    }

    #[test]
    fn piece_without_marks_is_drawn_as_before() {
        let piece = p(r#"{"n": 2, "line": 4, "removed": 1, "added": 1, "before": "<가>", "after": "나"}"#);
        let want = r#"<div class="cpiece"><label class="cpick"><input type="checkbox" data-n="2" checked><b>변경 2</b> <span class="m">4번째 줄 | 1줄을 1줄로</span></label><div class="ctext cold">&lt;가&gt;</div><div class="ctext cnew">나</div></div>"#;
        assert_eq!(piece_row(&piece, &Value::Null, true).unwrap(), want);
        assert_eq!(piece_row(&piece, &p("[1, 2]"), true).unwrap(), want);
    }

    #[test]
    fn broken_marks_fall_back_to_whole_side() {
        let piece = p(r#"{"n": 1, "line": 1, "removed": 1, "added": 1, "before": "가나다", "after": "가나라"}"#);
        for marks in [r#"[[0, 9]]"#, r#"[[2, 1]]"#, r#"[[0, 2], [1, 3]]"#, r#"[["a", 1]]"#, r#""x""#] {
            let got = piece_row(&piece, &p(&format!(r#"{{"before": {marks}, "after": [[2, 3]]}}"#)), false).unwrap();
            assert!(got.contains(r#"<div class="ctext cold">가나다</div>"#), "{marks}: {got}");
            assert!(got.contains(r#"<div class="ctext cnew cw">가나<mark>라</mark></div>"#), "{marks}: {got}");
        }
    }

    #[test]
    fn multi_line_marks_cut_across_newlines() {
        // API 가 2줄 → 2줄 조각에 주는 모양: 위치는 "\n" 으로 이은 조각 글에서 센다. 둘째 줄은 거의 다 바뀌어 줄 전체가 한 범위다
        let got = piece_row(
            &p(r#"{"n": 1, "line": 1, "removed": 2, "added": 2, "before": "민수가 왔다\n비가 내렸다", "after": "민수는 왔다\n눈부신 아침!"}"#),
            &p(r#"{"before": [[2, 3], [7, 13]], "after": [[2, 3], [7, 14]]}"#),
            false,
        )
        .unwrap();
        assert!(got.contains("<div class=\"ctext cold cw\">민수<mark>가</mark> 왔다\n<mark>비가 내렸다</mark></div>"), "{got}");
        assert!(got.contains("<div class=\"ctext cnew cw\">민수<mark>는</mark> 왔다\n<mark>눈부신 아침!</mark></div>"), "{got}");
    }

    #[test]
    fn blank_side_keeps_blank_line_label() {
        let got = piece_row(
            &p(r#"{"n": 1, "line": 1, "removed": 1, "added": 1, "before": "   ", "after": "가 "}"#),
            &p(r#"{"before": [[0, 3]], "after": [[0, 1]]}"#),
            false,
        )
        .unwrap();
        assert!(got.contains(r#"<div class="ctext cold"><span class="m">빈 줄 1</span></div>"#), "{got}");
        assert!(got.contains(r#"<div class="ctext cnew cw"><mark>가</mark> </div>"#), "{got}");
    }

    #[test]
    fn diff_rows_takes_marks_beside_pieces() {
        let pieces = [
            p(r#"{"n": 1, "line": 2, "removed": 1, "added": 1, "before": "민수가 왔다", "after": "민수는 왔다"}"#),
            p(r#"{"n": 2, "line": 3, "removed": 1, "added": 1, "before": "끝 줄", "after": "새 끝"}"#),
        ];
        let marks = p(r#"[{"before": [[2, 3]], "after": [[2, 3]]}, null]"#);
        let got = diff_rows("첫 줄\n민수가 왔다\n끝 줄", &pieces, &marks, false).unwrap();
        assert!(got.contains(r#"<div class="ctext cold cw">민수<mark>가</mark> 왔다</div>"#), "{got}");
        assert!(got.contains(r#"<div class="ctext cold">끝 줄</div>"#), "{got}");
        // 옛 API 처럼 marks 가 없어도 그린다
        let old = diff_rows("첫 줄\n민수가 왔다\n끝 줄", &pieces, &Value::Null, false).unwrap();
        assert!(old.contains(r#"<div class="ctext cold">민수가 왔다</div>"#), "{old}");
    }
}
