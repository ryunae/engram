//! 모듈 원고(`manuscript`)의 화면: `/write` 원고 고르기와 `/write/<원고 id>`.

use super::*;

pub(super) fn route(c: &Ctx<'_>, path: &str) -> Option<R<Out>> {
    if path == "/write" {
        return Some(picker(c));
    }
    let root = id_in(path, "/write/")?;
    Some(write_view(c, root))
}

fn picker(c: &Ctx<'_>) -> R<Out> {
    let get = c.get;
    // 진행표의 요약(/ms/books)은 못 읽어도(옛 API 등) 원고 이름은 보인다
    let books = or_on_api(get("/ms/books"), Value::Null)?;
    // 원고마다 오늘 쓴 양과 최근 14일(072 전의 API 면 없다)
    let daily = or_on_api(get("/ms/daily?days=14"), Value::Null)?;
    page(edits::MS_BOOK, pages::write_picker(&get("/projects?all=1")?, &books, &daily, today())?)
}

/// 원고 화면 `/write/<원고 id>`. `at` 은 고른 글(없으면 원고 자체), `view` 는 가운데 모양(`text` 본문, `cards` 카드, `list` 원고 전체 목록)이다.
/// `compare` 는 가운데에 펼 제안이다(비교 화면). 그 글의 제안이어야 한다.
/// `snap` 은 가운데에 펼 스냅샷이다(지금 글과 비교하고 되돌린다). 그 글의 스냅샷이어야 하고 `compare` 와 같이 오지 않는다.
/// `ref` 는 오른쪽 「참조」 칸에 읽기 전용으로 펼 이 원고의 글이다. 다른 글로 가도 주소에 남는다(write.js 가 원고 화면 안의 링크에 실어 준다).
/// `view=read` 는 「이어 보기」다. 고른 글(없으면 원고) 아래의 글을 차례대로 읽기만 한다. `from` 은 이어 볼 첫 글이고 `view=read` 에만 온다.
/// `with` 는 `snap` 과 견줄 같은 글의 다른 스냅샷이다(둘끼리 비교, 읽기만 한다). `snap` 없이 오거나 `snap` 과 같으면 없는 페이지다.
/// 목록 보기에 `q` 와 `body=1` 이 같이 오면 본문 검색이다(`/ms/find`). 표에는 그 단어가 나온 글만 남는다.
/// `more=1` 은 본문 검색을 200건까지 받는다(「더 보기」).
/// 목록 보기에 `find` 가 오면 정확히 찾기다(`/ms/find-exact`, 글자 그대로, 자르지 않는다). `to` 는 바꿀 말(미리 보기), `case=1` 은 대소문자 구분이다.
/// 원고(틀 「원고」의 프로젝트)가 아니거나 고른 글이 이 원고 아래가 아니면 없는 페이지다.
fn write_view(c: &Ctx<'_>, root: &str) -> R<Out> {
    let (get, qs) = (c.get, c.qs);
    let chosen = first(qs, "at").unwrap_or(root);
    let mut view = first(qs, "view").unwrap_or("");
    let compare = first(qs, "compare");
    // 자료 서랍에서 펼친 시트. 그 본문을 같이 읽어 서랍에 그린다(write.js 가 이 주소를 읽어 그 칸만 가져간다)
    let sheet = first(qs, "sheet");
    let snap = first(qs, "snap");
    let with = first(qs, "with");
    // 오른쪽 「참조」 칸에 읽기 전용으로 펼 글. 이 원고의 글이어야 한다
    let refer = first(qs, "ref");
    // 「이어 보기」에서 이어 볼 첫 글(「더 보기」)
    let read_from = first(qs, "from");
    let id_like = |s: &str| (1..=18).contains(&s.len()) && all_digits(s);
    // 목록 보기의 정확히 찾기와 찾아 바꾸기 미리 보기. 찾을 말은 글자 그대로라 앞뒤 빈칸을 자르지 않는다. 이것이 오면 본문 검색(q)은 쉰다
    let exact = first(qs, "find").filter(|t| !t.is_empty());
    let swap = first(qs, "to").unwrap_or("");
    let cased = first(qs, "case");
    let more = first(qs, "more");
    let term =
        first(qs, "q").map(str::trim).filter(|t| !t.is_empty() && view == "list" && first(qs, "body") == Some("1") && exact.is_none());
    let long = |t: &str| t.chars().count() > edits::REPLACE_CHARS || t.contains(['\n', '\r']);
    if !id_like(chosen)
        || term.is_some_and(|t| t.chars().count() > 100)
        || exact.is_some_and(|t| view != "list" || long(t))
        || (exact.is_none() && (!swap.is_empty() || cased.is_some()))
        || long(swap)
        || cased.is_some_and(|c| c != "1")
        || more.is_some_and(|m| m != "1" || term.is_none())
        || !matches!(view, "" | "text" | "cards" | "list" | "read")
        || refer.is_some_and(|p| !id_like(p) || p.starts_with('0'))
        || read_from.is_some_and(|p| !id_like(p) || view != "read")
        || (view == "read" && (compare.is_some() || snap.is_some()))
        || compare.is_some_and(|p| !id_like(p) || chosen == root)
        || sheet.is_some_and(|p| !id_like(p))
        || snap.is_some_and(|p| !id_like(p) || chosen == root || compare.is_some())
        || with.is_some_and(|p| !id_like(p) || p.starts_with('0') || snap.is_none_or(|s| s == p || s.starts_with('0')))
    {
        return missing();
    }
    let kids = |id: &str| format!("/ms/children?id={id}");
    let (book, top) = (format!("/item?id={root}"), kids(root));
    let first_got = fetch_concurrently(jobs!["book" => || get(&book), "top" => || get(&top)])?;
    let book = at(&first_got, "book")?;
    // 자료집(틀 「자료집」)도 원고 화면으로 연다. 시트를 고치고 더하고 차례를 바꾸는 곳이다
    let shelf = is(crate::v::get(book, "type")?, edits::MS_SHELF);
    if !is(at(book, "kind")?, "project") || !(shelf || is(crate::v::get(book, "type")?, edits::MS_BOOK)) {
        return missing();
    }
    // 고른 글에서 원고까지 위로 올라간다
    // ponytail: 위로 한 칸씩 읽는다(깊이만큼 요청). 깊은 원고가 느려지면 /ms/scene 이 조상 줄을 같이 주게 한다
    let (mut path, mut scene) = (Vec::new(), Value::Null);
    if chosen != root {
        let mut cur = chosen.to_owned();
        loop {
            if path.len() == 8 {
                return missing();
            }
            let s = get(&format!("/ms/scene?id={cur}"))?;
            let up = at(&s, "parent")?.clone();
            if path.is_empty() {
                scene = s;
            }
            path.push(cur);
            if matches!(up, Value::Null) {
                return missing();
            }
            cur = str_of(at(&up, "id")?);
            if is(at(&up, "kind")?, "project") {
                if cur != root {
                    return missing();
                }
                break;
            }
        }
    }
    // 차례는 맨 위 폴더의 한 칸 아래와, 고른 글까지 가는 길만 편다
    // ponytail: 나무 전체가 아니다. 다른 장의 장면까지 한 번에 보려면 나무를 통째로 주는 읽기(/ms/tree)를 API 에 더한다
    let mut open: Vec<String> = items(at(at(&first_got, "top")?, "items")?)?.iter().map(|r| Ok(str_of(at(r, "id")?))).collect::<R<_>>()?;
    // 자료집의 맨 위는 그릇이 아니라 시트다. 시트마다 아래를 읽지 않는다(수십 장이면 그만큼 요청이 된다)
    if shelf {
        open.clear();
    }
    open.extend(path.iter().filter(|p| !open.contains(p)).cloned().collect::<Vec<_>>());
    // 나무 전체. 「목록」 보기와 옮기기 창(모든 장·폴더)이 쓴다. 이 읽기가 없는 API(064 전)면 둘 다 예전 모양이다
    // ponytail: 부를 때마다 모든 글의 글자 수를 다시 센다. 느려지면 글자 수를 저장해 두거나 목록·옮기기를 열 때만 읽는다
    let mut all =
        jobs!["types" => move || note_schemas(get), "tree" => move || or_on_api(get(&format!("/ms/tree?id={root}")), Value::Null)];
    for id in &open {
        all.extend(jobs![id => move || get(&kids(id))]);
    }
    if chosen != root {
        all.extend(jobs!["proposals" => move || get(&format!("/ms/proposals?id={chosen}")),
                         "snapshots" => move || or_on_api(get(&format!("/ms/snapshots?id={chosen}")), Value::Null),
                         // 지적(073 전의 API 면 칸이 없다)
                         "findings" => move || or_on_api(get(&format!("/ms/findings?id={chosen}")), Value::Null)]);
        // 「맡기기」: /ai 에서 정한 원고 담당과 이 글에 맡긴 마지막 일. AI 담당 모듈이 빌드에 없거나 꺼졌으면 읽지 않고 칸도 없다(080 전의 API 도 같다)
        if cfg!(feature = "agent") && c.ops.modules.is_on("agent") {
            all.extend(jobs!["assign" => move || or_on_api(get("/agent/assign"), Value::Null),
                             "aijobs" => move || or_on_api(get(&format!("/agent/jobs?module=manuscript&target={chosen}&limit=1")), Value::Null)]);
        }
    }
    // 자료 서랍: 이 원고가 이은 자료집과 시트(065 전의 API 면 서랍이 없다), 이을 수 있는 자료집(틀 「자료집」의 프로젝트)
    if !shelf {
        all.extend(jobs!["library" => move || or_on_api(get(&format!("/ms/library?id={chosen}")), Value::Null),
                         "projects" => move || or_on_api(get("/projects?all=1"), Value::Null)]);
    }
    // 오늘 쓴 양과 하루 목표(072 전의 API 면 없다). 오늘 글자 수가 달라진 글마다의 값이 같이 온다
    if !shelf {
        all.extend(jobs!["daily" => move || or_on_api(get(&format!("/ms/daily?id={root}&days=1")), Value::Null)]);
    }
    if let Some(p) = sheet {
        all.extend(jobs!["sheet" => move || or_on_api(get(&format!("/item?id={p}")), Value::Null)]);
    }
    if let Some(p) = compare {
        all.extend(jobs!["compare" => move || get(&format!("/ms/proposal?id={p}&full=1"))]);
    }
    // 스냅샷 비교. 다른 줄은 API 가 세고(`/ms/snapshot/compare`), 같은 줄을 사이에 그리려고 스냅샷의 글도 읽는다
    // `with` 가 있으면 두 스냅샷끼리다. 먼저 남긴 것(번호가 작은 것)을 왼쪽에 둔다. 다른 글의 스냅샷이면 API 가 404 다
    if let Some(p) = snap {
        let (left, right) = match with {
            Some(o) if (o.len(), o) < (p.len(), p) => (o, Some(p)),
            o => (p, o),
        };
        let cmp = right.map_or_else(|| format!("/ms/snapshot/compare?id={left}"), |r| format!("/ms/snapshot/compare?id={left}&with={r}"));
        all.extend(jobs!["snap" => move || get(&cmp),
                         "snap_body" => move || get(&format!("/ms/snapshot?id={left}"))]);
    }
    // 본문 검색. API 가 거절하면(물음표뿐인 말 등) 찾은 글이 없는 것으로 그린다
    if let Some(t) = term {
        let none = || Value::dict([("search", Value::str("none")), ("items", Value::List(Vec::new()))]);
        let limit = if more.is_some() { "200" } else { "50" };
        all.extend(
            jobs!["find" => move || or_on_api(get(&format!("/ms/find?{}", urlencode(&[("id", root), ("q", t), ("limit", limit)]))), none())],
        );
    }
    // 정확히 찾기. API 가 거절하면(빈칸뿐인 말 등) 찾은 글이 없는 것으로 그린다
    if let Some(t) = exact {
        let none = || Value::dict([("items", Value::List(Vec::new())), ("notes", Value::int(0)), ("hits", Value::int(0))]);
        let mut pairs = vec![("id", root), ("q", t)];
        if cased.is_some() {
            pairs.push(("case", "1"));
        }
        all.extend(jobs!["exact" => move || or_on_api(get(&format!("/ms/find-exact?{}", urlencode(&pairs))), none())]);
    }
    let Value::Dict(mut got) = fetch_concurrently(all)? else { return Err(crash("TypeError: dict")) };
    let types = got.shift_remove("types").unwrap_or(Value::Null);
    let proposals = got.shift_remove("proposals").unwrap_or(Value::Null);
    let compare = got.shift_remove("compare").unwrap_or(Value::Null);
    if truthy(&compare) && str_of(at(&compare, "item_id")?) != chosen {
        return missing();
    }
    let snapshots = got.shift_remove("snapshots").unwrap_or(Value::Null);
    let mut shown_snap = got.shift_remove("snap").unwrap_or(Value::Null);
    let snap_body = got.shift_remove("snap_body").unwrap_or(Value::Null);
    if let Value::Dict(m) = &mut shown_snap {
        if str_of(at(at(&Value::Dict(m.clone()), "from")?, "item_id")?) != chosen {
            return missing();
        }
        // 쪽으로 나뉜 긴 스냅샷은 다른 줄만 보인다
        if crate::v::num(at(&snap_body, "body_parts")?)? == 1 {
            m.insert("before_text".to_owned(), at(&snap_body, "body")?.clone());
        }
        m.insert("picked".to_owned(), snap.map_or(Value::Null, Value::str));
    }
    let library = got.shift_remove("library").unwrap_or(Value::Null);
    let projects = got.shift_remove("projects").unwrap_or(Value::Null);
    let mut open_sheet = got.shift_remove("sheet").unwrap_or(Value::Null);
    if truthy(&open_sheet)
        && let Some(p) = sheet
        && let Some(whole) = joined_note(get, p, &open_sheet)?
    {
        open_sheet = whole;
    }
    let daily = got.shift_remove("daily").unwrap_or(Value::Null);
    let findings = got.shift_remove("findings").unwrap_or(Value::Null);
    let assign = got.shift_remove("assign").unwrap_or(Value::Null);
    let aijobs = got.shift_remove("aijobs").unwrap_or(Value::Null);
    let tree = got.shift_remove("tree").unwrap_or(Value::Null);
    let found = got.shift_remove("find").unwrap_or(Value::Null);
    let exact_found = got.shift_remove("exact").unwrap_or(Value::Null);
    if matches!(view, "list" | "read") && !truthy(&tree) {
        view = "";
    }
    // 참조 칸: 이 원고의 글 하나를 본문과 함께 읽는다(읽기뿐). 나무에 없는 글이면 없는 페이지다.
    // `ref_prev` 는 고른 글의 앞 글(차례에서 바로 앞의, 본문이 있는 원고 글)이다. 「앞 글」 단추가 쓴다
    let (mut shown_ref, mut ref_prev) = (Value::Null, Value::Null);
    if truthy(&tree) && !shelf {
        let rows = items(at(&tree, "items")?)?;
        if let Some(p) = refer {
            let mut row = None;
            for r in rows {
                if str_of(at(r, "id")?) == p {
                    row = Some(r);
                }
            }
            let Some(row) = row else { return missing() };
            shown_ref = Value::dict([
                ("id", Value::str(p)),
                ("title", Value::Str(crate::compile::heading(row)?)),
                ("chars", crate::v::get(row, "chars_sp")?.clone()),
                ("body", crate::compile::body(get, p)?),
            ]);
        }
        if chosen != root {
            let mut last = None;
            for r in crate::compile::kept(rows, None)?.unwrap_or_default() {
                let id = str_of(at(r, "id")?);
                if id == chosen {
                    break;
                }
                if truthy(crate::v::get(r, "chars_sp")?) && num(at(r, "chars_sp")?)? > 0 {
                    last = Some(id);
                }
            }
            ref_prev = last.map_or(Value::Null, Value::Str);
        }
    } else if refer.is_some() {
        return missing();
    }
    // 이어 보기: 고른 글 아래의 글을 차례대로 읽는다(받기와 같은 글, `compile::reading`). 자료집은 시트뿐이라 없다
    let read = if view == "read" && !shelf {
        match crate::compile::reading(get, &tree, (chosen != root).then_some(chosen), read_from)? {
            Some(r) => r,
            None => return missing(),
        }
    } else {
        Value::Null
    };
    got.insert(root.to_owned(), at(&first_got, "top")?.clone());
    // 그릇(아래에 글이 든 것)과 원고의 합계. `/ms/children` 의 줄에는 자기 글의 수만 있어 그릇마다 `/ms/words` 를 읽는다
    // ponytail: 보이는 그릇 수만큼 요청한다(60개까지). 느려지면 `/ms/children` 이 줄마다 합계를 같이 주게 한다(마이그레이션)
    let mut holders = vec![root.to_owned()];
    for level in got.values() {
        for r in items(at(level, "items")?)? {
            if num(at(r, "kids")?)? > 0 && !is(at(r, "status")?, "cancelled") && holders.len() < 60 {
                holders.push(str_of(at(r, "id")?));
            }
        }
    }
    let mut sums = Vec::new();
    for id in &holders {
        sums.extend(jobs![id => move || get(&format!("/ms/words?id={id}"))]);
    }
    let totals = fetch_concurrently(sums)?;
    if let Value::Dict(s) = &mut scene
        && let Some(whole) = joined_note(get, chosen, at(&Value::Dict(s.clone()), "item")?)?
    {
        s.insert("item".to_owned(), whole);
    }
    path.reverse();
    let data = Value::dict([
        ("root", Value::str(root)),
        ("at", Value::str(chosen)),
        ("view", Value::str(view)),
        ("path", Value::List(path.into_iter().map(Value::Str).collect())),
        ("levels", Value::Dict(got)),
        ("totals", totals),
        ("scene", scene),
        ("types", types),
        ("proposals", proposals),
        ("compare", compare),
        ("snapshots", snapshots),
        ("snap", shown_snap),
        ("tree", tree),
        ("shelf", Value::Bool(shelf)),
        ("library", library),
        ("projects", projects),
        ("sheet", open_sheet),
        ("q", Value::str(term.unwrap_or(""))),
        ("find", found),
        ("more", Value::Bool(more.is_some())),
        ("exact", exact_found),
        ("xfind", Value::str(exact.unwrap_or(""))),
        ("xwith", Value::str(swap)),
        ("xcase", Value::Bool(cased.is_some())),
        ("read", read),
        ("refer", shown_ref),
        ("daily", daily),
        ("findings", findings),
        ("assign", assign),
        ("aijobs", aijobs),
        ("book", book.clone()),
        ("ref_prev", ref_prev),
    ]);
    let (title, body) = pages::write_page(&data)?;
    // 목록 보기는 거르고 고르는 화면이라 1분 새로 고침을 쉰다(옮기거나 바꾼 뒤에는 wlist.js 가 바로 다시 읽는다).
    // 이어 보기는 긴 글을 읽는 화면이라 쉰다(읽던 자리가 흔들리지 않게, 본문 수십 개를 분마다 다시 읽지 않게)
    Ok(Out::Page(Drawn { code: 200, title, body, refresh: !matches!(view, "list" | "read"), edit: true, here: None, write: true }))
}
