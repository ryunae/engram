//! 노트 본문에 끼운 틀 항목 표(`> [!type] 틀 이름`). 본문에는 틀 이름과 고른 것만 남고 줄은 틀 항목이 정본이다.
//! mdhtml 이 낸 자리(`div.bx.bx-type`)를 항목 화면이 여기서 표로 바꾼다. 칸은 틀 항목 표와 같은 길(edit.js 의 tcell, /edit 의 cell)로 고친다.
//! 고르는 줄: `찾기: 말`, `정렬: 칸 이름`(뒤에 ` 내림` 을 붙이면 거꾸로), `칸: 이름, 이름`(보일 칸), `줄: 수`(1~50, 기본 10),
//! `보기: 표|보드|카드|달력`(기본 표), 보드면 `묶음: 고르기 칸`, 달력이면 `날짜: 날짜 칸`(`항목 날짜` 도 된다). 보기는 틀 항목 표(type_table)와 같은 코드가 그린다.

use engram_core::json::Value;

use super::type_table::{
    Addr, Look, TITLE, add_row, control, default_view, href, order, shown, view_board, view_cal, view_cards, view_word,
};
use super::{PAGE_ROWS, SAID};
use crate::date::Date;
use crate::v::{R, at, e, get, items, s_of, str_of};

/// 자리의 여는 태그 끝. 본문 글은 따옴표가 `&quot;` 로 나가므로 이 글은 mdhtml 의 `type_slot` 만 낸다(앞에 `data-l` 이 붙을 수 있다).
const OPEN: &str = "class=\"bx bx-type\">";
const NAME: &str = "<p class=\"co-t\">";
/// 한 화면에서 표로 바꾸는 자리 수. 자리마다 틀 항목을 읽는다(같은 틀은 한 번).
// ponytail: 넘는 자리는 이름만 보인다. 노트 하나에 표가 이보다 많이 필요해지면 읽기를 한꺼번에 하게 바꾼다
const SLOTS_MAX: usize = 8;
const ROWS: usize = 10;
const ROWS_MAX: usize = 50;
/// 「줄:」 에 잘린 줄까지 화면에 (숨겨서) 보내는 꼭대기. 머리 칸 정렬(edit.js 의 tsort)이 이 줄들을 같이 잰다.
const SORT_ROWS: usize = 200;

#[derive(Debug, Default, PartialEq)]
struct Slot {
    name: String,
    q: String,
    sort: String,
    desc: bool,
    cols: Vec<String>,
    rows: usize,
    /// 틀 항목 표의 주소 말(`""` 표, `board`, `cards`, `cal`).
    view: &'static str,
    by: String,
    date: String,
}

/// `v::e` 를 되돌린다. 자리 안의 글은 `e` 로만 나온다.
fn plain(s: &str) -> String {
    s.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&#x27;", "'").replace("&amp;", "&")
}

/// 자리 안쪽(`<p class="co-t">이름</p><p>줄</p>...`)을 읽는다. 그 꼴이 아니면(제목 없는 `[!type]` 상자) `None`.
fn slot(inner: &str) -> Option<Slot> {
    let (name, mut rest) = inner.strip_prefix(NAME)?.split_once("</p>")?;
    let mut s = Slot { name: plain(name), rows: ROWS, ..Slot::default() };
    while let Some((line, after)) = rest.strip_prefix("<p>").and_then(|r| r.split_once("</p>")) {
        rest = after;
        let line = plain(line);
        let Some((key, val)) = line.split_once(':') else { continue };
        let val = val.trim();
        match key.trim() {
            "찾기" => s.q = val.to_owned(),
            "정렬" => {
                let up = val.strip_suffix("내림").map(str::trim_end);
                s.desc = up.is_some();
                s.sort = up.unwrap_or(val).to_owned();
            }
            "칸" => s.cols = val.split(',').map(|c| c.trim().to_owned()).filter(|c| !c.is_empty()).collect(),
            "보기" => {
                s.view = match val {
                    "보드" => "board",
                    "카드" => "cards",
                    "달력" => "cal",
                    _ => "",
                }
            }
            "묶음" => s.by = val.to_owned(),
            "날짜" => s.date = val.to_owned(),
            "줄" => s.rows = val.parse::<usize>().map_or(ROWS, |n| n.clamp(1, ROWS_MAX)),
            _ => {}
        }
    }
    (rest.is_empty() && !s.name.is_empty()).then_some(s)
}

