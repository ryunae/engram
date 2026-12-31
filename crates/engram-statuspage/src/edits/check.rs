//! 칸 검사. 화면이 보낸 값 하나하나의 모양을 본다. 실패는 `Bad` 하나다.

use super::*;

/// 칸 검사의 실패. `(TypeError, ValueError)` 자리다.
pub(super) struct Bad;
pub(super) type F<T> = Result<T, Bad>;

pub(super) fn small(v: &Value) -> Option<i128> {
    match v {
        Value::Int(n) => n.parse().ok(),
        _ => None,
    }
}

pub(super) fn int_in(v: &Value, lo: i128, hi: i128) -> bool {
    small(v).is_some_and(|n| lo <= n && n <= hi)
}

pub(super) fn is_id(v: &Value) -> bool {
    int_in(v, 1, ID_TOP)
}

pub(super) fn item_id(v: &Value) -> F<Value> {
    if is_id(v) { Ok(v.clone()) } else { Err(Bad) }
}

pub(super) fn version(v: &Value) -> F<Value> {
    if int_in(v, 1, VERSION_TOP) { Ok(v.clone()) } else { Err(Bad) }
}

pub(super) fn text(v: &Value) -> F<&str> {
    match v {
        Value::Str(s) => Ok(s),
        _ => Err(Bad),
    }
}

/// `unicodedata.normalize("NFC", v).strip()`.
pub(super) fn clean(v: &Value) -> F<String> {
    Ok(py::strip(&nfc(text(v)?)).to_owned())
}

pub(super) fn hides(t: &str, allow: &str) -> bool {
    t.chars().any(|c| hidden(c) && !allow.contains(c))
}

/// 제목 글자 수 한도(1~200). 새 화면도 같은 값이고, `[[이름]]` 으로 잇는 이름 한도(API `/names`)와 같다.
/// API 와 DB 는 빈 제목만 거절한다. 봇의 남기기, 노션 동기화, 가져오기가 API 로 쓰는데 길이로 거절하면 그 쓰기가 통째로
/// 실패하기 때문이다(DESIGN 「코어」). 화면에서 고칠 때는 이 한도 안으로 줄인다.
pub(crate) const TITLE_MAX: usize = 200;

pub(super) fn title_of(v: &Value) -> F<String> {
    let t = clean(v)?;
    let bidi = |c| matches!(c, '\u{61c}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}');
    let unseen = t.chars().any(|c| bidi(c) || (hidden(c) && !matches!(c, '\u{200c}' | '\u{200d}')));
    if !(1..=TITLE_MAX).contains(&chars(&t)) || unseen || !visible(&t) {
        return Err(Bad);
    }
    Ok(t)
}

/// 미연결 언급으로 이을 이름: 제목 규칙에 세 글자 이상, [[ ]] 안에 들어갈 수 없는 글자(`[` `]` `|` `#` 줄바꿈)는 없다.
pub(super) fn mention(v: &Value) -> F<Value> {
    let t = title_of(v)?;
    if chars(&t) < 3 || t.contains(['[', ']', '|', '#', '\n', '\r']) {
        return Err(Bad);
    }
    Ok(Value::Str(t))
}

pub(super) fn title(v: &Value) -> F<Value> {
    title_of(v).map(Value::Str)
}

/// `[0-9]{4}-[0-9]{2}-[0-9]{2}` 인 있는 날.
pub(super) fn is_day(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 10
        && b.iter().enumerate().all(|(i, c)| if i == 4 || i == 7 { *c == b'-' } else { c.is_ascii_digit() })
        && Date::parse(s).is_some()
}

pub(super) fn day(v: &Value) -> F<Value> {
    if matches!(v, Value::Null) || is_day(text(v)?) { Ok(v.clone()) } else { Err(Bad) }
}

pub(super) fn request_id(v: &Value) -> F<Value> {
    let s = text(v)?;
    if s.len() == 32 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) { Ok(v.clone()) } else { Err(Bad) }
}

/// `r[1-9][0-9]*`.
pub(super) fn key(v: &Value) -> F<Value> {
    let b = text(v)?.as_bytes();
    let shape = matches!(b, [b'r', b'1'..=b'9', rest @ ..] if rest.iter().all(u8::is_ascii_digit));
    if shape { Ok(v.clone()) } else { Err(Bad) }
}

