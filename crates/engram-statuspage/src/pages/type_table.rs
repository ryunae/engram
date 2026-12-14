//! 틀 항목 표(/types/items?type=이름). 줄은 그 틀을 쓰는 항목, 칸은 틀의 속성이다.
//! 정렬과 거르기는 주소(`sort`, `desc`, `q`)로 하고 서버가 그린다. 칸은 그 자리에서 고친다(edit.js 의 tcell, /edit 의 cell).
//! 주소에 `view` 가 없으면 틀에 정해 둔 기본 보기(`default_view`, 「이 보기를 기본으로」 단추가 정한다)로 연다.
//! 같은 줄들을 주소의 `view` 로 바꿔 본다: 표(기본), 보드(`board`, 고르기 칸으로 묶음), 카드(`cards`), 달력(`cal`, 날짜 칸으로 놓음).

use std::cmp::Ordering;

use engram_core::ROUTINE;
use engram_core::json::Value;
use engram_core::py::urlencode;

use super::calendar::{cal_bounds, month_shift};
use super::{PAGE_ROWS, SAID, icon, page_head_with, plus, weekday_of};
use crate::date::Date;
use crate::edits::MS_TYPE;
use crate::v::{R, at, e, get, items, s_of, str_of};

/// API 가 한 번에 주는 줄 수(`GET /type/items` 의 limit 꼭대기).
pub const TYPE_ROWS_MAX: usize = 1000;

/// 주소의 `sort` 에서 제목 칸을 가리키는 말. 이름이 점 하나인 틀 칸이 있으면 그 칸으로는 정렬하지 못한다(제목으로 잰다).
pub(super) const TITLE: &str = ".";

/// 칸 값을 화면 글로. 여러 개 고르기는 쉼표로 잇고, 빈 값은 빈 글이다.
pub(super) fn shown(v: Option<&Value>) -> String {
    match v {
        None | Some(Value::Null) => String::new(),
        Some(Value::List(l)) => l.iter().map(str_of).collect::<Vec<_>>().join(", "),
        Some(Value::Bool(b)) => if *b { "예" } else { "" }.to_owned(),
        Some(v) => str_of(v),
    }
}

/// 빈 값은 늘 뒤로. 숫자 칸(`number`)만 숫자로 재고 나머지는 글자 차례로 잰다.
/// 값을 보고 쌍마다 숫자인지 정하면 "10" < "1a" < "2" < "10" 처럼 차례가 돌아 `sort_by` 가 패닉한다.
pub(super) fn order(a: &str, b: &str, number: bool, desc: bool) -> Ordering {
    match (a.is_empty(), b.is_empty()) {
        (true, true) => return Ordering::Equal,
        (true, false) => return Ordering::Greater,
        (false, true) => return Ordering::Less,
        _ => {}
    }
    let num = |s: &str| s.parse::<f64>().ok().filter(|n| !n.is_nan());
    let by = match (num(a).filter(|_| number), num(b).filter(|_| number)) {
        (Some(x), Some(y)) => x.total_cmp(&y),
        // 숫자 칸에 숫자 아닌 값이 남아 있으면 숫자 뒤에 글자 차례로 둔다
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => a.to_lowercase().cmp(&b.to_lowercase()),
    };
    if desc { by.reverse() } else { by }
}

/// 보기. 주소의 `view`(없으면 틀의 기본 보기, `table` 이나 모르는 말이면 표), `by`(보드는 묶는 칸, 달력은 날짜 칸. 없거나 틀리면 첫 칸), `month`(달력의 달, 없으면 이번 달).
#[derive(Clone, Copy)]
pub struct Look<'a> {
    pub view: &'a str,
    pub by: &'a str,
    pub month: Option<Date>,
    pub today: Date,
}

const VIEWS: [(&str, &str); 4] = [("", "표"), ("board", "보드"), ("cards", "카드"), ("cal", "달력")];

/// 틀에 정해 둔 기본 보기와 그 묶는 칸·날짜 칸(`GET /type/items` 의 `type.view`). 정한 적 없으면 표(`""`)다.
pub(super) fn default_view(data: &Value) -> (&'static str, &str) {
    let Ok(v) = get(data, "type").and_then(|t| get(t, "view")) else { return ("", "") };
    let word = |k: &str| match get(v, k) {
        Ok(Value::Str(s)) => s.as_str(),
        _ => "",
    };
    (VIEWS.iter().map(|x| x.0).find(|x| *x == word("view")).unwrap_or(""), word("by"))
}

/// 주소에 적는 보기 말. 기본 보기가 표가 아닌 틀에서는 표를 `table` 로 적어야 표로 열린다.
pub(super) fn view_word(view: &'static str, default: &str) -> &'static str {
    if view.is_empty() && !default.is_empty() { "table" } else { view }
}

/// 이 화면의 주소. 빈 값과 기본값은 주소에 적지 않는다.
#[derive(Clone, Copy)]
pub(super) struct Addr<'a> {
    pub name: &'a str,
    pub view: &'a str,
    pub by: &'a str,
    pub month: &'a str,
    pub q: &'a str,
    pub sort: &'a str,
    pub desc: bool,
    pub n: usize,
    /// 노트 본문에 끼운 보기(type_embed). 묶는 칸·날짜 칸·달은 본문에 적은 대로라 고르는 단추와 달 넘기기를 내지 않고, 칸은 `name` 대신 `data-n` 을 쓴다.
    pub embed: bool,
}

pub(super) fn href(a: Addr<'_>) -> String {
    let n = a.n.to_string();
    let mut pairs = vec![("type", a.name)];
    for (k, v) in [("view", a.view), ("by", a.by), ("month", a.month), ("q", a.q), ("sort", a.sort)] {
        if !v.is_empty() {
            pairs.push((k, v));
        }
    }
    if a.desc {
        pairs.push(("desc", "1"));
    }
    if n != PAGE_ROWS.to_string() {
        pairs.push(("n", &n));
    }
    format!("/types/items?{}", urlencode(&pairs))
}

pub(super) fn label_of(d: &Value) -> &str {
    match (get(d, "label"), get(d, "name")) {
        (Ok(Value::Str(l)), _) if !l.is_empty() => l,
        (_, Ok(Value::Str(n))) => n,
        _ => "",
    }
}

fn prop<'a>(it: &'a Value, key: &str) -> Option<&'a Value> {
    match get(it, "props") {
        Ok(Value::Dict(p)) => p.get(key),
        _ => None,
    }
}