fn label(d: &Value) -> &str {
    match (get(d, "label"), get(d, "name")) {
        (Ok(Value::Str(l)), _) if !l.is_empty() => l,
        (_, Ok(Value::Str(n))) => n,
        _ => "",
    }
}

/// 자리 하나의 안쪽. `data` 는 `GET /type/items`(없는 틀이면 `Null`).
fn embed(data: &Value, s: &Slot, today: Date) -> R<String> {
    if matches!(data, Value::Null) {
        return Ok(format!(r#"{NAME}{}</p><p class="m">이 이름의 틀을 찾지 못했어요.</p>"#, e(&s.name)));
    }
    let name = s_of(at(at(data, "type")?, "name")?)?;
    let all = items(at(at(data, "type")?, "props")?)?;
    // 칸은 이름이나 보이는 이름으로 고른다
    let named = |want: &str| all.iter().find(|d| label(d) == want || get(d, "name").is_ok_and(|n| str_of(n) == want));
    let mut defs: Vec<&Value> = if s.cols.is_empty() { all.iter().collect() } else { s.cols.iter().filter_map(|c| named(c)).collect() };
    // 같은 칸을 두 번 적어도(이름과 보이는 이름으로 한 번씩 포함) 한 번만 보인다
    let mut seen: Vec<*const Value> = Vec::new();
    defs.retain(|d| {
        !seen.contains(&std::ptr::from_ref(*d)) && {
            seen.push(std::ptr::from_ref(*d));
            true
        }
    });
    let sort = match s.sort.as_str() {
        "" => "",
        "제목" => TITLE,
        want => named(want).and_then(|d| s_of(at(d, "name").ok()?).ok()).unwrap_or(""),
    };
    let cell = |it: &Value, key: &str| -> String {
        if key == TITLE {
            return str_of(at(it, "title").unwrap_or(&Value::Null));
        }
        match get(it, "props") {
            Ok(Value::Dict(p)) => shown(p.get(key)),
            _ => String::new(),
        }
    };
    let keys: Vec<&str> = all.iter().filter_map(|d| s_of(at(d, "name").ok()?).ok()).collect();
    let needle = s.q.to_lowercase();
    let mut list: Vec<&Value> = items(at(data, "items")?)?
        .iter()
        .filter(|it| {
            needle.is_empty() || std::iter::once(TITLE).chain(keys.iter().copied()).any(|k| cell(it, k).to_lowercase().contains(&needle))
        })
        .collect();
    if !sort.is_empty() {
        // 제목으로 잴 때는 이름이 「제목」인 숫자 칸이 있어도 글자 차례다
        let number = sort != TITLE && named(&s.sort).is_some_and(|d| get(d, "format").is_ok_and(|f| str_of(f) == "number"));
        list.sort_by(|a, b| order(&cell(a, sort), &cell(b, sort), number, s.desc));
    }
    // 묶는 칸·날짜 칸도 이름이나 보이는 이름으로 적는다. 없거나 틀리면 그 보기의 첫 칸이다
    // 형식이 안 맞는 칸(보드에 숫자 칸, 달력에 글 칸)은 버린다. 전체 보기 링크에도 싣지 않는다
    let is = |d: &Value, f: &str| get(d, "format").is_ok_and(|x| str_of(x) == f);
    let key = |want: &str, f: &str| named(want).filter(|d| is(d, f)).and_then(|d| s_of(at(d, "name").ok()?).ok()).unwrap_or("");
    let by = match s.view {
        "board" => key(&s.by, "select"),
        "cal" if s.date == "항목 날짜" => TITLE,
        "cal" => key(&s.date, "date"),
        _ => "",
    };
    // 틀 항목 표(/types/items)의 주소와 같다
    let here = Addr { name, view: s.view, by, month: "", q: &s.q, sort, desc: s.desc && !sort.is_empty(), n: PAGE_ROWS, embed: true };
    // 전체 보기는 본문에 적은 보기 그대로 연다(틀의 기본 보기가 표가 아니면 표를 `table` 로 적는다)
    let full = e(&href(Addr { embed: false, view: view_word(s.view, default_view(data).0), ..here }));
    let head = format!(r#"{NAME}<a href="{full}">{}</a> <span>{}</span></p>"#, e(name), list.len());
    let refs: Vec<&Value> = all.iter().collect();
    let ths: String =
        std::iter::once("제목").chain(defs.iter().map(|d| label(d))).map(|l| format!(r#"<th scope="col">{}</th>"#, e(l))).collect();
    // 「+ 새 항목」 줄은 표 보기에만 있다. 본문에 적은 칸만 보이므로, 안 보이는 꼭 채울 칸은 그 줄이 따로 묻는다
    let add = if s.view.is_empty() { add_row(at(data, "type")?, &defs, &refs)? } else { String::new() };
    if list.is_empty() {
        let none =
            if needle.is_empty() { "이 틀을 쓰는 항목이 아직 없어요." } else { "찾는 말에 맞는 항목이 없어요." };
        let empty = if add.is_empty() {
            String::new()
        } else {
            format!(
                r#"<section class="tview">{SAID}<div class="scroll"><table class="ttable"><thead><tr>{ths}</tr></thead>{add}</table></div></section>"#
            )
        };
        return Ok(format!(r#"{head}<p class="m">{none}</p>{empty}"#));
    }
    let mut body = String::new();
    // 머리 칸을 누르면 edit.js(tsort)가 화면에서만 다시 놓는다. 잘린 줄도 같이 재야 맞으니 숨겨서(hidden) 보낸다
    // ponytail: 줄이 SORT_ROWS 를 넘으면 숨긴 줄을 안 보내고, 머리 칸은 그 칸으로 정렬한 표 전체로 간다. 큰 틀도 노트 안에서 재려면 정렬을 서버에 묻게 바꾼다
    let sent = if s.view.is_empty() && list.len() <= SORT_ROWS { list.len() } else { s.rows };
    for (i, it) in list.iter().take(sent).enumerate() {
        let (title, id) = (str_of(at(it, "title")?), str_of(at(it, "id")?));
        let mut tds = format!(r#"<td data-th="제목"><a href="/item/{id}">{}</a></td>"#, e(&title));
        for d in &defs {
            let now = match get(it, "props") {
                Ok(Value::Dict(p)) => p.get(s_of(at(d, "name")?)?),
                _ => None,
            };
            // 노트 본문 폼 안이라 칸에 name 을 주지 않는다(폼의 title, day 같은 칸과 섞인다). edit.js 가 data-n 을 읽는다
            let input = control(d, now, &format!("{title} {}", label(d)))?.replacen(" name=\"", " data-n=\"", 1);
            tds += &format!(r#"<td data-th="{}">{input}</td>"#, e(label(d)));
        }
        let cut = if i < s.rows { "" } else { " hidden" };
        body += &format!(r#"<tr{cut} data-id="{id}" data-version="{}">{tds}</tr>"#, str_of(at(it, "version")?));
    }
    // 고르기 칸이 없는 틀의 보드는 안내문만 나온다. 그 아래에는 「N개 가운데 M개」 를 붙이지 않는다
    let no_board = s.view == "board" && !all.iter().any(|d| is(d, "select"));
    let more = if list.len() > s.rows && !no_board {
        format!(r#"<p class="m">{}개 가운데 {}개예요. <a href="{full}">표 전체 보기</a></p>"#, list.len(), s.rows)
    } else {
        String::new()
    };
    let part = &list[..list.len().min(s.rows)];
    let drawn = match s.view {
        "board" => view_board(part, &refs, &defs, here)?,
        "cards" => view_cards(part, &defs)?,
        // 달력은 이번 달의 항목을 다 놓는다
        "cal" => {
            let cal = view_cal(&list, &refs, &Look { view: "cal", by, month: None, today }, here)?;
            return Ok(format!(r#"{head}<section class="tview">{cal}</section>"#));
        }
        _ => String::new(),
    };
    if !drawn.is_empty() {
        return Ok(format!(r#"{head}<section class="tview">{SAID}{drawn}</section>{more}"#));
    }
    Ok(format!(
        r#"{head}<section class="tview">{SAID}<div class="scroll"><table class="ttable"><thead><tr>{ths}</tr></thead><tbody>{body}</tbody>{add}</table></div></section>{more}"#
    ))
}

/// 그린 본문의 틀 표 자리를 표로 바꾼다. `read` 는 틀 이름으로 `GET /type/items` 를 읽는다(없는 틀이면 `Null`).
pub fn fill_type_slots(html: &str, today: Date, mut read: impl FnMut(&str) -> R<Value>) -> R<String> {
    let (mut out, mut rest, mut filled) = (String::with_capacity(html.len()), html, 0);
    let mut got: Vec<(String, Value)> = Vec::new();
    while let Some(at) = rest.find(OPEN) {
        let (before, after) = rest.split_at(at + OPEN.len());
        out += before;
        let Some(end) = after.find("</div>") else {
            rest = after;
            break;
        };
        let inner = &after[..end];
        rest = &after[end..];
        match slot(inner).filter(|_| filled < SLOTS_MAX) {
            Some(s) => {
                filled += 1;
                if !got.iter().any(|(n, _)| *n == s.name) {
                    got.push((s.name.clone(), read(&s.name)?));
                }
                let data = &got.iter().find(|(n, _)| *n == s.name).expect("방금 넣었다").1;
                out += &embed(data, &s, today)?;
            }
            None => out += inner,
        }
    }
    Ok(out + rest)
}

#[cfg(test)]
mod tests {
    use engram_core::json;

    use super::*;
    use crate::mdhtml;

    fn data() -> Value {
        json::loads(
            r#"{"type": {"name": "독서", "kind": "note", "version": 1, "props": [
                 {"name": "state", "label": "상태", "format": "select", "options": ["읽는 중", "다 읽음"]},
                 {"name": "쪽", "format": "number"}, {"name": "책", "format": "ref"}]},
               "total": 3, "items": [
                 {"id": 3, "title": "가 <책>", "version": 2, "props": {"state": "다 읽음", "쪽": 90}},
                 {"id": 2, "title": "나", "version": 1, "props": {"state": "읽는 중", "쪽": 1200, "책": 7}},
                 {"id": 1, "title": "다", "version": 5, "props": {}}]}"#,
        )
        .unwrap()
    }

    fn ids(html: &str) -> Vec<&str> {
        html.split(r#"<tr data-id=""#).skip(1).map(|s| s.split('"').next().unwrap()).collect()
    }

    fn page(md: &str, live: bool) -> (String, Vec<String>) {
        let drawn = if live { mdhtml::render_live(md, None) } else { mdhtml::render(md, None, false, false, "") };
        let mut asked = Vec::new();
        let out = fill_type_slots(&drawn, Date::new(2026, 12, 15).unwrap(), |name| {
            asked.push(name.to_owned());
            Ok(if name == "독서" { data() } else { Value::Null })
        })
        .unwrap();
        (out, asked)
    }

    #[test]
    fn slot_in_a_note_becomes_the_type_table() {
        for live in [false, true] {
            let (out, asked) = page("앞 글\n\n> [!type] 독서\n\n뒷 글", live);
            assert_eq!(asked, ["독서"]);
            assert_eq!(ids(&out), ["3", "2", "1"], "{out}");
            assert!(
                out.contains(r#"<a href="/types/items?type=%EB%8F%85%EC%84%9C">독서</a> <span>3</span></p><section class="tview">"#),
                "{out}"
            );
            assert!(out.contains(r#"<td data-th="제목"><a href="/item/3">가 &lt;책&gt;</a></td>"#), "{out}");
            // 칸은 name 없이 data-n 으로 나간다(노트 본문 폼의 칸과 섞이지 않게)
            assert!(out.contains(r#"<select data-n="state" data-f="select""#) && !out.contains(" name=\""), "{out}");
            assert!(
                out.contains("앞 글") && out.contains("뒷 글") && out.matches("<div").count() == out.matches("</div>").count(),
                "{out}"
            );
            assert_eq!(out.contains(r#"<div data-l="2" class="bx bx-type">"#), live, "고치는 본문은 자리에 원문 줄이 남는다: {out}");
        }
    }

    #[test]
    fn options_filter_sort_pick_columns_and_cut_rows() {
        let (out, _) = page("> [!type] 독서\n> 정렬: 쪽 내림\n> 칸: 쪽\n> 줄: 2", false);
        assert_eq!(ids(&out), ["2", "3"], "{out}");
        assert!(out.contains(r#"<th scope="col">제목</th><th scope="col">쪽</th></tr>"#), "{out}");
        assert!(
            out.contains(
                r#"3개 가운데 2개예요. <a href="/types/items?type=%EB%8F%85%EC%84%9C&amp;sort=%EC%AA%BD&amp;desc=1">표 전체 보기</a>"#
            ),
            "{out}"
        );
        // 보이는 이름으로도 고르고, 찾기는 숨긴 칸의 값도 본다
        let (out, _) = page("> [!type] 독서\n> 찾기: 읽는 중\n> 칸: 쪽\n> 정렬: 상태", false);
        assert_eq!(ids(&out), ["2"], "{out}");
        assert_eq!(ids(&page("> [!type] 독서\n> 정렬: 제목 내림", false).0), ["1", "2", "3"]);
        assert!(page("> [!type] 독서\n> 찾기: 없는 말", false).0.contains("찾는 말에 맞는 항목이 없어요."));
        // 같은 칸을 두 번 적으면(이름, 보이는 이름) 한 번만 나온다
        let (out, _) = page("> [!type] 독서\n> 칸: 쪽, 상태, state, 쪽", false);
        assert!(out.contains(r#"<th scope="col">제목</th><th scope="col">쪽</th><th scope="col">상태</th></tr>"#), "{out}");
        // 이름이 「제목」인 숫자 칸이 있어도 「정렬: 제목」은 항목 제목을 글자 차례로 잰다
        let d = json::loads(
            r#"{"type": {"name": "독서", "kind": "note", "version": 1, "props": [{"name": "제목", "format": "number"}]},
               "total": 2, "items": [{"id": 1, "title": "10", "version": 1, "props": {}}, {"id": 2, "title": "9", "version": 1, "props": {}}]}"#,
        )
        .unwrap();
        let s = Slot { name: "독서".to_owned(), sort: "제목".to_owned(), rows: ROWS, ..Slot::default() };
        assert_eq!(ids(&embed(&d, &s, Date::new(2026, 12, 15).unwrap()).unwrap()), ["1", "2"]);
        // 모르는 줄과 없는 칸 이름은 넘어간다
        assert_eq!(ids(&page("> [!type] 독서\n> 아무 말\n> 정렬: 없는 칸\n> 줄: 많이", false).0), ["3", "2", "1"]);
    }

    /// 머리 칸 정렬(edit.js 의 tsort)이 같이 재게 「줄:」 에 잘린 줄은 숨겨서 보낸다. 줄이 SORT_ROWS 를 넘거나 표가 아닌 보기면 보이는 줄만 보낸다.
    #[test]
    fn cut_rows_come_hidden_for_sorting() {
        let (out, _) = page("> [!type] 독서\n> 정렬: 쪽 내림\n> 줄: 2", false);
        assert_eq!(out.matches("<tr hidden data-id=").collect::<Vec<_>>(), ["<tr hidden data-id="], "{out}");
        assert!(out.contains(r#"<tr hidden data-id="1" data-version="5">"#), "{out}");
        assert!(!page("> [!type] 독서\n> 보기: 카드\n> 줄: 2", false).0.contains("hidden data-id"));
        let many: Vec<String> =
            (1..=SORT_ROWS + 1).map(|i| format!(r#"{{"id": {i}, "title": "책 {i}", "version": 1, "props": {{}}}}"#)).collect();
        let d = json::loads(&format!(
            r#"{{"type": {{"name": "독서", "kind": "note", "version": 1, "props": []}}, "total": {}, "items": [{}]}}"#,
            many.len(),
            many.join(",")
        ))
        .unwrap();
        let s = Slot { name: "독서".to_owned(), rows: ROWS, ..Slot::default() };
        let out = embed(&d, &s, Date::new(2026, 12, 15).unwrap()).unwrap();
        assert_eq!((ids(&out).len(), out.contains("hidden data-id")), (ROWS, false));
    }

    /// `보기:` 줄로 같은 줄들을 보드·카드·달력으로 본다. 그리는 코드는 틀 항목 표와 같고, 고르는 단추와 달 넘기기는 없다.
    #[test]
    fn view_line_draws_board_cards_calendar() {
        let (out, _) = page("> [!type] 독서\n> 보기: 보드\n> 묶음: 상태", true);
        let lanes: Vec<&str> = out.split(r#"<p class="co-t">"#).skip(2).map(|s| s.split("</p>").next().unwrap()).collect();
        assert_eq!(lanes, ["읽는 중 <span>1</span>", "다 읽음 <span>1</span>", "없음 <span>1</span>"], "{out}");
        assert!(out.contains(r#"<a href="/types/items?type=%EB%8F%85%EC%84%9C&amp;view=board&amp;by=state">독서</a> <span>3</span></p><section class="tview">"#), "{out}");
        // 카드의 고르기도 name 없이 data-n 이다(본문 폼 안)
        assert!(out.contains(r#"<li data-id="2" data-version="1"><strong><a href="/item/2">나</a></strong><span><b>쪽</b> 1200</span><span><b>책</b> 7</span><select data-n="state""#), "{out}");
        assert!(!out.contains(" name=\"") && !out.contains("<table") && !out.contains("tby"), "{out}");
        assert_eq!(out.matches("<div").count(), out.matches("</div>").count(), "{out}");
        // 묶음을 안 적거나 틀리게 적으면 첫 고르기 칸이다
        assert!(page("> [!type] 독서\n> 보기: 보드\n> 묶음: 없는 칸", false).0.contains("읽는 중 <span>1</span>"));

        // 카드: 「칸:」 으로 고른 칸만, 「줄:」 만큼
        let (out, _) = page("> [!type] 독서\n> 보기: 카드\n> 칸: 쪽\n> 줄: 2", false);
        assert!(
            out.contains(r#"tcards"><ul><li><strong><a href="/item/3">가 &lt;책&gt;</a></strong><span><b>쪽</b> 90</span></li><li>"#),
            "{out}"
        );
        assert!(!out.contains("/item/1\"") && out.contains("3개 가운데 2개예요.") && out.contains("view=cards"), "{out}");

        // 달력: 이번 달. 달 넘기기와 날짜 칸 고르기는 없고 이름을 누르면 전체 화면의 달력으로 간다
        let d = json::loads(
            r#"{"type": {"name": "독서", "kind": "note", "version": 1, "props": [{"name": "읽은 날", "format": "date"}]},
               "total": 2, "items": [{"id": 1, "title": "가", "version": 1, "day": "2026-12-24", "props": {"읽은 날": "2026-12-03"}},
                                     {"id": 2, "title": "나", "version": 1, "day": null, "props": {}}]}"#,
        )
        .unwrap();
        let today = Date::new(2026, 12, 15).unwrap();
        let cal = |date: &str| {
            embed(&d, &Slot { name: "독서".to_owned(), rows: ROWS, view: "cal", date: date.to_owned(), ..Slot::default() }, today).unwrap()
        };
        let out = cal("");
        assert!(out.contains(r#"<h2 class="cm">2026년 12월</h2></div>"#) && !out.contains("class=\"cb") && !out.contains("tby"), "{out}");
        assert!(out.contains(r#"<span class="tdn">3<i> 목</i></span><a class="tev" href="/item/1">가</a>"#), "{out}");
        assert!(out.contains("이 달에 1개. 날짜가 없는 항목 1개는") && out.contains(r#"view=cal">독서</a>"#), "{out}");
        assert!(cal("읽은 날").contains("view=cal&amp;by=%EC%9D%BD%EC%9D%80+%EB%82%A0"));
        assert_eq!(out.matches(r#"<div class="tday"#).count(), 42);
        assert!(cal("항목 날짜").contains(r#"<span class="tdn">24<i> 목</i></span><a class="tev" href="/item/1">가</a>"#));
        // 형식이 안 맞는 칸은 전체 보기 링크의 by 에 싣지 않는다(보드는 첫 고르기 칸, 달력은 첫 날짜 칸으로 그린다)
        let (out, _) = page("> [!type] 독서\n> 보기: 보드\n> 묶음: 쪽", false);
        assert!(out.contains(r#"view=board">독서</a>"#) && !out.contains("by=") && out.contains("읽는 중 <span>1</span>"), "{out}");
        let odd = Slot { name: "독서".to_owned(), rows: ROWS, view: "cal", date: "제목 아님".to_owned(), ..Slot::default() };
        assert!(!embed(&d, &odd, today).unwrap().contains("by="));
        let (out, _) = page("> [!type] 독서\n> 보기: 달력\n> 날짜: 상태", false);
        assert!(out.contains(r#"view=cal">독서</a>"#) && !out.contains("by="), "{out}");
        // 고르기 칸이 없는 틀의 보드는 안내문만 나오고 「N개 가운데 M개」 줄이 붙지 않는다
        let out = embed(&d, &Slot { name: "독서".to_owned(), rows: 1, view: "board", ..Slot::default() }, today).unwrap();
        assert!(out.contains("고르기 칸이 없어요") && !out.contains("가운데") && out.ends_with("</section>"), "{out}");
        let out = embed(&d, &Slot { name: "독서".to_owned(), rows: 1, view: "cards", ..Slot::default() }, today).unwrap();
        assert!(out.contains("2개 가운데 1개예요."), "{out}");
        // 모르는 보기는 표
        assert!(page("> [!type] 독서\n> 보기: 지도", false).0.contains("<table"));
    }

    /// 노트 안 표에도 「+ 새 항목」 줄이 있다. 본문에 적은 칸만 보이므로 안 보이는 꼭 채울 칸은 제목 칸 안에서 묻는다.
    #[test]
    fn add_row_asks_hidden_required_columns() {
        let (out, _) = page("> [!type] 독서\n> 칸: 쪽", true);
        assert!(
            out.contains(r#"</tbody><tfoot><tr class="tnew" data-type="독서" data-kind="note">"#) && !out.contains(" name=\""),
            "{out}"
        );
        assert!(out.contains(r#"<td data-th="쪽"><input inputmode="decimal" data-n="쪽""#) && !out.contains("<label>"), "{out}");
        assert_eq!(ids(&out), ["3", "2", "1"]);
        for view in ["보드", "카드", "달력"] {
            assert!(!page(&format!("> [!type] 독서\n> 보기: {view}"), false).0.contains("tnew"), "{view}");
        }
        let d = json::loads(
            r#"{"type": {"name": "독서", "kind": "note", "version": 1, "props": [
                 {"name": "state", "label": "상태", "format": "select", "options": ["읽는 중"], "required": true},
                 {"name": "쪽", "format": "number", "required": true}, {"name": "책", "format": "ref", "required": true}]},
               "total": 0, "items": []}"#,
        )
        .unwrap();
        let s = Slot { name: "독서".to_owned(), cols: vec!["쪽".to_owned()], rows: ROWS, ..Slot::default() };
        let out = embed(&d, &s, Date::new(2026, 12, 15).unwrap()).unwrap();
        // 빈 표에도 줄이 있고, 안 보이는 꼭 채울 칸(상태)만 따로 묻는다. 보이는 칸(쪽)과 입력이 없는 연결 칸(책)은 묻지 않는다
        assert!(out.contains("아직 없어요.</p><section class=\"tview\">") && out.contains("</thead><tfoot>"), "{out}");
        assert!(out.contains(r#"<label>상태 <select data-n="state""#) && out.matches("<label>").count() == 1, "{out}");
    }

    #[test]
    fn unknown_type_and_plain_boxes_stay_text() {
        let (out, asked) = page("> [!type] 없는 <틀>\n\n> [!type]\n> 이름 없는 상자\n\n> [!type] 독서\n\n> [!type] 독서\n> 줄: 1", false);
        assert_eq!(asked, ["없는 <틀>", "독서"], "같은 틀은 한 번만 읽는다");
        assert!(out.contains(r#"<p class="co-t">없는 &lt;틀&gt;</p><p class="m">이 이름의 틀을 찾지 못했어요.</p></div>"#), "{out}");
        assert!(out.contains(r#"<div class="bx bx-type"><p>이름 없는 상자</p></div>"#), "{out}");
        assert_eq!(ids(&out), ["3", "2", "1", "3"], "{out}");
        // 본문에 자리 글을 그대로 적어도 자리가 되지 않는다
        let (out, asked) = page(r#"<div class="bx bx-type"><p class="co-t">독서</p></div>"#, false);
        assert!(asked.is_empty() && !out.contains("<table"), "{out}");
        // 자리가 많으면 앞의 여덟만 표가 된다
        let many = "> [!type] 독서\n> 줄: 1\n\n".repeat(SLOTS_MAX + 1);
        let (out, _) = page(&many, false);
        assert_eq!(out.matches("<table").count(), SLOTS_MAX, "{out}");
        assert!(out.ends_with(r#"<div class="bx bx-type"><p class="co-t">독서</p><p>줄: 1</p></div>"#), "{out}");
    }
}