pub(super) fn label_of(v: &Value) -> F<String> {
    let t = clean(v)?;
    if !(1..=40).contains(&chars(&t)) || hides(&t, "") {
        return Err(Bad);
    }
    Ok(t)
}

pub(super) fn label(v: &Value) -> F<Value> {
    label_of(v).map(Value::Str)
}

pub(super) fn type_name(v: &Value) -> F<Value> {
    let t = clean(v)?;
    if !(1..=80).contains(&chars(&t)) || hides(&t, "") {
        return Err(Bad);
    }
    Ok(Value::Str(t))
}

pub(super) fn cell_value(v: &Value) -> F<Value> {
    let t = nfc(text(v)?);
    if chars(&t) > 200 || hides(&t, "") {
        return Err(Bad);
    }
    Ok(Value::Str(t))
}

/// 틀 칸 값(cell): 글, 숫자, 체크, 글 목록(여러 개 고르기). 종류가 칸에 맞는지는 API 의 틀 검사가 본다.
pub(super) fn prop_value(v: &Value) -> F<Value> {
    match v {
        Value::Str(_) => cell_value(v),
        Value::Bool(_) | Value::Int(_) | Value::Float(_) => Ok(v.clone()),
        Value::List(l) if l.len() <= 50 => l.iter().map(cell_value).collect::<F<Vec<Value>>>().map(Value::List),
        _ => Err(Bad),
    }
}

/// 새 틀 항목의 칸 값들(tnew): 칸 이름마다 값 하나.
pub(super) fn new_props(v: &Value) -> F<Value> {
    let Value::Dict(d) = v else { return Err(Bad) };
    if d.len() > 50 {
        return Err(Bad);
    }
    d.iter().map(|(k, x)| Ok((label_of(&Value::str(k))?, prop_value(x)?))).collect::<F<_>>().map(Value::Dict)
}

pub(super) fn flag(v: &Value) -> F<Value> {
    if matches!(v, Value::Bool(_)) { Ok(v.clone()) } else { Err(Bad) }
}

pub(super) fn list(v: &Value) -> F<&[Value]> {
    match v {
        Value::List(x) => Ok(x),
        _ => Err(Bad),
    }
}

pub(super) fn tags(v: &Value) -> F<Value> {
    let x = list(v)?;
    if !(1..=10).contains(&x.len()) {
        return Err(Bad);
    }
    let out = x.iter().map(label_of).collect::<F<Vec<String>>>()?;
    let unique: std::collections::HashSet<&String> = out.iter().collect();
    if unique.len() != out.len() {
        return Err(Bad);
    }
    Ok(Value::List(out.into_iter().map(Value::Str).collect()))
}

/// 영역은 프로젝트 행이라 이름 규칙이 title 과 같다.
pub(super) fn area_list(v: &Value) -> F<Value> {
    let x = list(v)?;
    if !(1..=10).contains(&x.len()) || x.iter().any(|t| !matches!(t, Value::Str(_))) {
        return Err(Bad);
    }
    x.iter().map(title).collect::<F<Vec<Value>>>().map(Value::List)
}

/// 태그 관리 칸. 정리할 때는 한 번에 수백 개를 고른다.
pub(super) fn tag_names(v: &Value) -> F<Value> {
    let x = list(v)?;
    if x.len() > TAG_PICKS {
        return Err(Bad);
    }
    let mut seen = indexmap::IndexSet::new();
    for t in x {
        seen.insert(label_of(t)?);
    }
    Ok(Value::List(seen.into_iter().map(Value::Str).collect()))
}

pub(super) fn one_of(v: &Value, names: &[&str]) -> F<Value> {
    if names.iter().any(|n| is(v, n)) { Ok(v.clone()) } else { Err(Bad) }
}

/// 고치기의 태그 칸. 빈 목록은 태그를 모두 뗀다.
pub(super) fn tag_list(v: &Value) -> F<Value> {
    if list(v)?.is_empty() { Ok(v.clone()) } else { tags(v) }
}

/// 본문과 요약. 비우면 지운다. 줄바꿈과 탭은 된다.
pub(super) fn long_text(v: &Value, most: usize) -> F<Value> {
    long_checked(clean(v)?, most)
}

