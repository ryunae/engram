//! 원고 명령(`ms`). 요청 만들기와 글 출력. 봇은 `--json` 으로 문맥 묶음을 통째로 받는다.

use engram_core::json::Value;
use engram_core::py::{str_of, strip, truthy, urlencode};
use indexmap::IndexMap;

use crate::Stop;
use crate::args::Ns;
use crate::commands::{Steps, dict, encode, int};
use crate::ids;
use crate::render::{at, get_or, items, num, one_line, s_of, text, yes};

type R<T> = Result<T, Stop>;

fn post(path: &str, m: IndexMap<String, Value>) -> Steps {
    Steps::Call("POST", path.to_owned(), Some(encode(m)))
}

fn get(path: &str, a: &Ns, keys: &[(&str, &str)]) -> Steps {
    let q: Vec<(String, String)> =
        keys.iter().filter(|(_, from)| a.has(from)).map(|(k, from)| ((*k).to_owned(), str_of(a.get(from)))).collect();
    Steps::Call("GET", format!("{path}?{}", urlencode(&q)), None)
}

/// 이름표와 준 칸만 담는다.
fn body(a: &Ns, keys: &[(&'static str, &str)]) -> IndexMap<String, Value> {
    let mut m = dict([("actor", a.get("actor").clone())]);
    for (k, from) in keys {
        if a.has(from) {
            m.insert((*k).to_owned(), a.get(from).clone());
        }
    }
    m
}

/// `3,1,2` 를 정수 목록으로.
pub fn id_list(s: &str) -> Result<Value, String> {
    s.split(',').map(strip).filter(|x| !x.is_empty()).map(int).collect::<Result<Vec<_>, _>>().map(Value::List)
}

/// `6:3,7:1` 을 `[[6, 3], [7, 1]]` 로. 찾아 바꾸기의 `글 id:버전`, 되돌리기의 `스냅샷 id:버전` 이다.
pub fn pair_list(s: &str) -> Result<Value, String> {
    s.split(',')
        .map(strip)
        .filter(|x| !x.is_empty())
        .map(|x| {
            let (l, r) = x.split_once(':').ok_or_else(|| format!("`id:버전` 이 아니에요: {x}"))?;
            Ok(Value::List(vec![int(strip(l))?, int(strip(r))?]))
        })
        .collect::<Result<Vec<_>, String>>()
        .map(Value::List)
}

pub fn request(name: &str, a: &Ns) -> Result<Steps, Stop> {
    Ok(match name {
        "ms children" => get("/ms/children", a, &[("id", "id")]),
        "ms scene" => get("/ms/scene", a, &[("id", "id"), ("part", "part")]),
        "ms words" => get("/ms/words", a, &[("id", "id")]),
        "ms tree" => get("/ms/tree", a, &[("id", "id")]),
        "ms books" => Steps::Call("GET", "/ms/books".to_owned(), None),
        "ms library" => get("/ms/library", a, &[("id", "id")]),
        "ms shelve" => {
            let mut m = body(a, &[("book", "book"), ("library", "library")]);
            m.insert("apply".to_owned(), Value::Bool(a.on("apply")));
            post("/ms/shelve", m)
        }
        "ms find" => get("/ms/find", a, &[("id", "id"), ("q", "q"), ("limit", "limit")]),
        "ms replace" if a.has("rows") => {
            if !a.has("with") || !a.has("actor") {
                return Err(Stop::Input("바꾸려면 --with 와 --actor 가 있어야 해요".to_owned()));
            }
            let mut m = body(a, &[("id", "id"), ("find", "find"), ("with", "with"), ("rows", "rows")]);
            m.insert("case".to_owned(), Value::Bool(a.on("case")));
            post("/ms/replace", m)
        }
        "ms replace" => {
            if a.has("with") {
                return Err(Stop::Input("--with 는 --rows 와 함께 줘요. 먼저 --with 없이 불러 찾은 곳을 봐요".to_owned()));
            }
            let mut q = vec![("id".to_owned(), str_of(a.get("id"))), ("q".to_owned(), str_of(a.get("find")))];
            if a.on("case") {
                q.push(("case".to_owned(), "1".to_owned()));
            }
            Steps::Call("GET", format!("/ms/find-exact?{}", urlencode(&q)), None)
        }
        "ms replace-undo" => post("/ms/replace/undo", body(a, &[("id", "id"), ("rows", "rows")])),
        "ms daily" => {
            let q: Vec<(String, String)> = ["id", "days"]
                .into_iter()
                .filter(|k| a.has(k) && !matches!(a.get(k), Value::Null))
                .map(|k| (k.to_owned(), str_of(a.get(k))))
                .collect();
            let tail = if q.is_empty() { String::new() } else { format!("?{}", urlencode(&q)) };
            Steps::Call("GET", format!("/ms/daily{tail}"), None)
        }
        "ms context" => get("/ms/context", a, &[("id", "id"), ("job", "job"), ("budget", "budget")]),
        "ms snaps" => get("/ms/snapshots", a, &[("id", "id")]),
        "ms snapshot" => get("/ms/snapshot", a, &[("id", "id"), ("part", "part")]),
        "ms diff" => get("/ms/snapshot/compare", a, &[("id", "id"), ("with", "with")]),
        "ms proposals" => get("/ms/proposals", a, &[("id", "id"), ("status", "status")]),
        "ms proposal" => {
            let full = if a.on("full") { "&full=1" } else { "" };
            Steps::Call("GET", format!("/ms/proposal?id={}{full}", str_of(a.get("id"))), None)
        }
        "ms add" => {
            let mut m = body(
                a,
                &[
                    ("parent", "parent"),
                    ("title", "title"),
                    ("said_by", "said_by"),
                    ("role", "role"),
                    ("synopsis", "synopsis"),
                    ("body", "body"),
                    ("before", "before"),
                    ("text", "text"),
                ],
            );
            if let Some(tags) = a.str("tags") {
                m.insert("tags".to_owned(), Value::List(tags.split(',').map(strip).filter(|t| !t.is_empty()).map(Value::str).collect()));
            }
            // 답을 잃고 같은 키로 다시 보내면 글이 두 벌이 되지 않는다
            let key = a.str("source_key").filter(|k| !k.is_empty()).map_or_else(|| format!("cli:{}", ids::uuid4()), str::to_owned);
            m.insert("source_key".to_owned(), Value::Str(key));
            post("/ms/add", m)
        }
        "ms init" => post("/ms/init", body(a, &[])),
        "ms move" => {
            if a.has("id") == a.has("ids") {
                return Err(Stop::Input("옮길 글 id 하나나 --ids 중 하나를 주세요".to_owned()));
            }
            post("/ms/move", body(a, &[("id", "id"), ("ids", "ids"), ("parent", "parent"), ("before", "before")]))
        }
        "ms renumber" => post("/ms/renumber", body(a, &[("parent", "parent"), ("order", "order")])),
        "ms snap" => post("/ms/snapshot", body(a, &[("id", "id"), ("label", "label"), ("memo", "memo")])),
        "ms restore" => post("/ms/snapshot/restore", body(a, &[("id", "id"), ("expected_version", "version")])),
        "ms propose" => {
            let mut m = body(a, &[("id", "id"), ("expected_version", "version"), ("field", "field"), ("note", "note")]);
            let text = match (a.str("text"), a.str("file").filter(|f| !f.is_empty())) {
                (Some(t), None) => t.to_owned(),
                (None, Some(f)) => std::fs::read_to_string(f).map_err(|e| Stop::Input(e.to_string()))?,
                _ => return Err(Stop::Input("--text 나 --file 중 하나를 주세요".to_owned())),
            };
            m.insert("text".to_owned(), Value::Str(text));
            post("/ms/proposal", m)
        }
        "ms accept" => post("/ms/proposal/accept", body(a, &[("id", "id"), ("pieces", "pieces")])),
        "ms reject" => post("/ms/proposal/reject", body(a, &[("id", "id"), ("note", "note")])),
        "ms flag" => {
            let mut m = body(a, &[("id", "id"), ("expected_version", "version")]);
            let text = match (a.str("items"), a.str("file").filter(|f| !f.is_empty())) {
                (Some(t), None) => t.to_owned(),
                (None, Some(f)) => std::fs::read_to_string(f).map_err(|e| Stop::Input(e.to_string()))?,
                _ => return Err(Stop::Input("--items 나 --file 중 하나를 주세요".to_owned())),
            };
            let rows = match engram_core::json::loads(&text) {
                Ok(rows @ Value::List(_)) => rows,
                _ => return Err(Stop::Input("지적 목록은 JSON 배열이어야 해요".to_owned())),
            };
            m.insert("items".to_owned(), rows);
            post("/ms/findings", m)
        }
        "ms findings" => get("/ms/findings", a, &[("id", "id"), ("status", "status")]),
        _ => return Err(Stop::Crash(format!("모르는 명령: {name}"))),
    })
}

/// `2026-11-24T23:50:01.2+09:00` 에서 분까지.
fn minute(v: &Value) -> String {
    str_of(v).chars().take(16).collect::<String>().replace('T', " ")
}

/// 빈 값(null 포함)은 빈 글이다.
fn shown(v: &Value) -> String {
    if truthy(v) { str_of(v) } else { String::new() }
}

/// 값이 있는 칸만 ` · ` 로 잇는다.
fn dotted(parts: Vec<String>) -> String {
    parts.into_iter().filter(|p| !p.is_empty()).collect::<Vec<_>>().join(" | ")
}

fn word_text(words: &Value, target: &Value) -> String {
    if truthy(target) { format!("{}/{}단어", str_of(words), str_of(target)) } else { format!("{}단어", str_of(words)) }
}

fn child_lines(d: &Value) -> R<Vec<String>> {
    let mut out = Vec::new();
    for it in items(at(d, "items")?)? {
        let kids = num(at(it, "kids")?)?;
        out.push(dotted(vec![
            format!("{}. #{} {} v{}", text(it, "pos")?, text(it, "id")?, one_line(at(it, "title")?, 80), text(it, "version")?),
            shown(get_or(it, "role")?),
            shown(get_or(it, "scene_status")?),
            shown(get_or(it, "label")?),
            word_text(at(it, "words")?, get_or(it, "target")?),
            if s_of(get_or(it, "include")?).is_ok_and(|s| s == "제외") { "제외".to_owned() } else { String::new() },
            if s_of(get_or(it, "status")?).is_ok_and(|s| s == "cancelled") { "취소".to_owned() } else { String::new() },
            if kids > 0 { format!("안에 {kids}개") } else { String::new() },
        ]));
        if truthy(get_or(it, "synopsis")?) {
            out.push(format!("   {}", one_line(at(it, "synopsis")?, 120)));
        }
    }
    Ok(out)
}

fn render_children(d: &Value) -> R<String> {
    let p = at(d, "parent")?;
    let lines = child_lines(d)?;
    let mut out = vec![format!("## {} (그릇 #{}, {}개)", text(p, "title")?, text(p, "id")?, items(at(d, "items")?)?.len())];
    if lines.is_empty() {
        out.push("없음".to_owned());
    }
    out.extend(lines);
    Ok(out.join("\n"))
}

/// 앞뒤 장면 한 줄. 없으면 빈 목록.
fn neighbor(d: &Value, key: &str, word: &str) -> R<Vec<String>> {
    let n = get_or(d, key)?;
    if !truthy(n) {
        return Ok(vec![]);
    }
    let syn = get_or(n, "synopsis")?;
    let tail = if truthy(syn) { format!(" - {}", one_line(syn, 200)) } else { String::new() };
    Ok(vec![format!("{word}: #{} {}{tail}", text(n, "id")?, one_line(at(n, "title")?, 80))])
}

fn pages(it: &Value) -> R<Vec<String>> {
    let (part, parts) = (num(at(it, "body_part")?)?, num(at(it, "body_parts")?)?);
    Ok(if parts > 1 { vec![String::new(), format!("({part}/{parts}쪽. 다음 쪽은 --part {})", (part + 1).min(parts))] } else { vec![] })
}

fn render_scene(d: &Value) -> R<String> {
    let (it, count) = (at(d, "item")?, at(d, "count")?);
    let props = at(it, "props")?;
    let prop = |k: &str| get_or(props, k).map(shown);
    let labeled = |word: &str, k: &str| prop(k).map(|v| if v.is_empty() { v } else { format!("{word} {v}") });
    let parent = get_or(d, "parent")?;
    let mut out = vec![
        format!("## {}", text(it, "title")?),
        dotted(vec![
            format!("#{} v{}", text(it, "id")?, text(it, "version")?),
            prop("role")?,
            prop("scene_status")?,
            prop("label")?,
            word_text(at(count, "words")?, get_or(count, "target")?),
            prop("include")?,
            if truthy(parent) {
                format!("그릇 #{} {}의 {}번째", text(parent, "id")?, one_line(at(parent, "title")?, 40), text(parent, "pos")?)
            } else {
                String::new()
            },
        ]),
    ];
    let meta = dotted(vec![labeled("시점", "pov")?, labeled("장소", "place")?, labeled("이야기 날짜", "story_date")?]);
    for (word, v) in [("줄거리", prop("synopsis")?), ("", meta), ("노트", prop("notes")?)] {
        if !v.is_empty() {
            out.push(if word.is_empty() { v } else { format!("{word}: {v}") });
        }
    }
    let tags: Vec<String> = items(at(it, "tags")?)?.iter().map(str_of).collect();
    if !tags.is_empty() {
        out.push(format!("태그: {}", tags.join(", ")));
    }
    out.extend(neighbor(d, "prev", "앞")?);
    out.extend(neighbor(d, "next", "뒤")?);
    for b in items(at(d, "bookmarks")?)? {
        out.push(format!("참조: #{} {} (연결 {})", text(b, "id")?, one_line(at(b, "title")?, 80), text(b, "link")?));
    }
    let open: Vec<String> = items(at(d, "open_proposals")?)?.iter().map(|p| format!("#{}", str_of(p))).collect();
    out.push(dotted(vec![
        format!("스냅샷 {}개", text(d, "snapshots")?),
        if open.is_empty() { String::new() } else { format!("열린 제안 {}", open.join(", ")) },
    ]));
    if yes(it, "body")? {
        out.push(String::new());
        out.push(s_of(at(it, "body")?)?.to_owned());
    }
    out.extend(pages(it)?);
    for s in items(at(d, "sheets")?)? {
        let word = if s_of(at(s, "kind")?)? == "cast" { "인물" } else { "장소" };
        out.push(String::new());
        out.push(format!("### {word} 시트: {} (#{}, 연결 {})", text(s, "title")?, text(s, "id")?, text(s, "link")?));
        out.push(text(s, "body")?);
    }
    Ok(out.join("\n"))
}

/// `4812/5000자`. 목표가 없으면 `4812자`.
fn char_text(chars: &Value, target: &Value) -> String {
    if truthy(target) { format!("{}/{}자", str_of(chars), str_of(target)) } else { format!("{}자", str_of(chars)) }
}

/// 원고 나무. 깊이만큼 들여 쓰고 그릇은 아래 개수를 붙인다.
fn render_tree(d: &Value) -> R<String> {
    let root = at(d, "root")?;
    let rows = items(at(d, "items")?)?;
    let mut out = vec![format!("## {} (원고 #{}, 글 {}개)", text(root, "title")?, text(root, "id")?, rows.len())];
    if rows.is_empty() {
        out.push("없음".to_owned());
    }
    for it in rows {
        let (depth, kids) = (num(at(it, "depth")?)?, num(at(it, "kids")?)?);
        let labeled = |word: &str, k: &str| get_or(it, k).map(shown).map(|v| if v.is_empty() { v } else { format!("{word} {v}") });
        let line = dotted(vec![
            format!("{}. #{} {} v{}", text(it, "pos")?, text(it, "id")?, one_line(at(it, "title")?, 80), text(it, "version")?),
            shown(get_or(it, "role")?),
            shown(get_or(it, "scene_status")?),
            shown(get_or(it, "label")?),
            if kids > 0 && num(at(it, "chars_sp")?)? == 0 {
                String::new()
            } else {
                char_text(at(it, "chars_sp")?, get_or(it, "target_chars")?)
            },
            labeled("시점", "pov")?,
            labeled("장소", "place")?,
            labeled("발행", "published_at")?,
            if s_of(get_or(it, "include")?).is_ok_and(|s| s == "제외") { "제외".to_owned() } else { String::new() },
            if s_of(get_or(it, "status")?).is_ok_and(|s| s == "cancelled") { "취소".to_owned() } else { String::new() },
            if kids > 0 { format!("안에 {kids}개") } else { String::new() },
        ]);
        out.push(format!("{}{line}", "  ".repeat(usize::try_from(depth - 1).unwrap_or(0))));
    }
    Ok(out.join("\n"))
}

/// 원고 요약. 진행 상태는 수가 많은 것부터, 상태 없는 글은 맨 뒤에 적는다.
fn render_books(d: &Value) -> R<String> {
    let rows = items(at(d, "items")?)?;
    let mut out = vec![format!("## 원고 {}개", rows.len())];
    if rows.is_empty() {
        out.push("없음".to_owned());
    }
    for b in rows {
        let (episodes, full) = (num(at(b, "episodes")?)?, num(at(b, "episodes_full")?)?);
        let mut by: Vec<(String, i128)> = match at(b, "by_status")? {
            Value::Dict(m) => m.iter().map(|(k, v)| Ok((k.clone(), num(v)?))).collect::<R<_>>()?,
            _ => Vec::new(),
        };
        by.sort_by(|x, y| x.0.is_empty().cmp(&y.0.is_empty()).then(y.1.cmp(&x.1)).then(x.0.cmp(&y.0)));
        let by: Vec<String> = by.iter().map(|(k, n)| format!("{} {n}", if k.is_empty() { "상태 없음" } else { k })).collect();
        let edited = get_or(b, "edited")?;
        out.push(dotted(vec![
            format!("#{} {}", text(b, "id")?, one_line(at(b, "name")?, 80)),
            if episodes > 0 { format!("{episodes}화(목표 채움 {full})") } else { String::new() },
            format!("{}자", text(b, "total_chars_sp")?),
            by.join(", "),
            if truthy(edited) {
                format!("{} 고침: #{} {}", minute(at(b, "edited_at")?), text(edited, "id")?, one_line(at(edited, "title")?, 40))
            } else {
                String::new()
            },
        ]));
    }
    Ok(out.join("\n"))
}

/// 시트 역할의 우리말. 모르는 역할은 그대로 적는다.
fn sheet_word(role: &Value) -> String {
    match shown(role).as_str() {
        "character" => "인물".to_owned(),
        "place" => "장소".to_owned(),
        "item" => "아이템".to_owned(),
        "lore" => "설정".to_owned(),
        other => other.to_owned(),
    }
}

fn sheet_line(s: &Value) -> R<String> {
    let linked = match get_or(s, "linked")? {
        Value::Dict(_) => "이 글에 이음".to_owned(),
        _ => String::new(),
    };
    Ok(dotted(vec![
        format!("- #{} {} v{}", text(s, "id")?, one_line(at(s, "title")?, 80), text(s, "version")?),
        sheet_word(get_or(s, "role")?),
        linked,
        one_line(get_or(s, "summary")?, 120),
    ]))
}

/// 원고가 쓰는 자료. 자료집마다 같이 쓰는 다른 원고와 시트, 끝에 원고 안에 남은 시트.
fn render_library(d: &Value) -> R<String> {
    let book = get_or(d, "book")?;
    if !truthy(book) {
        return Ok("## 자료\n그릇(원고)에 들지 않은 글이라 자료집이 없어요".to_owned());
    }
    let mut out = vec![format!("## 자료: {} (#{})", text(book, "title")?, text(book, "id")?)];
    let (shelves, local) = (items(at(d, "libraries")?)?, items(at(d, "local")?)?);
    if shelves.is_empty() {
        out.push("이은 자료집 없음".to_owned());
    }
    for b in shelves {
        let others: Vec<String> = items(at(b, "books")?)?
            .iter()
            .map(|o| Ok(format!("#{} {}", text(o, "id")?, one_line(at(o, "title")?, 40))))
            .collect::<R<_>>()?;
        out.extend([
            String::new(),
            dotted(vec![
                format!("### 자료집 #{} {}", text(b, "id")?, one_line(at(b, "title")?, 80)),
                if others.is_empty() { String::new() } else { format!("같이 쓰는 원고: {}", others.join(", ")) },
            ]),
        ]);
        let sheets = items(at(b, "sheets")?)?;
        if sheets.is_empty() {
            out.push("시트 없음".to_owned());
        }
        for s in sheets {
            out.push(sheet_line(s)?);
        }
    }
    if !local.is_empty() {
        out.extend([String::new(), "### 원고 안에 있는 시트".to_owned()]);
        for s in local {
            out.push(sheet_line(s)?);
        }
    }
    Ok(out.join("\n"))
}

/// 옮길(옮긴) 시트와 원래 그릇. 미리 보기의 이 줄이 되돌릴 때 쓸 기록이다.
fn render_shelve(d: &Value) -> R<String> {
    let (book, shelf, rows) = (at(d, "book")?, at(d, "library")?, items(at(d, "sheets")?)?);
    let applied = yes(d, "applied")?;
    let head = if applied { "옮겼어요" } else { "옮길 시트(아직 안 옮김, --apply 로 옮겨요)" };
    let mut out = vec![format!(
        "## {head}: 원고 #{} {} -> 자료집 #{} {} | {}개",
        text(book, "id")?,
        one_line(at(book, "title")?, 40),
        text(shelf, "id")?,
        one_line(at(shelf, "title")?, 40),
        rows.len()
    )];
    for s in rows {
        let par = at(s, "parent")?;
        out.push(dotted(vec![
            format!("- #{} {}", text(s, "id")?, one_line(at(s, "title")?, 80)),
            sheet_word(get_or(s, "role")?),
            format!("원래 그릇 #{} {}", text(par, "id")?, one_line(at(par, "title")?, 40)),
        ]));
    }
    out.push(match (applied, yes(d, "linked")?) {
        (true, _) => "원고에 자료집을 이었어요".to_owned(),
        (false, true) => "원고에 자료집이 이미 이어져 있어요".to_owned(),
        (false, false) => "옮기면 원고에 자료집도 이어요".to_owned(),
    });
    Ok(out.join("\n"))
}

fn render_find(d: &Value) -> R<String> {
    let rows = items(at(d, "items")?)?;
    let how = if s_of(at(d, "search")?)? == "ranked" { "" } else { " | 낱말로만 찾음" };
    let mut out = vec![format!("## 찾은 글 {}개{how}", rows.len())];
    if rows.is_empty() {
        out.push("없음".to_owned());
    }
    for it in rows {
        out.push(format!("#{} {} | {}곳", text(it, "id")?, one_line(at(it, "title")?, 80), text(it, "hits")?));
        out.push(format!("   {}", one_line(at(it, "text")?, 300)));
    }
    Ok(out.join("\n"))
}

fn pairs_text(rows: &[Value], left: &str, right: &str) -> R<String> {
    Ok(rows.iter().map(|r| Ok(format!("{}:{}", text(r, left)?, text(r, right)?))).collect::<R<Vec<_>>>()?.join(","))
}

/// 찾아 바꾸기의 미리 보기(`/ms/find-exact`). 끝 줄은 그대로 붙여 쓸 `--rows` 다. 너무 긴 글(`big`)은 바꾸지 못해 뺀다.
fn render_replace_preview(d: &Value) -> R<String> {
    let rows = items(at(d, "items")?)?;
    let case = if yes(d, "case")? { " | 대소문자 가림" } else { "" };
    let mut out = vec![format!("## 찾은 곳 {}곳 | 글 {}개{case}", text(d, "hits")?, text(d, "notes")?)];
    if rows.is_empty() {
        out.push("없음".to_owned());
        return Ok(out.join("\n"));
    }
    let mut ok = Vec::new();
    for it in rows {
        let big = yes(it, "big")?;
        out.push(dotted(vec![
            format!("#{} {} (v{})", text(it, "id")?, one_line(at(it, "title")?, 80), text(it, "version")?),
            format!("{}곳", text(it, "hits")?),
            if big { "너무 길어 바꾸지 못함".to_owned() } else { String::new() },
        ]));
        for s in items(get_or(it, "spots")?).unwrap_or_default() {
            let line = format!("{}[{}]{}", str_of(at(s, "before")?), str_of(at(s, "hit")?), str_of(at(s, "after")?));
            out.push(format!("   {}", one_line(&Value::Str(line), 120)));
        }
        if !big {
            ok.push(it.clone());
        }
    }
    if !ok.is_empty() {
        out.push(format!("바꾸려면 같은 명령에 붙여요: --with <바꿀 말> --actor <이름표> --rows {}", pairs_text(&ok, "id", "version")?));
    }
    Ok(out.join("\n"))
}

fn skip_lines(d: &Value) -> R<Vec<String>> {
    let mut out = Vec::new();
    for s in items(at(d, "skipped")?)? {
        let why = match s_of(at(s, "reason")?)? {
            "changed" => "그 사이 고쳐짐",
            "big" => "너무 긺",
            "gone" => "없어짐",
            "none" => "바뀔 곳이 없음",
            other => other,
        };
        out.push(format!("- 건너뜀 #{} {} | {why}", text(s, "id")?, one_line(at(s, "title")?, 80)));
    }
    Ok(out)
}

fn render_replace(d: &Value) -> R<String> {
    let done = items(at(d, "done")?)?;
    let mut out = vec![format!("## 바꿨어요: {}곳 | 글 {}개", text(d, "hits")?, done.len())];
    for r in done {
        out.push(format!(
            "- #{} {} | {}곳 | v{} | 바꾸기 전 글은 스냅샷 #{}",
            text(r, "id")?,
            one_line(at(r, "title")?, 80),
            text(r, "hits")?,
            text(r, "version")?,
            text(r, "snapshot")?
        ));
    }
    out.extend(skip_lines(d)?);
    if !done.is_empty() {
        out.push(format!("되돌리려면: ms replace-undo <원고 id> --actor <이름표> --rows {}", pairs_text(done, "snapshot", "version")?));
    }
    Ok(out.join("\n"))
}

fn render_replace_undo(d: &Value) -> R<String> {
    let done = items(at(d, "done")?)?;
    let mut out = vec![format!("## 되돌렸어요: 글 {}개", done.len())];
    for r in done {
        out.push(format!("- #{} {}", text(r, "id")?, one_line(at(r, "title")?, 80)));
    }
    out.extend(skip_lines(d)?);
    Ok(out.join("\n"))
}

fn daily_head(d: &Value) -> R<String> {
    let target = get_or(d, "target")?;
    let goal = if truthy(target) { format!(" / 목표 {}자", str_of(target)) } else { String::new() };
    Ok(format!("#{} | 오늘 {}자{goal}", text(d, "id")?, text(d, "today")?))
}

/// 하루 쓴 양. 원고 하나면 쓴 날만 날마다 한 줄, 모든 원고면 원고마다 한 줄이다.
fn render_daily(d: &Value) -> R<String> {
    if let Value::List(books) = get_or(d, "items")? {
        let mut out = vec![format!("## 하루 쓴 양 | 원고 {}개", books.len())];
        if books.is_empty() {
            out.push("없음".to_owned());
        }
        for b in books {
            out.push(format!("- {}", daily_head(b)?));
        }
        return Ok(out.join("\n"));
    }
    let mut out = vec![format!("## 하루 쓴 양 {}", daily_head(d)?)];
    for day in items(at(d, "days")?)? {
        if num(at(day, "chars")?)? != 0 {
            out.push(format!("- {} | {}자", text(day, "day")?, text(day, "chars")?));
        }
    }
    if let Value::Dict(notes) = get_or(d, "notes")?
        && !notes.is_empty()
    {
        let per: Vec<String> = notes.iter().map(|(id, n)| format!("#{id} {}자", str_of(n))).collect();
        out.push(format!("오늘 바뀐 글: {}", per.join(", ")));
    }
    Ok(out.join("\n"))
}

fn render_words(d: &Value) -> R<String> {
    let target = get_or(d, "target")?;
    let mut out = vec![
        format!("## 글자 수 #{}", text(d, "id")?),
        format!("이 글: {}단어 | {}자", text(d, "words")?, text(d, "chars")?),
        format!("아래 전체: {}단어 | {}자 | 글 {}개", text(d, "total_words")?, text(d, "total_chars")?, text(d, "docs")?),
    ];
    if truthy(target) {
        out.push(format!("목표: {}단어", str_of(target)));
    }
    // 공백 포함 글자 수는 서버가 줄 때만 있다(마이그레이션 062)
    let with_spaces = get_or(d, "chars_sp")?;
    if !matches!(with_spaces, Value::Null) {
        out[1].push_str(&format!(" | 공백 포함 {}자", str_of(with_spaces)));
    }
    Ok(out.join("\n"))
}

/// 맥락 구역의 글 하나. 머리 줄, 글, 바로 앞 글이면 본문 끝.
fn context_item(key: &str, it: &Value) -> R<Vec<String>> {
    let how = match (key, get_or(it, "link")?, get_or(it, "above")?) {
        ("sheets", Value::Str(k), _) => match (k.as_str(), get_or(it, "via")?) {
            ("library", _) => "자료집에 있음(첫 줄만)",
            ("cast", Value::Str(v)) if v == "above" => "인물 | 위 그릇에 이음",
            ("cast", Value::Str(v)) if v == "book" => "인물 | 원고에 이음",
            ("setting", Value::Str(v)) if v == "above" => "장소 | 위 그릇에 이음",
            ("setting", Value::Str(v)) if v == "book" => "장소 | 원고에 이음",
            (_, Value::Str(v)) if v == "above" => "참조 | 위 그릇에 이음",
            (_, Value::Str(v)) if v == "book" => "참조 | 원고에 이음",
            ("cast", _) => "인물",
            ("setting", _) => "장소",
            _ => "참조",
        },
        ("arcs", _, Value::Bool(true)) => "이 글이 든 그릇",
        _ => "",
    };
    let mut out =
        vec![dotted(vec![format!("#{} {} v{}", text(it, "id")?, one_line(at(it, "title")?, 80), text(it, "version")?), how.to_owned()])];
    if key == "now" {
        let unit = |v: String, word: &str| if v.is_empty() { v } else { format!("{v}{word}") };
        let target = dotted(vec![unit(shown(get_or(it, "target_chars")?), "자"), unit(shown(get_or(it, "target_words")?), "단어")]);
        for (word, v) in [("줄거리", shown(get_or(it, "synopsis")?)), ("노트", shown(get_or(it, "notes")?)), ("목표", target)] {
            if !v.is_empty() {
                out.push(format!("{word}: {v}"));
            }
        }
        if yes(it, "text")? {
            out.push(String::new());
        }
    }
    if yes(it, "text")? {
        out.push(text(it, "text")?);
    }
    if truthy(get_or(it, "tail")?) {
        out.extend(["(본문 끝)".to_owned(), text(it, "tail")?]);
    }
    Ok(out)
}

/// 구역 제목과 글, 맨 끝에 구역별 글자 수와 줄인 구역.
fn render_context(d: &Value) -> R<String> {
    let search = match get_or(d, "search")? {
        Value::Str(s) if s == "keyword_only" => "과거 대목은 낱말로만 찾음",
        _ => "",
    };
    let mut out = vec![dotted(vec![
        format!("## 맥락 #{} v{}", text(d, "id")?, text(d, "version")?),
        text(d, "job")?,
        format!("{}/{}자", text(d, "chars")?, text(d, "budget")?),
        search.to_owned(),
    ])];
    let (mut sizes, mut cut) = (Vec::new(), Vec::new());
    for s in items(at(d, "sections")?)? {
        let (key, title) = (text(s, "key")?, text(s, "title")?);
        out.extend([String::new(), format!("### {title}")]);
        let rows = items(at(s, "items")?)?;
        if rows.is_empty() {
            out.push("없음".to_owned());
        }
        for (n, it) in rows.iter().enumerate() {
            if n > 0 {
                out.push(String::new());
            }
            out.extend(context_item(&key, it)?);
        }
        sizes.push(format!("{title} {}", text(s, "chars")?));
        if yes(s, "cut")? {
            cut.push(title);
        }
    }
    out.extend([String::new(), "---".to_owned(), format!("구역별 글자 수: {}", sizes.join(" | "))]);
    out.push(format!("줄인 구역: {}", if cut.is_empty() { "없음".to_owned() } else { cut.join(", ") }));
    Ok(out.join("\n"))
}

fn snapshot_line(s: &Value) -> R<String> {
    let memo = get_or(s, "memo")?;
    Ok(dotted(vec![
        format!("#{} {}", text(s, "id")?, minute(at(s, "taken_at")?)),
        text(s, "actor")?,
        format!("v{}", text(s, "item_version")?),
        format!("{}단어", text(s, "words")?),
        text(s, "label")?,
        one_line(memo, 120),
    ]))
}

fn piece_lines(d: &Value) -> R<Vec<String>> {
    let mut out = Vec::new();
    for p in items(at(d, "pieces")?)? {
        out.push(String::new());
        out.push(format!("### 조각 {} | {}번째 줄", text(p, "n")?, text(p, "line")?));
        for (mark, key, count) in [("-", "before", "removed"), ("+", "after", "added")] {
            if num(at(p, count)?)? > 0 {
                out.extend(s_of(at(p, key)?)?.split('\n').map(|line| format!("{mark} {line}")));
            }
        }
    }
    Ok(out)
}

fn render_diff(d: &Value) -> R<String> {
    let (from, to) = (at(d, "from")?, at(d, "to")?);
    let other = match get_or(to, "id")? {
        Value::Null => format!("지금 글 v{}", text(to, "item_version")?),
        id => format!("스냅샷 #{}", str_of(id)),
    };
    let n = items(at(d, "pieces")?)?.len();
    let mut out =
        vec![format!("## 스냅샷 #{} -> {other}: {}", text(from, "id")?, if n == 0 { "같아요".to_owned() } else { format!("조각 {n}개") })];
    out.extend(piece_lines(d)?);
    Ok(out.join("\n"))
}

fn proposal_line(p: &Value) -> R<String> {
    let status = match s_of(at(p, "status")?)? {
        "open" => "열림",
        "accepted" => "수락",
        _ => "거절",
    };
    let note = get_or(p, "note")?;
    Ok(dotted(vec![
        format!("제안 #{}", text(p, "id")?),
        status.to_owned(),
        format!("#{} {}", text(p, "item_id")?, text(p, "field")?),
        text(p, "actor")?,
        format!("기준 v{}{}", text(p, "base_version")?, if yes(p, "stale")? && status == "열림" { "(지금과 다름)" } else { "" }),
        minute(at(p, "created_at")?),
        one_line(note, 120),
    ]))
}

fn finding_line(f: &Value) -> R<String> {
    let status = match s_of(at(f, "status")?)? {
        "open" => "열림",
        "fixed" => "고침",
        _ => "넘김",
    };
    let kind = match s_of(at(f, "kind")?)? {
        "setting" => "설정 충돌",
        "time" => "시간 어긋남",
        "voice" => "말투",
        _ => "미회수 복선",
    };
    let against = match get_or(f, "against")? {
        Value::Null => String::new(),
        id => format!("<-> #{} {}", str_of(id), one_line(get_or(f, "against_title")?, 40)),
    };
    Ok(dotted(vec![
        format!("지적 #{}", text(f, "id")?),
        status.to_owned(),
        kind.to_owned(),
        format!("'{}'{}", one_line(at(f, "quote")?, 80), if yes(f, "found")? { "" } else { "(본문에 없음)" }),
        against.trim_end().to_owned(),
        one_line(get_or(f, "note")?, 120),
    ]))
}

fn listed(title: &str, rows: &Value, line: fn(&Value) -> R<String>) -> R<String> {
    let rows = items(rows)?;
    let mut out = vec![format!("## {title} ({})", rows.len())];
    if rows.is_empty() {
        out.push("없음".to_owned());
    }
    for r in rows {
        out.push(format!("- {}", line(r)?));
    }
    Ok(out.join("\n"))
}

pub fn render(name: &str, d: &Value) -> R<String> {
    Ok(match name {
        "ms children" | "ms renumber" => render_children(d)?,
        "ms scene" => render_scene(d)?,
        "ms words" => render_words(d)?,
        "ms tree" => render_tree(d)?,
        "ms books" => render_books(d)?,
        "ms library" => render_library(d)?,
        "ms shelve" => render_shelve(d)?,
        "ms find" => render_find(d)?,
        "ms replace" if matches!(get_or(d, "done")?, Value::List(_)) => render_replace(d)?,
        "ms replace" => render_replace_preview(d)?,
        "ms replace-undo" => render_replace_undo(d)?,
        "ms daily" => render_daily(d)?,
        "ms context" => render_context(d)?,
        "ms add" => {
            let it = at(d, "item")?;
            let head = if yes(d, "replayed")? { "이미 만든 글이에요" } else { "만들었어요" };
            format!("## {head}: #{} {} (v{}) | 그릇 #{}", text(it, "id")?, text(it, "title")?, text(it, "version")?, text(d, "parent")?)
        }
        "ms init" => {
            let mut out = vec!["## 원고 틀".to_owned()];
            for t in items(at(d, "types")?)? {
                out.push(format!("- {} ({}, v{})", text(t, "name")?, text(t, "kind")?, text(t, "version")?));
            }
            out.join("\n")
        }
        "ms move" => match get_or(d, "moved")? {
            Value::List(ids) => {
                format!("## 옮겼어요: {}개 ({})", ids.len(), ids.iter().map(|n| format!("#{}", str_of(n))).collect::<Vec<_>>().join(", "))
            }
            _ => format!(
                "## 옮겼어요: #{} -> 그릇 #{}의 {}번째 (연결 {})",
                text(d, "id")?,
                text(d, "parent")?,
                text(d, "pos")?,
                text(d, "link")?
            ),
        },
        "ms snap" => format!("## 스냅샷을 남겼어요: {}", snapshot_line(d)?),
        "ms snaps" => listed("스냅샷", d, snapshot_line)?,
        "ms snapshot" => {
            let mut out = vec![format!("## 스냅샷 {} | {}", snapshot_line(d)?, text(d, "title")?), String::new(), text(d, "body")?];
            out.extend(pages(d)?);
            out.join("\n")
        }
        "ms diff" => render_diff(d)?,
        "ms restore" => {
            let it = at(d, "item")?;
            if yes(d, "noop")? {
                format!("## 이미 같은 글이에요: #{} v{}", text(it, "id")?, text(it, "version")?)
            } else {
                let snap = text(at(d, "snapshot")?, "id")?;
                format!("## 되돌렸어요: #{} v{} | 되돌리기 전 글은 스냅샷 #{snap}", text(it, "id")?, text(it, "version")?)
            }
        }
        "ms propose" => format!("## 제안을 남겼어요(본문은 그대로): {}", proposal_line(d)?),
        "ms proposals" => listed("제안", d, proposal_line)?,
        "ms proposal" => {
            let mut out = vec![format!("## {}", proposal_line(d)?)];
            out.extend(piece_lines(d)?);
            if let Value::Str(full) = get_or(d, "proposed_text")? {
                out.extend([String::new(), "### 제안 글 전체".to_owned(), full.clone()]);
            }
            out.join("\n")
        }
        "ms accept" => {
            let (it, p) = (at(d, "item")?, at(d, "proposal")?);
            let snap = text(at(d, "snapshot")?, "id")?;
            format!("## 넣었어요: 제안 #{} -> #{} v{} | 넣기 전 글은 스냅샷 #{snap}", text(p, "id")?, text(it, "id")?, text(it, "version")?)
        }
        "ms reject" => format!("## 거절했어요(본문은 그대로): {}", proposal_line(d)?),
        "ms flag" => {
            let same = num(at(d, "same")?)?;
            let more = if same > 0 { format!(" | 이미 있어 건너뜀 {same}") } else { String::new() };
            format!("{}{more}", listed("지적을 올렸어요(본문은 그대로)", at(d, "items")?, finding_line)?)
        }
        "ms findings" => listed("지적", d, finding_line)?,
        _ => return Err(Stop::Crash(format!("모르는 명령: {name}"))),
    })
}