/// 묶는 칸·날짜 칸 고르기(둘 이상일 때만 보인다). `cands` 는 (주소에 적는 이름, 보이는 이름)이다.
fn by_chips(what: &str, cands: &[(&str, &str)], on: &str, here: Addr<'_>) -> String {
    if cands.len() < 2 || here.embed {
        return String::new();
    }
    let chips: String = cands
        .iter()
        .map(|(k, l)| {
            format!(r#"<a class="chip{}" href="{}">{}</a>"#, if *k == on { " on" } else { "" }, e(&href(Addr { by: k, ..here })), e(l))
        })
        .collect();
    format!(r#"<p class="chips tby"><span class="m">{what}</span>{chips}</p>"#)
}

/// 카드 안쪽: 제목 링크와, `skip` 칸을 뺀 값 있는 칸들(`이름 값`).
fn card(it: &Value, defs: &[&Value], skip: &str) -> R<String> {
    let mut out = format!(r#"<strong><a href="/item/{}">{}</a></strong>"#, str_of(at(it, "id")?), e(&str_of(at(it, "title")?)));
    for d in defs {
        let key = s_of(at(d, "name")?)?;
        let v = shown(prop(it, key));
        if key != skip && !v.is_empty() {
            out += &format!("<span><b>{}</b> {}</span>", e(label_of(d)), e(&v));
        }
    }
    Ok(out)
}

/// 보드. 고르기 칸 하나의 값마다 줄기 하나다. 줄기 차례는 틀에 적힌 선택지, 그다음 선택지에 없는 값, 끝에 「없음」.
/// 카드의 고르기를 바꾸면 그 줄기로 옮겨 간다(표의 칸 고치기와 같은 길, 저장되면 화면을 다시 읽는다).
/// 마우스로는 카드를 끌어 줄기에 놓고, 키보드로는 카드 안에서 Alt+Shift+좌우로 옮긴다(edit.js 의 tmove, 같은 길).
/// `all` 은 틀의 칸 전부(묶는 칸을 여기서 찾는다), `defs` 는 카드에 보일 칸이다.
pub(super) fn view_board(list: &[&Value], all: &[&Value], defs: &[&Value], here: Addr<'_>) -> R<String> {
    let picks: Vec<&Value> = all.iter().copied().filter(|d| get(d, "format").is_ok_and(|f| str_of(f) == "select")).collect();
    let Some(def) = picks.iter().find(|d| get(d, "name").is_ok_and(|n| str_of(n) == here.by)).or(picks.first()) else {
        return Ok(r#"<p class="m">보드는 고르기 칸의 값으로 묶어요. 이 틀에는 고르기 칸이 없어요. <a href="/types">틀 화면</a>에서 더할 수 있어요.</p>"#.to_owned());
    };
    let key = s_of(at(def, "name")?)?;
    let mut lanes: Vec<(String, Vec<&Value>)> = match get(def, "options") {
        Ok(Value::List(l)) => l.iter().map(|o| (str_of(o), Vec::new())).collect(),
        _ => Vec::new(),
    };
    let mut none = Vec::new();
    for it in list {
        let v = shown(prop(it, key));
        if v.is_empty() {
            none.push(*it);
        } else if let Some((_, got)) = lanes.iter_mut().find(|(k, _)| *k == v) {
            got.push(*it);
        } else {
            lanes.push((v, vec![*it]));
        }
    }
    let unset = !none.is_empty();
    if unset {
        lanes.push(("없음".to_owned(), none));
    }
    let cands: Vec<(&str, &str)> = picks.iter().filter_map(|d| Some((s_of(at(d, "name").ok()?).ok()?, label_of(d)))).collect();
    let mut out = format!(r#"{}<div class="md tmd"><div class="bx bx-board tboard">"#, by_chips("묶는 칸", &cands, key, here));
    let last = lanes.len().saturating_sub(1);
    for (i, (name, got)) in lanes.into_iter().enumerate() {
        // data-v 는 카드를 이 줄기에 놓을 때 저장할 값이다(「없음」 줄기는 빈 값)
        let value = if unset && i == last { "" } else { name.as_str() };
        out += &format!(r#"<div class="bx-lane" data-v="{}"><p class="co-t">{} <span>{}</span></p><ul>"#, e(value), e(&name), got.len());
        for it in got {
            let move_to = control(def, prop(it, key), &format!("{} {}", str_of(at(it, "title")?), label_of(def)))?;
            let move_to = if here.embed { move_to.replacen(" name=\"", " data-n=\"", 1) } else { move_to };
            out += &format!(
                r#"<li data-id="{}" data-version="{}">{}{move_to}</li>"#,
                str_of(at(it, "id")?),
                str_of(at(it, "version")?),
                card(it, defs, key)?
            );
        }
        out += "</ul></div>";
    }
    Ok(out + "</div></div>")
}

/// 카드. 줄 하나가 카드 하나다. 노트의 커버(본문 맨 앞 그림, API 의 `cover`)가 있으면 카드 맨 위에 놓인다.
pub(super) fn view_cards(list: &[&Value], defs: &[&Value]) -> R<String> {
    let mut out = String::from(r#"<div class="md tmd"><div class="bx bx-cards bx-gallery tcards"><ul>"#);
    for it in list {
        let cover = match get(it, "cover") {
            Ok(Value::Int(n)) => format!(r#"<img src="/img/{n}" alt="" loading="lazy">"#),
            _ => String::new(),
        };
        out += &format!("<li>{cover}{}</li>", card(it, defs, "")?);
    }
    Ok(out + "</ul></div></div>")
}

/// 달력. 날짜 칸 하나(없으면 항목의 날짜)로 한 달(월요일에 시작하는 6주)에 놓는다. 폰에서는 항목이 있는 날만 줄로 보인다(CSS).
pub(super) fn view_cal(list: &[&Value], defs: &[&Value], look: &Look<'_>, here: Addr<'_>) -> R<String> {
    let mut cands = vec![(TITLE, "항목 날짜")];
    cands.extend(
        defs.iter()
            .filter(|d| get(d, "format").is_ok_and(|f| str_of(f) == "date"))
            .filter_map(|d| Some((s_of(at(d, "name").ok()?).ok()?, label_of(d)))),
    );
    let key = cands.iter().map(|c| c.0).find(|k| *k == here.by).unwrap_or(cands[cands.len().min(2) - 1].0);
    let day = |it: &Value| if key == TITLE { shown(get(it, "day").ok()) } else { shown(prop(it, key)) };
    let month = look.month.unwrap_or(look.today);
    let month = plus(month, 1 - month.d as i64)?;
    let (lo, _) = cal_bounds(month)?;
    let (prev, next) = (month_shift(month, -1)?, month_shift(month, 1)?);
    let to = |m: Date| e(&href(Addr { by: key, month: &m.iso()[..7], ..here }));
    let week = ["월", "화", "수", "목", "금", "토", "일"].map(|w| format!("<span>{w}</span>")).concat();
    let bar = if here.embed {
        format!(r#"<h2 class="cm">{}년 {}월</h2>"#, month.y, month.m)
    } else {
        format!(
            r#"<a class="cb" href="{}" aria-label="{}월">{}</a><h2 class="cm">{}년 {}월</h2><a class="cb" href="{}" aria-label="{}월">{}</a><a class="cb now" href="{}">이번 달</a>"#,
            to(prev),
            prev.m,
            icon("chevron-left"),
            month.y,
            month.m,
            to(next),
            next.m,
            icon("chevron-right"),
            e(&href(Addr { by: key, month: "", ..here }))
        )
    };
    let mut out = format!(
        r#"{}<div class="calbar">{bar}</div><div class="calw">{week}</div><div class="tcal">"#,
        by_chips("날짜 칸", &cands, key, here)
    );
    let (mut inside, mut blank) = (0, 0);
    for i in 0..42 {
        let d = plus(lo, i)?;
        let iso = d.iso();
        let mut links = String::new();
        for it in list.iter().filter(|it| day(it) == iso) {
            links += &format!(r#"<a class="tev" href="/item/{}">{}</a>"#, str_of(at(it, "id")?), e(&str_of(at(it, "title")?)));
            inside += usize::from(d.m == month.m);
        }
        let mut cls = String::from("tday");
        for (hit, word) in [(d.m != month.m, " out"), (d == look.today, " today"), (!links.is_empty(), " has")] {
            if hit {
                cls += word;
            }
        }
        out += &format!(r#"<div class="{cls}"><span class="tdn">{}<i> {}</i></span>{links}</div>"#, d.d, weekday_of(d));
    }
    for it in list {
        blank += usize::from(day(it).is_empty());
    }
    let blank = if blank > 0 { format!(" 날짜가 없는 항목 {blank}개는 달력에 나오지 않아요.") } else { String::new() };
    Ok(format!(r#"{out}</div><p class="m">이 달에 {inside}개.{blank}</p>"#))
}

/// 칸 하나의 입력. `label` 은 읽는 말(항목 제목과 칸 이름)이다. 연결 칸과 모르는 종류는 글로만 보인다.
pub(super) fn control(def: &Value, now: Option<&Value>, label: &str) -> R<String> {
    let (name, format) = (e(s_of(at(def, "name")?)?), s_of(at(def, "format")?)?);
    let text = shown(now);
    let common = format!(r#"name="{name}" data-f="{format}" data-was="{}" aria-label="{}""#, e(&text), e(label));
    let options: Vec<String> = match get(def, "options") {
        Ok(Value::List(l)) => l.iter().map(str_of).collect(),
        _ => Vec::new(),
    };
    Ok(match format {
        "check" => {
            let on = matches!(now, Some(Value::Bool(true)));
            format!(
                r#"<input type="checkbox" name="{name}" data-f="check" data-was="{on}" aria-label="{}"{}>"#,
                e(label),
                if on { " checked" } else { "" }
            )
        }
        "select" if !options.is_empty() => {
            let mut all = vec![String::new()];
            all.extend(options);
            if !all.contains(&text) {
                all.push(text.clone());
            }
            let opts: String = all
                .iter()
                .map(|o| format!(r#"<option value="{0}"{1}>{0}</option>"#, e(o), if *o == text { " selected" } else { "" }))
                .collect();
            format!("<select {common}>{opts}</select>")
        }
        "date" => format!(r#"<input type="date" {common} value="{}">"#, e(&text)),
        "number" => format!(r#"<input inputmode="decimal" {common} value="{}" maxlength="40">"#, e(&text)),
        "text" | "url" | "select" | "multiselect" => format!(r#"<input {common} value="{}" maxlength="200">"#, e(&text)),
        _ => e(&text),
    })
}

/// 표 맨 아래 「+ 새 항목」 줄(`tfoot`). 제목을 적고 엔터를 치면 그 틀의 항목을 만든다(edit.js 의 tnew, /edit 의 tnew).
/// `shown` 은 표에 보이는 칸, `all` 은 틀의 칸 전부다. 보이지 않는데 꼭 채워야 하는 칸과, 일정 틀의 날짜는 제목 칸 안에서 같이 묻는다.
/// 칸은 본문 폼의 칸과 섞이지 않게 늘 `data-n` 을 쓴다. 프로젝트 틀과 제 화면이 따로 있는 틀(루틴, 원고 글)은 줄을 내지 않는다.
pub(super) fn add_row(typ: &Value, shown: &[&Value], all: &[&Value]) -> R<String> {
    let (name, kind) = (s_of(at(typ, "name")?)?, get(typ, "kind").map(str_of).unwrap_or_default());
    if !["note", "task", "event"].contains(&kind.as_str()) || name == ROUTINE || name == MS_TYPE {
        return Ok(String::new());
    }
    let blank =
        |d: &Value| Ok::<_, crate::v::Stop>(control(d, None, &format!("새 항목 {}", label_of(d)))?.replacen(" name=\"", " data-n=\"", 1));
    let mut asks = String::new();
    if kind == "event" {
        asks += r#"<label>날짜 <input type="date" data-new="day" aria-label="새 항목 날짜"></label>"#;
    }
    for d in all.iter().filter(|d| get(d, "required").is_ok_and(|r| matches!(r, Value::Bool(true)))) {
        let input = blank(d)?;
        // 연결 칸처럼 입력이 없는 칸은 여기서 채우지 못한다
        if !shown.iter().any(|s| std::ptr::eq(*s, *d)) && input.starts_with('<') {
            asks += &format!("<label>{} {input}</label>", e(label_of(d)));
        }
    }
    let mut tds = String::new();
    for d in shown {
        tds += &format!(r#"<td data-th="{}">{}</td>"#, e(label_of(d)), blank(d)?);
    }
    Ok(format!(
        r#"<tfoot><tr class="tnew" data-type="{}" data-kind="{kind}"><td data-th="새 항목"><span class="tnewt"><input data-new="title" placeholder="+ 새 항목" aria-label="새 항목 제목" maxlength="200" enterkeyhint="done">{asks}<button type="button" class="tadd">더하기</button></span></td>{tds}</tr></tfoot>"#,
        e(name)
    ))
}

/// `data` 는 `GET /type/items`(없는 틀이면 `Null`), `types` 는 `GET /types`. `rows` 는 보일 줄 수다.
pub fn type_table(data: &Value, types: &Value, q: &str, sort: &str, desc: bool, rows: usize, look: &Look<'_>) -> R<String> {
    let (dview, dby) = default_view(data);
    let view = if look.view.is_empty() { dview } else { VIEWS.iter().map(|v| v.0).find(|v| *v == look.view).unwrap_or("") };
    let name = match data {
        Value::Null => "",
        d => s_of(at(at(d, "type")?, "name")?)?,
    };
    let mut chips = String::new();
    for t in items(types)? {
        let n = s_of(at(t, "name")?)?;
        chips += &format!(
            r#"<a class="chip{}" href="{}">{}</a>"#,
            if n == name { " on" } else { "" },
            // 다른 틀은 그 틀의 기본 보기로 연다
            e(&href(Addr { name: n, view: "", by: "", month: "", q: "", sort: "", desc: false, n: PAGE_ROWS, embed: false })),
            e(n)
        );
    }
    let picks = format!(r#"<p class="chips ttypes">{chips}</p>"#);
    if name.is_empty() {
        return Ok(format!(r#"{}{picks}<p class="m">틀을 고르면 그 틀을 쓰는 항목이 표로 나와요.</p>"#, page_head_with("틀 항목 표", "")));
    }
    let defs = items(at(at(data, "type")?, "props")?)?;
    let cell = |it: &Value, key: &str| -> String {
        if key == TITLE {
            return str_of(at(it, "title").unwrap_or(&Value::Null));
        }
        match get(it, "props") {
            Ok(Value::Dict(p)) => shown(p.get(key)),
            _ => String::new(),
        }
    };
    let keys: Vec<&str> = defs.iter().filter_map(|d| s_of(at(d, "name").ok()?).ok()).collect();
    let sort = if sort == TITLE || keys.contains(&sort) { sort } else { "" };
    let needle = q.to_lowercase();
    let mut list: Vec<&Value> = items(at(data, "items")?)?
        .iter()
        .filter(|it| {
            needle.is_empty() || std::iter::once(TITLE).chain(keys.iter().copied()).any(|k| cell(it, k).to_lowercase().contains(&needle))
        })
        .collect();
    // 정렬을 고르지 않으면 API 차례(최근 것부터) 그대로다
    if !sort.is_empty() {
        let number =
            defs.iter().any(|d| get(d, "name").is_ok_and(|n| str_of(n) == sort) && get(d, "format").is_ok_and(|f| str_of(f) == "number"));
        list.sort_by(|a, b| order(&cell(a, sort), &cell(b, sort), number, desc));
    }
    let month = look.month.map(|m| m.iso()[..7].to_owned()).unwrap_or_default();
    // 묶는 칸·날짜 칸은 그 보기가 받는 것만 남긴다(주소의 엉뚱한 by 가 링크와 숨긴 칸에 따라다니지 않게)
    // 주소에 by 가 없고 기본 보기로 보는 중이면 기본 보기에 정해 둔 칸이다
    let asked = if look.by.is_empty() && view == dview { dby } else { look.by };
    let by_is =
        |f: &str| defs.iter().any(|d| get(d, "name").is_ok_and(|n| str_of(n) == asked) && get(d, "format").is_ok_and(|x| str_of(x) == f));
    let by = match view {
        "board" if by_is("select") => asked,
        "cal" if asked == TITLE || by_is("date") => asked,
        _ => "",
    };
    let here =
        Addr { name, view: view_word(view, dview), by, month: &month, q, sort, desc: desc && !sort.is_empty(), n: rows, embed: false };
    let refs: Vec<&Value> = defs.iter().collect();
    let total = str_of(at(data, "total")?);
    let fetched = items(at(data, "items")?)?.len();
    let mut head = String::new();
    for (key, label) in std::iter::once((TITLE, "제목".to_owned())).chain(defs.iter().filter_map(|d| {
        let n = s_of(at(d, "name").ok()?).ok()?;
        let l = match get(d, "label") {
            Ok(Value::Str(l)) if !l.is_empty() => l.clone(),
            _ => n.to_owned(),
        };
        Some((n, l))
    })) {
        let on = key == sort;
        // 정렬 표시(세모)는 CSS 가 aria-sort 를 보고 그린다
        let aria = match (on, desc) {
            (false, _) => "none",
            (true, false) => "ascending",
            (true, true) => "descending",
        };
        head += &format!(
            r#"<th scope="col" aria-sort="{aria}"><a href="{}">{}</a></th>"#,
            e(&href(Addr { sort: key, desc: on && !desc, ..here })),
            e(&label)
        );
    }
    let mut body = String::new();
    for it in list.iter().take(rows) {
        let title = str_of(at(it, "title")?);
        let id = str_of(at(it, "id")?);
        let mut tds = format!(r#"<td data-th="제목"><a href="/item/{id}">{}</a></td>"#, e(&title));
        for d in defs {
            let key = s_of(at(d, "name")?)?;
            let label = label_of(d);
            tds += &format!(r#"<td data-th="{}">{}</td>"#, e(label), control(d, prop(it, key), &format!("{title} {label}"))?);
        }
        body += &format!(r#"<tr data-id="{id}" data-version="{}">{tds}</tr>"#, str_of(at(it, "version")?));
    }
    let count = if needle.is_empty() { format!("{total}개") } else { format!("{total}개 가운데 {}개", list.len()) };
    let capped = if fetched >= TYPE_ROWS_MAX { format!(" 최근 {TYPE_ROWS_MAX}개 안에서 보여 줘요.") } else { String::new() };
    // 달력은 그 달의 항목을 다 놓는다. 나머지 보기는 표처럼 rows 개씩 보인다
    let more = if list.len() > rows && view != "cal" {
        format!(
            r#"<p class="more"><a class="chip" href="{}">{PAGE_ROWS}개 더 보기</a> <span class="m">{}개 가운데 {rows}개</span></p>"#,
            e(&href(Addr { n: rows + PAGE_ROWS, ..here })),
            list.len()
        )
    } else {
        String::new()
    };
    let hidden: String =
        [("type", name), ("view", here.view), ("by", by), ("month", &month), ("sort", sort), ("desc", if here.desc { "1" } else { "" })]
            .iter()
            .filter(|(_, v)| !v.is_empty())
            .map(|(k, v)| format!(r#"<input type="hidden" name="{k}" value="{}">"#, e(v)))
            .collect();
    let add = if view.is_empty() { add_row(at(data, "type")?, &refs, &refs)? } else { String::new() };
    let table = if list.is_empty() {
        let none =
            if needle.is_empty() { "이 틀을 쓰는 항목이 아직 없어요." } else { "찾는 말에 맞는 항목이 없어요." };
        // 빈 표에서도 첫 항목을 더할 수 있게 머리 줄과 「+ 새 항목」 줄은 남긴다
        let empty = if add.is_empty() {
            String::new()
        } else {
            format!(r#"<div class="scroll"><table class="ttable"><thead><tr>{head}</tr></thead>{add}</table></div>"#)
        };
        format!(r#"<p class="m">{none}</p>{empty}"#)
    } else {
        let part = &list[..list.len().min(rows)];
        match view {
            "board" => view_board(part, &refs, &refs, here)? + &more,
            "cards" => view_cards(part, &refs)? + &more,
            "cal" => view_cal(&list, &refs, look, here)?,
            _ => format!(
                r#"<div class="scroll"><table class="ttable"><thead><tr>{head}</tr></thead><tbody>{body}</tbody>{add}</table></div>{more}"#
            ),
        }
    };
    let tabs: String = VIEWS
        .iter()
        .map(|(v, word)| {
            format!(
                r#"<a class="calt{}" href="{}"{}>{word}</a>"#,
                if *v == view { " on" } else { "" },
                e(&href(Addr { view: view_word(v, dview), by: "", month: "", ..here })),
                if *v == view { r#" aria-current="page""# } else { "" }
            )
        })
        .collect();
    let hint = match view {
        "board" => {
            r#" 카드의 고르기를 바꾸면 그 줄기로 옮겨요.<span class="tdrag"> 마우스로 끌어 옮기거나, 카드 안에서 Alt+Shift+좌우 화살표를 눌러도 돼요.</span>"#
        }
        "cards" | "cal" => "",
        _ if add.is_empty() => " 칸을 고치면 바로 저장돼요.",
        _ => " 칸을 고치면 바로 저장돼요. 맨 아래 줄에 제목을 적고 엔터를 치면 새 항목이 생겨요.",
    };
    // 지금 보기(와 묶는 칸·날짜 칸)가 기본 보기와 다르면 기본으로 정하는 단추를 낸다. edit.js 의 form.tact 가 `/types/act` 로 보낸다
    // 칸을 적지 않은 것과 그때 실제로 열리는 첫 칸(view_board, view_cal 이 고르는 칸)은 같은 보기다
    let first =
        |f: &str| defs.iter().find(|d| get(d, "format").is_ok_and(|x| str_of(x) == f)).and_then(|d| get(d, "name").ok()).map(str_of);
    let real = |b: &str| match (view, b) {
        ("board", "") => first("select").unwrap_or_default(),
        ("cal", "") => first("date").unwrap_or_else(|| TITLE.to_owned()),
        ("board" | "cal", b) => b.to_owned(),
        _ => String::new(),
    };
    let same = view == dview && real(by) == real(dby);
    let keep = if same {
        String::new()
    } else {
        format!(
            r#"<form class="tact tdef" data-op="view"><input type="hidden" name="type" value="{}"><input type="hidden" name="view" value="{view}"><input type="hidden" name="by" value="{}"><button>이 보기를 기본으로</button>{SAID}</form>"#,
            e(name),
            e(by)
        )
    };
    let kept = if same && !dview.is_empty() { " 이 틀의 기본 보기예요." } else { "" };
    Ok(format!(
        r#"{}{picks}<section class="tview"><div class="tbar"><p class="calts tviews" role="group" aria-label="보기">{tabs}</p><form method="get" action="/types/items">{hidden}<input type="search" name="q" value="{}" maxlength="200" placeholder="이 표에서 찾기" aria-label="이 표에서 찾기"></form></div><p class="m">{count}.{capped}{hint}{kept}</p>{SAID}{keep}{table}</section>"#,
        page_head_with(name, ""),
        e(q)
    ))
}

#[cfg(test)]
mod tests {
    use engram_core::json;

    use super::*;

    fn data() -> Value {
        json::loads(
            r#"{"type": {"name": "독서", "kind": "note", "version": 1, "props": [
                 {"name": "state", "label": "상태", "format": "select", "options": ["읽는 중", "다 읽음"]},
                 {"name": "쪽", "format": "number"}, {"name": "책", "format": "ref"}]},
               "total": 3, "items": [
                 {"id": 3, "title": "가 <책>", "version": 2, "props": {"state": "다 읽음", "쪽": 90}},
                 {"id": 2, "title": "나", "version": 1, "props": {"쪽": 1200, "책": 7}},
                 {"id": 1, "title": "다", "version": 5, "props": {}}]}"#,
        )
        .unwrap()
    }

    fn look(view: &'static str, by: &'static str, month: Option<Date>) -> Look<'static> {
        Look { view, by, month, today: Date::new(2026, 12, 15).unwrap() }
    }

    fn ids(html: &str) -> Vec<&str> {
        html.split(r#"<tr data-id=""#).skip(1).map(|s| s.split('"').next().unwrap()).collect()
    }

    #[test]
    fn sorts_filters_and_draws_controls() {
        let types = json::loads(r#"[{"name": "독서"}, {"name": "영화"}]"#).unwrap();
        let plain = type_table(&data(), &types, "", "", false, 50, &look("", "", None)).unwrap();
        assert_eq!(ids(&plain), ["3", "2", "1"]);
        assert!(plain.contains(r#"<a class="chip on" href="/types/items?type=%EB%8F%85%EC%84%9C">독서</a>"#), "{plain}");
        assert!(
            plain.contains(r#"<tr data-id="3" data-version="2"><td data-th="제목"><a href="/item/3">가 &lt;책&gt;</a></td>"#),
            "{plain}"
        );
        assert!(plain.contains(r#"<option value="다 읽음" selected>"#) && plain.contains(r#"data-f="number" data-was="90""#), "{plain}");
        // 연결 칸은 글로만 보인다
        assert!(plain.contains(r#"<td data-th="책">7</td>"#), "{plain}");
        // 숫자 칸은 숫자로 재고, 빈 값은 어느 쪽 정렬에서도 뒤다
        assert_eq!(ids(&type_table(&data(), &types, "", "쪽", false, 50, &look("", "", None)).unwrap()), ["3", "2", "1"]);
        assert_eq!(ids(&type_table(&data(), &types, "", "쪽", true, 50, &look("", "", None)).unwrap()), ["2", "3", "1"]);
        assert_eq!(ids(&type_table(&data(), &types, "", ".", true, 50, &look("", "", None)).unwrap()), ["1", "2", "3"]);
        // 정렬을 고르지 않으면 받은 차례 그대로고 어느 머리 칸에도 표시가 없다
        assert!(!plain.contains("ending"), "{plain}");
        assert!(type_table(&data(), &types, "", "쪽", true, 50, &look("", "", None)).unwrap().contains(
            r#"<th scope="col" aria-sort="descending"><a href="/types/items?type=%EB%8F%85%EC%84%9C&amp;sort=%EC%AA%BD">쪽</a>"#
        ));
        let found = type_table(&data(), &types, "읽음", "", false, 50, &look("", "", None)).unwrap();
        assert_eq!(ids(&found), ["3"]);
        assert!(found.contains("3개 가운데 1개"), "{found}");
        assert!(
            type_table(&data(), &types, "없는 말", "", false, 50, &look("", "", None)).unwrap().contains("찾는 말에 맞는 항목이 없어요.")
        );
        let cut = type_table(&data(), &types, "", "", false, 2, &look("", "", None)).unwrap();
        assert_eq!(ids(&cut), ["3", "2"]);
        assert!(cut.contains("3개 가운데 2개"), "{cut}");
        assert!(type_table(&Value::Null, &types, "", "", false, 50, &look("", "", None)).unwrap().contains("틀을 고르면"));
    }

    /// 틀에 정해 둔 기본 보기: 주소에 view 가 없으면 그 보기와 그 칸으로 열고, 다른 보기에서만 「이 보기를 기본으로」가 나온다.
    #[test]
    fn opens_the_default_view_of_the_type() {
        let types = json::loads(r#"[{"name": "독서"}, {"name": "영화"}]"#).unwrap();
        let with = |view: &str| {
            json::loads(&format!(
                r#"{{"type": {{"name": "독서", "kind": "note", "version": 1, "view": {view}, "props": [
                     {{"name": "state", "format": "select", "options": ["가"]}}, {{"name": "결", "format": "select", "options": ["나"]}},
                     {{"name": "읽은 날", "format": "date"}}]}},
                   "total": 1, "items": [{{"id": 1, "title": "다", "version": 5, "day": "2026-12-15", "props": {{"결": "나"}}}}]}}"#
            ))
            .unwrap()
        };
        let draw = |d: &Value, view, by| type_table(d, &types, "", "", false, 50, &look(view, by, None)).unwrap();
        let keep = |view: &str, by: &str| {
            format!(
                r#"data-op="view"><input type="hidden" name="type" value="독서"><input type="hidden" name="view" value="{view}"><input type="hidden" name="by" value="{by}"><button>이 보기를 기본으로</button>"#
            )
        };
        // 정한 적 없는 틀({}): 표가 기본이라 표에는 단추가 없고, 다른 보기에는 있다
        let none = with("{}");
        let table = draw(&none, "", "");
        assert!(table.contains("<table") && !table.contains("기본으로") && !table.contains("기본 보기예요"), "{table}");
        assert!(draw(&none, "board", "결").contains(&keep("board", "결")));
        assert!(draw(&none, "cards", "").contains(&keep("cards", "")));

        // 보드·결 로 정한 틀: 주소에 view 가 없으면 그 보드다. 링크와 찾기 칸은 그 보기를 적어 다닌다
        let kept = with(r#"{"view": "board", "by": "결"}"#);
        let board = draw(&kept, "", "");
        assert!(
            board.contains(r#"<a class="calt on" href="/types/items?type=%EB%8F%85%EC%84%9C&amp;view=board" aria-current="page">보드</a>"#),
            "{board}"
        );
        assert!(
            board.contains(r#"<a class="chip on" href="/types/items?type=%EB%8F%85%EC%84%9C&amp;view=board&amp;by=%EA%B2%B0">결</a>"#),
            "{board}"
        );
        assert!(board.contains(r#"name="view" value="board"><input type="hidden" name="by" value="결">"#), "{board}");
        assert!(board.contains("이 틀의 기본 보기예요.") && !board.contains("기본으로"), "{board}");
        // 표는 table 로 적어야 표로 열린다. 거기서 누르면 표가 기본이 된다
        assert!(board.contains(r#"href="/types/items?type=%EB%8F%85%EC%84%9C&amp;view=table">표</a>"#), "{board}");
        let table = draw(&kept, "table", "");
        assert!(table.contains("<table") && table.contains(&keep("", "")) && table.contains(r#"name="view" value="table""#), "{table}");
        assert!(table.contains(r#"<a href="/types/items?type=%EB%8F%85%EC%84%9C&amp;view=table&amp;sort=state">"#), "{table}");
        // 같은 보기라도 묶는 칸이 다르면 단추가 나온다. 다른 보기에는 기본 보기의 칸이 따라가지 않는다
        assert!(draw(&kept, "board", "state").contains(&keep("board", "state")));
        let cal = draw(&kept, "cal", "");
        assert!(cal.contains(&keep("cal", "")) && !cal.contains("by=%EA%B2%B0"), "{cal}");
        // 칸 없이 정한 보드는 첫 고르기 칸(state)이다. 그 칸을 주소에 적어도 같은 보기고, 칸을 적어 정한 것도 마찬가지다
        let loose = with(r#"{"view": "board", "by": ""}"#);
        assert!(draw(&loose, "board", "state").contains("이 틀의 기본 보기예요."));
        assert!(draw(&loose, "", "결").contains(&keep("board", "결")));
        assert!(draw(&with(r#"{"view": "board", "by": "state"}"#), "board", "").contains("이 틀의 기본 보기예요."));
        let cal = with(r#"{"view": "cal", "by": ""}"#);
        assert!(draw(&cal, "cal", "읽은 날").contains("이 틀의 기본 보기예요.") && draw(&cal, "cal", ".").contains(&keep("cal", ".")));
        // 다른 틀로 가는 링크는 보기를 적지 않는다(그 틀의 기본 보기로 열린다)
        assert!(board.contains(r#"<a class="chip" href="/types/items?type=%EC%98%81%ED%99%94">영화</a>"#), "{board}");
        // 기본 보기의 칸이 없어졌으면 첫 칸으로 열고 단추를 다시 낸다. 모르는 보기 말은 표다
        assert!(draw(&with(r#"{"view": "board", "by": "없는 칸"}"#), "", "").contains(&keep("board", "")));
        assert!(draw(&with(r#"{"view": "nope", "by": 3}"#), "", "").contains("<table"));
    }

    /// 같은 줄들을 보드·카드·달력으로 본다. 보기와 묶는 칸은 주소에 남는다.
    #[test]
    fn views_draw_the_same_rows() {
        let types = json::loads("[]").unwrap();
        let d = json::loads(
            r#"{"type": {"name": "독서", "kind": "note", "version": 1, "props": [
                 {"name": "state", "label": "상태", "format": "select", "options": ["읽는 중", "다 읽음", "안 읽음"]},
                 {"name": "쪽", "format": "number"}, {"name": "읽은 날", "format": "date"}]},
               "total": 4, "items": [
                 {"id": 4, "title": "가 <책>", "version": 2, "day": "2026-11-30", "cover": 9, "props": {"state": "다 읽음", "쪽": 90, "읽은 날": "2026-12-03"}},
                 {"id": 3, "title": "나", "version": 1, "day": null, "cover": null, "props": {"state": "옛 값", "읽은 날": "2026-12-03"}},
                 {"id": 2, "title": "다", "version": 5, "day": "2026-12-15", "props": {"state": "읽는 중", "읽은 날": "2027-01-01"}},
                 {"id": 1, "title": "라", "version": 1, "day": "2026-12-15", "props": {}}]}"#,
        )
        .unwrap();
        let draw = |view, by, month| type_table(&d, &types, "", "", false, 50, &look(view, by, month)).unwrap();
        // 표: 보기 단추 넷, 지금 보기에 표시
        let table = draw("", "", None);
        assert!(table.contains(r#"<a class="calt on" href="/types/items?type=%EB%8F%85%EC%84%9C" aria-current="page">표</a>"#), "{table}");
        assert!(table.contains(r#"<a class="calt" href="/types/items?type=%EB%8F%85%EC%84%9C&amp;view=board">보드</a>"#), "{table}");
        assert!(draw("nope", "", None).contains("<table"), "모르는 보기는 표");

        // 보드: 줄기는 선택지 차례(빈 줄기도), 선택지에 없는 값, 없음. 카드는 옮기는 고르기를 갖는다
        let board = draw("board", "", None);
        let lanes: Vec<&str> = board.split(r#"<p class="co-t">"#).skip(1).map(|s| s.split("</p>").next().unwrap()).collect();
        assert_eq!(
            lanes,
            ["읽는 중 <span>1</span>", "다 읽음 <span>1</span>", "안 읽음 <span>0</span>", "옛 값 <span>1</span>", "없음 <span>1</span>"]
        );
        assert!(
            board.contains(r#"<li data-id="4" data-version="2"><strong><a href="/item/4">가 &lt;책&gt;</a></strong><span><b>쪽</b> 90</span><span><b>읽은 날</b> 2026-12-03</span><select name="state" data-f="select" data-was="다 읽음""#),
            "{board}"
        );
        assert!(!board.contains("<table") && !board.contains("tby"), "{board}");
        let values: Vec<&str> = board.split(r#"<div class="bx-lane" data-v=""#).skip(1).map(|s| s.split('"').next().unwrap()).collect();
        assert_eq!(values.len(), lanes.len(), "{board}");
        assert_eq!(values.last(), Some(&""), "「없음」 줄기에 놓으면 빈 값: {board}");
        assert!(values[..values.len() - 1].iter().zip(&lanes).all(|(v, l)| l.starts_with(v)), "{values:?} {lanes:?}");
        let found = type_table(&d, &types, "가", "", false, 50, &look("board", "", None)).unwrap();
        assert!(
            found.contains(r#"name="view" value="board""#) && found.contains("4개 가운데 1개") && !found.contains("/item/3"),
            "{found}"
        );
        let cut = type_table(&d, &types, "", "", false, 2, &look("board", "", None)).unwrap();
        assert!(cut.contains("/item/3") && !cut.contains("/item/2\"") && cut.contains("view=board&amp;n=52"), "{cut}");
        let plain = json::loads(r#"{"type": {"name": "메모", "kind": "note", "version": 1, "props": []}, "total": 1, "items": [{"id": 1, "title": "가", "version": 1, "props": {}}]}"#).unwrap();
        assert!(type_table(&plain, &types, "", "", false, 50, &look("board", "", None)).unwrap().contains("고르기 칸이 없어요"));

        // 카드: 커버가 있으면 맨 위 그림
        let cards = draw("cards", "", None);
        assert!(cards.contains(r#"<li><img src="/img/9" alt="" loading="lazy"><strong><a href="/item/4">"#), "{cards}");
        assert!(cards.contains(r#"<li><strong><a href="/item/3">나</a></strong><span><b>상태</b> 옛 값</span>"#), "{cards}");

        // 달력: 날짜 칸이 있으면 그 칸으로, 달은 오늘의 달. 42칸
        let cal = draw("cal", "", None);
        assert_eq!(cal.matches(r#"<div class="tday"#).count(), 42);
        assert!(cal.contains("2026년 12월") && cal.contains("이 달에 2개. 날짜가 없는 항목 1개는"), "{cal}");
        assert!(cal.contains(r#"<div class="tday has"><span class="tdn">3<i> 목</i></span><a class="tev" href="/item/4">가 &lt;책&gt;</a><a class="tev" href="/item/3">나</a></div>"#), "{cal}");
        assert!(cal.contains(r#"<div class="tday today"><span class="tdn">15<i> 화</i></span></div>"#), "{cal}");
        // 다음 달 첫 주는 이 달 표에도 흐리게 걸친다
        assert!(cal.contains(r#"<div class="tday out has"><span class="tdn">1<i> 금</i></span><a class="tev" href="/item/2">"#), "{cal}");
        assert!(cal.contains(r#"href="/types/items?type=%EB%8F%85%EC%84%9C&amp;view=cal&amp;by=%EC%9D%BD%EC%9D%80+%EB%82%A0&amp;month=2027-01" aria-label="1월""#), "{cal}");
        assert!(cal.contains(r#"<a class="chip on" href="/types/items?type=%EB%8F%85%EC%84%9C&amp;view=cal&amp;by=%EC%9D%BD%EC%9D%80+%EB%82%A0">읽은 날</a>"#), "{cal}");
        // 그 보기가 받지 않는 묶는 칸·날짜 칸은 버린다(링크와 숨긴 칸에 남지 않는다). 받는 값은 남는다
        for (view, by) in [("board", "nope"), ("board", "쪽"), ("cal", "state"), ("", "state"), ("cards", "state")] {
            let odd = type_table(&d, &types, "가", "", false, 2, &look(view, by, None)).unwrap();
            assert!(!odd.contains(&format!("by={by}")) && !odd.contains(&format!(r#"name="by" value="{by}""#)), "{view} {by}: {odd}");
        }
        let kept = type_table(&d, &types, "가", "", false, 2, &look("board", "state", None)).unwrap();
        assert!(kept.contains(r#"name="by" value="state""#), "{kept}");
        // 항목 날짜로 바꾸면 그 날짜로 놓인다
        let by_day = draw("cal", ".", Date::new(2026, 12, 1));
        assert!(
            by_day.contains(
                r#"<span class="tdn">15<i> 화</i></span><a class="tev" href="/item/2">다</a><a class="tev" href="/item/1">라</a>"#
            ),
            "{by_day}"
        );
        assert!(
            by_day.contains("이 달에 2개. 날짜가 없는 항목 1개는")
                && by_day.contains(r#"<div class="tday out has"><span class="tdn">30<i> 월</i>"#),
            "{by_day}"
        );
    }

    /// 표 맨 아래 「+ 새 항목」 줄: 표 보기에만, 만들 수 있는 틀에만 있다. 빈 표에도 남는다.
    #[test]
    fn add_row_sits_under_the_table() {
        let types = json::loads("[]").unwrap();
        let plain = type_table(&data(), &types, "", "", false, 50, &look("", "", None)).unwrap();
        assert!(
            plain.contains(r#"</tbody><tfoot><tr class="tnew" data-type="독서" data-kind="note"><td data-th="새 항목"><span class="tnewt"><input data-new="title" placeholder="+ 새 항목""#),
            "{plain}"
        );
        // 칸은 name 없이 data-n 이고(칸 고치기와 섞이지 않게), 연결 칸은 빈 칸이다
        assert!(
            plain.contains(r#"<td data-th="상태"><select data-n="state" data-f="select" data-was="" aria-label="새 항목 상태">"#)
                && plain.contains(r#"<td data-th="책"></td></tr></tfoot>"#),
            "{plain}"
        );
        assert_eq!(ids(&plain), ["3", "2", "1"], "항목 줄 수는 그대로");
        for view in ["board", "cards", "cal"] {
            assert!(!type_table(&data(), &types, "", "", false, 50, &look(view, "", None)).unwrap().contains("tnew"), "{view}");
        }
        let of = |head: &str, items: &str| {
            let d = json::loads(&format!(r#"{{"type": {{{head}, "version": 1}}, "total": 0, "items": [{items}]}}"#)).unwrap();
            type_table(&d, &types, "", "", false, 50, &look("", "", None)).unwrap()
        };
        // 빈 표: 안내문 아래에 머리 줄과 더하는 줄
        let empty = of(r#""name": "독서", "kind": "note", "props": [{"name": "쪽", "format": "number"}]"#, "");
        assert!(
            empty.contains("아직 없어요.</p><div class=\"scroll\"><table class=\"ttable\"><thead>") && empty.contains("</thead><tfoot>"),
            "{empty}"
        );
        // 일정 틀은 날짜를 같이 묻는다
        let event = of(r#""name": "모임", "kind": "event", "props": []"#, "");
        assert!(event.contains(r#"data-kind="event""#) && event.contains(r#"<label>날짜 <input type="date" data-new="day""#), "{event}");
        // 프로젝트 틀과 제 화면이 있는 틀은 줄이 없다
        for head in [
            r#""name": "거래처", "kind": "project", "props": []"#,
            r#""name": "루틴", "kind": "note", "props": []"#,
            r#""name": "원고 글", "kind": "note", "props": []"#,
        ] {
            assert!(!of(head, r#"{"id": 1, "title": "가", "version": 1, "props": {}}"#).contains("tnew"), "{head}");
        }
    }

    /// 글 칸에 숫자와 글자가 섞여도 차례가 돌지 않는다(값을 보고 숫자로 재면 "10" < "1a" < "2" < "10").
    #[test]
    fn mixed_text_values_sort_in_one_order() {
        let vals = ["10", "1a", "2", "", "9", "b", "02", "1e3", "NaN", "-1", "A", "10"];
        for number in [false, true] {
            for desc in [false, true] {
                for a in vals {
                    for b in vals {
                        assert_eq!(order(a, b, number, desc), order(b, a, number, desc).reverse(), "{a:?} {b:?}");
                        for c in vals {
                            if order(a, b, number, desc) != Ordering::Greater && order(b, c, number, desc) != Ordering::Greater {
                                assert_ne!(order(a, c, number, desc), Ordering::Greater, "{a:?} {b:?} {c:?} number={number} desc={desc}");
                            }
                        }
                    }
                }
            }
        }
        assert_eq!(order("10", "2", false, false), Ordering::Less, "글 칸은 글자 차례");
        assert_eq!(order("10", "2", true, false), Ordering::Greater, "숫자 칸은 숫자 차례");
        // 표로도: 글 칸에 섞인 값을 많이 넣어 정렬해도 패닉하지 않고 글자 차례로 나온다
        let rows: Vec<String> = (0..60)
            .map(|i| format!(r#"{{"id": {i}, "title": "t", "version": 1, "props": {{"메모": "{}"}}}}"#, vals[i % vals.len()]))
            .collect();
        let d = json::loads(&format!(
            r#"{{"type": {{"name": "독서", "kind": "note", "version": 1, "props": [{{"name": "메모", "format": "text"}}]}}, "total": 60, "items": [{}]}}"#,
            rows.join(",")
        ))
        .unwrap();
        let html = type_table(&d, &json::loads("[]").unwrap(), "", "메모", false, 100, &look("", "", None)).unwrap();
        // 항목 줄만 본다(맨 아래 「+ 새 항목」 줄의 빈 칸은 뺀다)
        let rows_html = html.split("<tfoot>").next().unwrap();
        let got: Vec<&str> = rows_html.split(r#"data-f="text" data-was=""#).skip(1).map(|s| s.split('"').next().unwrap()).collect();
        let mut want: Vec<&str> = (0..60).map(|i| vals[i % vals.len()]).collect();
        want.sort_by_key(|v| (v.is_empty(), v.to_lowercase()));
        assert_eq!(got, want);
    }
}