fn long_checked(t: String, most: usize) -> F<Value> {
    if chars(&t) > most || hides(&t, "\n\t") {
        return Err(Bad);
    }
    Ok(Value::Str(t))
}

/// 항목 본문(노트, 할 일, 일정 메모). `long_text` 와 같되 맨 앞의 빈 줄은 줄 수만큼 남긴다(빈 줄로 띄운 첫머리를 저장에서 잃지 않게).
/// 공백뿐인 본문은 빈 본문이고, 첫 글 줄 앞의 공백과 끝 공백은 지금처럼 뗀다.
pub(super) fn body_text(v: &Value, most: usize) -> F<Value> {
    let all = nfc(text(v)?);
    let t = py::strip(&all);
    let lead = &all[..all.len() - all.trim_start_matches(py::is_space).len()];
    let blank = if t.is_empty() { 0 } else { lead.matches('\n').count() };
    long_checked(format!("{}{t}", "\n".repeat(blank)), most)
}

pub(super) fn said(v: &Value) -> F<Value> {
    let t = clean(v)?;
    if !(1..=1000).contains(&chars(&t)) || hides(&t, "") {
        return Err(Bad);
    }
    Ok(Value::Str(t))
}

/// 작업일지 글. 여러 줄을 받으므로 줄바꿈과 탭은 숨은 글자로 치지 않는다.
pub(super) fn log_text(v: &Value) -> F<Value> {
    log_upto(v, LOG_MAX)
}

/// 노트 남기기의 글은 노트 본문만큼(NOTE_MAX) 받는다. 파일 가져오기가 긴 글을 이 칸으로 보낸다.
pub(super) fn log_upto(v: &Value, most: usize) -> F<Value> {
    let t = clean(v)?;
    if !(1..=most).contains(&chars(&t)) || hides(&t, "\n\t") || !visible(&t) {
        return Err(Bad);
    }
    Ok(Value::Str(t))
}

/// `([01][0-9]|2[0-3]):[0-5][0-9]`.
pub(super) fn clock(v: &Value) -> F<Value> {
    let shape = matches!(
        text(v)?.as_bytes(),
        [b'0' | b'1', b'0'..=b'9', b':', b'0'..=b'5', b'0'..=b'9'] | [b'2', b'0'..=b'3', b':', b'0'..=b'5', b'0'..=b'9']
    );
    if shape { Ok(v.clone()) } else { Err(Bad) }
}

/// 반복 칸의 글(「매주 월·수」). 뜻은 날짜를 아는 쪽(event_fits, item_fits)이 `repeat::parse` 로 읽는다.
pub(super) fn repeat_text(v: &Value) -> F<Value> {
    let t = clean(v)?;
    if chars(&t) > repeat::TEXT_MAX || hides(&t, "") {
        return Err(Bad);
    }
    Ok(Value::Str(t))
}

pub(super) fn days(v: &Value) -> F<Value> {
    let x = list(v)?;
    let mut out = x.iter().map(|n| small(n).filter(|n| (1..=7).contains(n)).ok_or(Bad)).collect::<F<Vec<i128>>>()?;
    out.sort();
    if out.is_empty() || out.windows(2).any(|w| w[0] == w[1]) {
        return Err(Bad);
    }
    Ok(Value::List(out.into_iter().map(Value::int).collect()))
}

pub(super) const SPOTS_MAX: usize = 2000;

/// `open|notes|done|own|k[0-9]{1,18}|c[0-9]{1,18}`. k 는 하위 프로젝트의 구역이고 c 는 카드다.
pub(super) fn spot_key(k: &str) -> bool {
    matches!(k, "open" | "notes" | "done" | "own")
        || k.strip_prefix(['k', 'c']).is_some_and(|n| (1..=18).contains(&n.len()) && n.bytes().all(|b| b.is_ascii_digit()))
}

/// 지울 자리의 열쇠들.
pub(super) fn spot_keys(v: &Value) -> F<Value> {
    let keys = list(v)?;
    if keys.len() > SPOTS_MAX || !keys.iter().all(|k| matches!(k, Value::Str(k) if spot_key(k))) {
        return Err(Bad);
    }
    Ok(v.clone())
}

pub(super) fn spots(v: &Value) -> F<Value> {
    let Value::Dict(d) = v else { return Err(Bad) };
    if d.len() > SPOTS_MAX {
        return Err(Bad);
    }
    for (k, spot) in d {
        let [x, y] = list(spot)? else { return Err(Bad) };
        if !spot_key(k) || !int_in(x, 0, 100000) || !int_in(y, 0, 100000) {
            return Err(Bad);
        }
    }
    Ok(v.clone())
}

/// 일정의 시간대 이름(`Area/City`). 실제로 있는 이름인지는 API 가 본다.
pub(super) fn zone_name(v: &Value) -> F<Value> {
    if crate::zone::shaped(text(v)?) { Ok(v.clone()) } else { Err(Bad) }
}

/// 사람의 소속 고르기 칸: 고르기 칸이 보내는 글자 번호를 받는다. 빈 글자나 null 은 소속 없음이다.
pub(super) fn org(v: &Value) -> F<Value> {
    match v {
        Value::Null => Ok(Value::Null),
        Value::Str(s) if s.is_empty() => Ok(Value::Null),
        Value::Str(s) if !s.is_empty() && s.len() <= 18 && s.bytes().all(|b| b.is_ascii_digit()) => {
            item_id(&Value::Int(s.parse().map_err(|_| Bad)?))
        }
        _ => item_id(v),
    }
}

/// 프로젝트의 「저장소」 칸: 쉼표나 빈칸으로 나눈 owner/name 들. 빈 글은 칸을 뺀다. 소문자 맞추기와 겹친 것 빼기는 서버가 한다.
pub(super) fn repos(v: &Value) -> F<Value> {
    let Value::Str(s) = v else { return Err(Bad) };
    let part = |p: &str| !p.is_empty() && p.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b));
    let list: Vec<&str> = s.split(|c: char| c == ',' || c.is_whitespace()).filter(|r| !r.is_empty()).collect();
    if s.len() > 500 || !list.iter().all(|r| r.split_once('/').is_some_and(|(o, n)| part(o) && part(n))) {
        return Err(Bad);
    }
    Ok(if list.is_empty() { Value::Null } else { Value::List(list.into_iter().map(Value::str).collect()) })
}

pub(super) fn nullable(v: &Value, check: fn(&Value) -> F<Value>) -> F<Value> {
    if matches!(v, Value::Null) { Ok(Value::Null) } else { check(v) }
}

/// `FIELDS[k](v)`.
pub(super) fn field(k: &str, v: &Value) -> F<Value> {
    match k {
        "id" | "from" | "to" | "link" | "parent" | "op_id" | "before" | "set_id" => item_id(v),
        "version" => version(v),
        "request_id" => request_id(v),
        "title" | "pname" => title(v),
        "mention" => mention(v),
        "day" | "due" | "end_day" => day(v),
        "project_id" => nullable(v, item_id),
        "org" => org(v),
        "repos" => repos(v),
        "key" => key(v),
        "label" | "name" | "new_name" | "status" | "target" => label(v),
        "done" | "contents" | "apply" | "on" => flag(v),
        "act" => one_of(v, &["add", "set", "pause", "resume", "remove"]),
        "days" => days(v),
        "type" | "project" => type_name(v),
        "value" => cell_value(v),
        "tags" => tags(v),
        "areas" | "with" => area_list(v),
        "text" => said(v),
        "log" => log_text(v),
        "starts_at" | "ends_at" => clock(v),
        "subkind" => one_of(v, &SUBKINDS),
        "wkind" => one_of(v, &WORK_KINDS),
        "summary" | "memo" => long_text(v, SUMMARY_MAX),
        "body" => body_text(v, LOG_MAX),
        "tag_list" => tag_list(v),
        "spots" => spots(v),
        "drop" => spot_keys(v),
        "starts" | "ends" => nullable(v, clock),
        "repeat" => nullable(v, repeat_text),
        "tz" => nullable(v, zone_name),
        "inside" => {
            if int_in(v, 0, VERSION_TOP) {
                Ok(v.clone())
            } else {
                Err(Bad)
            }
        }
        "tag_op" => one_of(v, &["rename", "merge", "delete", "add"]),
        "names" | "scope" | "keys" => tag_names(v),
        _ => Err(Bad),
    }
}
