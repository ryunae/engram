//! 노트 목록 읽기(`/notes`). 내용과 그리기는 `crate::note_list` 다.
//!
//! - 줄: API `GET /items?kind=note`(`core.note_list`)를 200개씩 이어 받는다(`offset`). 쓴 사람은 `by`(내 글)·`not_by`(봇 글),
//!   정렬 `sort`, 태그 `tag`(여럿이면 모두 단 것), 찾기 `q`, 거르기 `area`·`project`(0 은 정리 안 됨)·`type`·`from`·`to` 다.
//!   답의 `tags`(지금 목록의 태그 수)로 태그 칩을 세운다. 잘못 건 거르기(400, 409)는 빈 목록이다.
//! - 고르기와 최근: `GET /note_tree?day=오늘&who=`(옛 화면 나무의 재료). 영역·프로젝트·틀 고르기, 정리 안 됨, 오늘 노트, 최근 연
//!   노트다. 못 읽으면 고르기는 지금 건 값만이고 최근 노트 묶음은 없다.
//! - 끊긴 링크: 거르지 않은 목록에서만 `GET /dangling?limit=100` 과 `GET /section_refs`(옛 화면과 같다). 못 읽으면 없다.

use engram_core::json::Value;
use engram_core::py::quote_plus;
use indexmap::IndexMap;
use jiff::civil::Date;

use crate::Web;
use crate::actions::find;
use crate::api::{ApiFail, bearer};
use crate::doc::{Block, Doc, Group, Kind, Row, Section, Style, Tab, You};
use crate::guard::Caller;
use crate::ledger::Choice;
use crate::note_list::{self, Ask, Broken, CHUNK, Filter, MAX, NoteList, PATH, QUERY_MAX, SORTS, STEP, TAG_MAX, TAGS_MAX, WHO};
use crate::views::item::{JOIN_PARTS, PREFIX, digits};
use crate::{role, words};

fn get<'a>(v: &'a Value, k: &str) -> Option<&'a Value> {
    match v {
        Value::Dict(m) => m.get(k),
        _ => None,
    }
}

fn s<'a>(v: &'a Value, k: &str) -> &'a str {
    match get(v, k) {
        Some(Value::Str(x)) => x,
        _ => "",
    }
}

fn int(v: &Value, k: &str) -> Option<String> {
    match get(v, k) {
        Some(Value::Int(n)) => Some(n.clone()),
        _ => None,
    }
}

fn n(v: &Value, k: &str) -> usize {
    int(v, k).and_then(|x| x.parse().ok()).unwrap_or(0)
}

fn list<'a>(v: &'a Value, k: &str) -> &'a [Value] {
    match get(v, k) {
        Some(Value::List(l)) => l,
        _ => &[],
    }
}

/// 숫자 번호(1~18자리).
fn id_ok(v: &str) -> bool {
    !v.is_empty() && v.len() <= 18 && digits(v)
}

/// 주소를 읽는다. 찾는 말이 너무 길면 None. 모르는 값(쓴 사람, 정렬, 번호 모양이 아닌 영역 등)은 빼고 읽는다(옛 북마크).
pub fn ask_of(qs: &IndexMap<String, Vec<String>>) -> Option<Ask> {
    let one = |k: &str| qs.get(k).and_then(|v| v.first()).map_or("", |s| s.trim());
    let q = one("q");
    if q.chars().count() > QUERY_MAX {
        return None;
    }
    let who = WHO.iter().map(|(c, _)| *c).find(|c| !c.is_empty() && *c == one("who")).unwrap_or("");
    // 찾지 않을 때의 만든 순은 기본이다
    let sort = SORTS.iter().map(|(c, _)| *c).find(|c| *c == one("sort")).filter(|c| *c != "made" || !q.is_empty());
    let mut tags: Vec<String> = Vec::new();
    for t in qs.get("tag").into_iter().flatten().map(|t| t.trim()) {
        if !t.is_empty() && t.chars().count() <= TAG_MAX && !tags.iter().any(|x| x == t) && tags.len() < TAGS_MAX {
            tags.push(t.to_owned());
        }
    }
    let typ = one("type");
    let mut bad_day = false;
    let mut day = |k: &str| {
        let v = one(k);
        match note_list::day_of(v) {
            Some(_) => v.to_owned(),
            None => {
                bad_day |= !v.is_empty();
                String::new()
            }
        }
    };
    let (mut from, mut to) = (day("from"), day("to"));
    // 거꾸로 적은 기간은 바로 놓는다(옛 화면과 같다)
    if !from.is_empty() && !to.is_empty() && from > to {
        std::mem::swap(&mut from, &mut to);
    }
    let n = one("n").parse::<usize>().unwrap_or(STEP).clamp(STEP, MAX).div_ceil(STEP) * STEP;
    Some(Ask {
        q: q.to_owned(),
        who,
        sort,
        tags,
        area: Some(one("area")).filter(|a| id_ok(a)).unwrap_or("").to_owned(),
        project: Some(one("project")).filter(|p| id_ok(p)).unwrap_or("").to_owned(),
        typ: if typ.chars().count() <= 64 { typ.to_owned() } else { String::new() },
        from,
        to,
        n,
        bad_day,
    })
}

fn today_of(web: &Web) -> Date {
    web.clock.now().to_zoned_datetime(web.cfg.tz.clone()).date()
}

/// API 주소(줄 수와 offset 은 뺀 것).
fn api_path(ask: &Ask, owner: Option<&str>) -> String {
    let mut p = String::from("/items?kind=note");
    if !ask.q.is_empty() {
        p.push_str(&format!("&q={}", quote_plus(&ask.q)));
    }
    for t in &ask.tags {
        p.push_str(&format!("&tag={}", quote_plus(t)));
    }
    if let Some(s) = ask.sort {
        p.push_str(&format!("&sort={s}"));
    }
    match (ask.who, owner) {
        ("", Some(o)) => p.push_str(&format!("&by={}", quote_plus(o))),
        ("bot", Some(o)) => p.push_str(&format!("&not_by={}", quote_plus(o))),
        _ => {}
    }
    for (k, v) in [("area", &ask.area), ("project", &ask.project), ("type", &ask.typ), ("from", &ask.from), ("to", &ask.to)] {
        if !v.is_empty() {
            p.push_str(&format!("&{k}={}", quote_plus(v)));
        }
    }
    p
}

/// 지금 목록: 노트 수, 태그 수, 줄(`want` 개까지). 잘못 건 거르기는 빈 목록이다.
async fn note_rows(web: &Web, b: Option<String>, path: &str, want: usize) -> Result<(usize, Vec<(String, usize)>, Vec<Value>), ApiFail> {
    let mut rows: Vec<Value> = Vec::new();
    let (mut total, mut tags) = (0, Vec::new());
    loop {
        let ask = CHUNK.min(want - rows.len());
        let mut p = format!("{path}&limit={ask}");
        if !rows.is_empty() {
            p.push_str(&format!("&offset={}", rows.len()));
        }
        let got = match web.api.get(b.clone(), p).await {
            Ok(v) => v,
            Err(ApiFail::Refused(400 | 409, _)) => return Ok((0, Vec::new(), Vec::new())),
            Err(e) => return Err(e),
        };
        if rows.is_empty() {
            total = n(&got, "total");
            tags = list(&got, "tags").iter().map(|t| (s(t, "tag").to_owned(), n(t, "n"))).filter(|(t, _)| !t.is_empty()).collect();
        }
        let part = list(&got, "items");
        let k = part.len();
        rows.extend(part.iter().cloned());
        if k < ask || rows.len() >= want || rows.len() >= total {
            break;
        }
    }
    Ok((total, tags, rows))
}

/// 날짜 이름(올해면 달과 날, 아니면 해까지).
fn day_text(v: &str, today: Date) -> Option<String> {
    let d: Date = v.get(..10)?.parse().ok()?;
    Some(words::date_short(d, today.year()))
}

/// 노트 한 줄: 제목, 쓴 봇, 그날(없으면 「날짜 없음」), 정렬에 쓴 값(연결 수, 고친 날), 태그, 발췌.
/// 링크에 이 목록(`ask`)을 실어 노트 화면이 왼쪽 칸(넓은 화면)에 같은 목록을 다시 읽는다.
fn note_row(web: &Web, x: &Value, today: Date, ask: &Ask) -> Option<Row> {
    let id = int(x, "id")?;
    let title = s(x, "title");
    let mut r = Row::new(Kind::Note, title);
    r.who = crate::views::proposal::who_of(web, Some(s(x, "created_by")));
    r.meta.push(day_text(s(x, "day"), today).unwrap_or_else(|| words::NOTES_NO_DAY.to_owned()));
    if let Some(l) = int(x, "links") {
        r.meta.push(words::notes_links(l.parse().unwrap_or(0)));
    }
    if let Some(d) = s(x, "edited_at").parse::<jiff::Timestamp>().ok().map(|t| t.to_zoned_datetime(web.cfg.tz.clone()).date()) {
        r.meta.push(words::notes_edited(&words::date_short(d, today.year())));
    }
    let tags: Vec<String> =
        list(x, "tags").iter().filter_map(|t| if let Value::Str(t) = t { Some(format!("#{t}")) } else { None }).collect();
    if !tags.is_empty() {
        r.meta.push(tags.join(" "));
    }
    let ex = s(x, "excerpt").trim();
    if !ex.is_empty() && ex != title.trim() {
        r.body = Some(words::clip(ex, 160));
    }
    r.href = Some(ask.note_href(&id));
    r.id = Some(id);
    Some(r)
}

/// 최근 연 노트와 오늘 노트 한 줄(번호와 제목만). 링크에는 지금 목록을 싣는다.
fn short_row(x: &Value, ask: &Ask) -> Option<Row> {
    let id = int(x, "id")?;
    let mut r = Row::new(Kind::Note, s(x, "title"));
    r.href = Some(ask.note_href(&id));
    r.id = Some(id);
    Some(r)
}

/// 노트 화면 주소의 `in` 값들(`이름:값`, 기본 목록은 `all`)을 목록 물음으로 읽는다. 값이 없으면 없다.
/// 모르는 이름과 값은 `/notes` 주소처럼 빼고 읽는다.
pub fn ask_of_in(ins: &[String]) -> Option<Ask> {
    if ins.is_empty() {
        return None;
    }
    let mut qs: IndexMap<String, Vec<String>> = IndexMap::new();
    for (k, v) in ins.iter().filter_map(|x| x.split_once(':')) {
        qs.entry(k.to_owned()).or_default().push(v.to_owned());
    }
    ask_of(&qs)
}

/// 노트 화면 왼쪽 칸의 목록: 주소의 `in` 값들, 없으면 마지막으로 노트를 연 목록(쿠키), 그것도 없으면 기본 목록.
pub fn side_ask(ins: &[String], headers: &axum::http::HeaderMap) -> Ask {
    let kept = || {
        let c = crate::seat::cookie(headers, note_list::IN_COOKIE)?;
        ask_of_in(engram_core::url::parse_qs(c).get(note_list::IN)?)
    };
    ask_of_in(ins).or_else(kept).unwrap_or_else(|| ask_of(&IndexMap::new()).unwrap_or_default())
}

/// 마지막으로 노트를 연 목록을 담는 쿠키(`in` 값들). 노트 화면에만 보내고 브라우저를 닫으면 사라진다. 너무 길면 담지 않는다.
pub fn in_cookie(ins: &[String], door: crate::guard::Door) -> Option<String> {
    let v = note_list::in_query(ins);
    let secure = if door == crate::guard::Door::Served { "; Secure" } else { "" };
    (!ins.is_empty() && v.len() <= note_list::IN_COOKIE_MAX)
        .then(|| format!("{}={v}; Path={}; HttpOnly; SameSite=Strict{secure}", note_list::IN_COOKIE, PREFIX.trim_end_matches('/')))
}

/// 넓은 화면(1200 이상) 노트 화면의 왼쪽 칸: 그 노트를 연 목록의 앞 50줄. 고른 노트 줄에 표시를 단다.
/// 줄은 목록 화면과 같되 발췌는 뺀다(좁은 칸). 「n개 더」는 그 목록 화면으로 간다. 목록을 못 읽으면 없다.
pub async fn side(web: &Web, who: &Caller, ask: &Ask, id: &str) -> Option<Section> {
    let b = bearer(who, || web.cfg.owner_token());
    let owner = web.cfg.owner.as_deref();
    let ask = if owner.is_some() { ask.fresh() } else { Ask { who: "all", ..ask.fresh() } };
    let today = today_of(web);
    let (total, _, got) = note_rows(web, b, &api_path(&ask, owner), STEP).await.ok()?;
    let rows: Vec<Row> = got
        .iter()
        .filter_map(|x| note_row(web, x, today, &ask))
        .map(|mut r| {
            r.body = None;
            r.sel = r.id.as_deref() == Some(id);
            r
        })
        .collect();
    let more = total.saturating_sub(rows.len());
    Some(Section {
        role: role::SEC_NOTES,
        title: words::NOTES_TITLE,
        note: None,
        style: Style::List,
        empty: if ask.plain() && ask.who.is_empty() { words::NOTES_EMPTY } else { words::NOTES_EMPTY_FOUND },
        groups: vec![Group { label: None, rows }],
        more,
        next: None,
        more_href: (more > 0).then(|| Ask { n: STEP * 2, ..ask.clone() }.href()),
    })
}

/// 거르기 고르기. 영역은 큰 영역 다음에 그 작은 영역(「큰 > 작은」), 프로젝트는 정리 안 됨이 맨 앞이다.
/// 지금 건 값이 목록에 없으면(노트가 없는 곳, 끝난 프로젝트) 그 값 그대로 한 줄을 더해 골라 둔다.
fn filter_of(ask: &Ask, tree: &Value) -> Filter {
    let one = |opts: Vec<(String, String)>| vec![Choice { label: "", opts }];
    let with_now = |mut opts: Vec<(String, String)>, now: &str| {
        if !now.is_empty() && !opts.iter().any(|(v, _)| v == now) {
            opts.push((now.to_owned(), now.to_owned()));
        }
        opts
    };
    let areas = list(tree, "areas");
    let name_of = |id: &str| areas.iter().find(|a| int(a, "id").as_deref() == Some(id)).map(|a| s(a, "name").to_owned());
    let mut area_opts: Vec<(String, String)> = Vec::new();
    for a in areas {
        let Some(id) = int(a, "id") else { continue };
        let parent = int(a, "parent_id").filter(|p| name_of(p).is_some());
        if parent.is_some() {
            continue;
        }
        area_opts.push((id.clone(), s(a, "name").to_owned()));
        for c in areas.iter().filter(|c| int(c, "parent_id").as_deref() == Some(id.as_str())) {
            if let Some(cid) = int(c, "id") {
                area_opts.push((cid, format!("{} > {}", s(a, "name"), s(c, "name"))));
            }
        }
    }
    let mut project_opts: Vec<(String, String)> = Vec::new();
    if n(tree, "loose") > 0 || ask.project == "0" {
        project_opts.push(("0".to_owned(), words::NOTES_LOOSE.to_owned()));
    }
    project_opts.extend(list(tree, "projects").iter().filter_map(|p| Some((int(p, "id")?, s(p, "name").to_owned()))));
    let type_opts: Vec<(String, String)> =
        list(tree, "types").iter().map(|t| s(t, "name")).filter(|t| !t.is_empty()).map(|t| (t.to_owned(), t.to_owned())).collect();
    let narrowed = !(ask.area.is_empty() && ask.project.is_empty() && ask.typ.is_empty() && ask.from.is_empty() && ask.to.is_empty());
    Filter {
        areas: one(with_now(area_opts, &ask.area)),
        projects: one(with_now(project_opts, &ask.project)),
        types: one(with_now(type_opts, &ask.typ)),
        area: ask.area.clone(),
        project: ask.project.clone(),
        typ: ask.typ.clone(),
        from: ask.from.clone(),
        to: ask.to.clone(),
        keep: ask.keep_for_filter(),
        clear: narrowed.then(|| {
            Ask { area: String::new(), project: String::new(), typ: String::new(), from: String::new(), to: String::new(), ..ask.fresh() }
                .href()
        }),
    }
}

/// 끊긴 링크: 없는 이름(`/dangling`)과, 노트는 있는데 절이 없는 `[[노트#절]]`(`/section_refs`). 둘 중 하나라도 못 읽으면 없다.
async fn broken(web: &Web, b: Option<String>) -> Vec<Broken> {
    let (names, refs) = tokio::join!(web.api.get(b.clone(), "/dangling?limit=100".to_owned()), web.api.get(b, "/section_refs".to_owned()));
    let (Ok(Value::List(names)), Ok(refs)) = (names, refs) else { return Vec::new() };
    let callers = |r: &Value| -> Vec<(String, String)> {
        list(r, "items").iter().filter_map(|c| Some((s(c, "title").to_owned(), format!("{PREFIX}{}", int(c, "id")?)))).collect()
    };
    let mut out: Vec<Broken> = names
        .iter()
        .filter_map(|r| {
            let name = s(r, "name");
            if name.is_empty() {
                return None;
            }
            // `#번호` 는 글자만이다(없는 이름 새 노트로 보내지 않는다)
            let hash_id = name.strip_prefix('#').is_some_and(id_ok);
            let href = match int(r, "target") {
                Some(t) => Some(format!("{PREFIX}{t}")),
                None if hash_id => None,
                None => Some(format!("/open?name={}", quote_plus(name))),
            };
            Some(Broken { name: name.to_owned(), href, n: n(r, "n"), callers: callers(r) })
        })
        .collect();
    out.extend(missing_sections(&refs));
    out
}

/// `[[노트#절]]` 가운데 대상 노트의 어느 쪽에도 그 절 제목이 없는 것(옛 화면 `missing_sections` 와 같다).
/// 쪽은 항목 화면과 같이 나눈다: 노트이고 `JOIN_PARTS` 쪽까지면 이어 붙인 한 본문, 아니면 화면 쪽 경계(`seam_pages`)로.
fn missing_sections(got: &Value) -> Vec<Broken> {
    let mut ids: IndexMap<String, IndexMap<String, usize>> = IndexMap::new();
    for t in list(got, "targets") {
        let Some(id) = int(t, "id") else { continue };
        let pages: Vec<String> =
            list(t, "body_pages").iter().map(|p| if let Value::Str(x) = p { x.clone() } else { String::new() }).collect();
        let note = s(t, "kind") == "note";
        let pages = if note && pages.len() <= JOIN_PARTS as usize { vec![pages.concat()] } else { engram_mdhtml::seam_pages(&pages) };
        ids.insert(id, engram_mdhtml::page_heads(&pages, note.then_some(s(t, "title"))));
    }
    let mut groups: IndexMap<(String, String), Vec<(String, String)>> = IndexMap::new();
    for r in list(got, "refs") {
        let (Some(target), Some(caller)) = (int(r, "target"), int(r, "id")) else { continue };
        let aim = s(r, "ref");
        let Some(frag) = engram_mdhtml::heading_frag(aim) else { continue };
        if ids.get(&target).is_none_or(|have| have.contains_key(&frag)) {
            continue;
        }
        groups.entry((target, aim.to_owned())).or_default().push((s(r, "title").to_owned(), format!("{PREFIX}{caller}")));
    }
    let mut groups: Vec<_> = groups.into_iter().collect();
    groups.sort_by(|((_, a), x), ((_, b), y)| y.len().cmp(&x.len()).then_with(|| a.cmp(b)));
    groups
        .into_iter()
        .take(100)
        .map(|((target, name), mut callers)| {
            let n = callers.len();
            callers.truncate(20);
            Broken { name, href: Some(format!("{PREFIX}{target}")), n, callers }
        })
        .collect()
}

/// 노트 목록 화면.
pub async fn load(web: &Web, who: &Caller, ask: &Ask) -> Doc {
    let b = bearer(who, || web.cfg.owner_token());
    let you = You::of(who);
    let today = today_of(web);
    let owner = web.cfg.owner.as_deref();
    // 주인 이름표를 모르면 쓴 사람을 가를 수 없다(칩을 세우지 않고 모두 보인다)
    let ask = if owner.is_some() { ask.clone() } else { Ask { who: "all", ..ask.clone() } };
    let tree_path = format!("/note_tree?day={today}{}", if ask.who.is_empty() { String::new() } else { format!("&who={}", ask.who) });
    let plain = ask.plain();
    let path = api_path(&ask, owner);
    let (got, tree, lost) = tokio::join!(note_rows(web, b.clone(), &path, ask.n), web.api.get(b.clone(), tree_path), async {
        if plain { broken(web, b.clone()).await } else { Vec::new() }
    });
    let (total, tag_counts, rows) = match got {
        Ok(x) => x,
        Err(e) => {
            let (code, why) = e.status();
            return Doc::fail(code, why, None);
        }
    };
    let tree = tree.unwrap_or(Value::Null);
    let rows: Vec<Row> = rows.iter().filter_map(|x| note_row(web, x, today, &ask)).collect();
    let more = total.saturating_sub(rows.len());
    let more_href = (more > 0 && ask.n < MAX).then(|| Ask { n: ask.n + STEP, ..ask.clone() }.href());
    let new_href = (you.can_write() && you.can(find("note_new"))).then(|| crate::notes::NEW_PATH.to_owned());
    let view = NoteList {
        total,
        who: if owner.is_some() { note_list::who_chips(&ask) } else { Vec::new() },
        sort: note_list::sort_chips(&ask),
        tags: note_list::tag_chips(&ask, &tag_counts),
        filter: filter_of(&ask, &tree),
        empty: if plain && ask.who.is_empty() { words::NOTES_EMPTY } else { words::NOTES_EMPTY_FOUND },
        more_href,
        more: more.min(STEP),
        cap: more > 0 && ask.n >= MAX,
        today: list(&tree, "today").iter().filter_map(|x| short_row(x, &ask)).collect(),
        recent: list(&tree, "recent").iter().filter(|r| matches!(s(r, "kind"), "" | "note")).filter_map(|x| short_row(x, &ask)).collect(),
        broken: lost,
        new_href,
        rows,
        ask: ask.clone(),
    };
    let title = if ask.q.is_empty() { words::NOTES_TITLE.to_owned() } else { format!("{} | {}", words::NOTES_TITLE, ask.q) };
    let mut d = Doc::page(PATH, title, Tab::Notes, you);
    d.capture_key = Some(engram_cli::ids::uuid4().replace('-', ""));
    d.blocks.push(Block::NoteList(Box::new(view)));
    d
}

#[cfg(test)]
mod tests {
    use super::*;

    fn qs(q: &str) -> IndexMap<String, Vec<String>> {
        engram_core::url::parse_qs(q)
    }

    #[test]
    fn reads_the_address_and_drops_unknown_values() {
        let a = ask_of(&qs("who=bot&sort=edited&tag=%EC%97%AC%ED%96%89&tag=&area=12&project=0&type=%ED%9A%8C%EC%9D%98&n=120")).unwrap();
        assert_eq!(
            (a.who, a.sort, a.tags.clone(), a.area.as_str(), a.project.as_str(), a.typ.as_str(), a.n),
            ("bot", Some("edited"), vec!["여행".to_owned()], "12", "0", "회의", 150)
        );
        let a = ask_of(&qs("who=me&sort=new&area=%EC%97%AC%ED%96%89&sort=made&from=2026-12-31&to=2026-12-01")).unwrap();
        assert_eq!((a.who, a.sort, a.area.as_str()), ("", None, ""));
        assert_eq!((a.from.as_str(), a.to.as_str(), a.bad_day), ("2026-12-01", "2026-12-31", false));
        let a = ask_of(&qs("q=%EC%9E%A5&sort=made&from=12-01")).unwrap();
        assert_eq!((a.sort, a.from.as_str(), a.bad_day), (Some("made"), "", true));
        assert!(ask_of(&qs(&format!("q={}", "a".repeat(201)))).is_none());
    }

    #[test]
    fn api_path_splits_mine_and_bots() {
        let a = Ask {
            q: "장 보기".into(),
            tags: vec!["여행".into()],
            sort: Some("edited"),
            project: "0".into(),
            n: STEP,
            ..Default::default()
        };
        assert_eq!(
            api_path(&a, Some("me")),
            "/items?kind=note&q=%EC%9E%A5+%EB%B3%B4%EA%B8%B0&tag=%EC%97%AC%ED%96%89&sort=edited&by=me&project=0"
        );
        let a = Ask { who: "bot", n: STEP, ..Default::default() };
        assert_eq!(api_path(&a, Some("me")), "/items?kind=note&not_by=me");
        let a = Ask { who: "all", n: STEP, ..Default::default() };
        assert_eq!(api_path(&a, Some("me")), "/items?kind=note");
    }

    #[test]
    fn filter_nests_small_areas_and_keeps_unknown_values() {
        let tree = engram_core::json::loads(
            r#"{"loose": 3, "areas": [{"id": 1, "name": "일", "parent_id": null}, {"id": 2, "name": "회사", "parent_id": 1},
                {"id": 3, "name": "집", "parent_id": null}],
                "projects": [{"id": 9, "name": "이사"}], "types": [{"name": "회의", "n": 2}]}"#,
        )
        .unwrap();
        let a = Ask { project: "77".into(), n: STEP, ..Default::default() };
        let f = filter_of(&a, &tree);
        let opts = |c: &[Choice]| c[0].opts.iter().map(|(v, t)| format!("{v}:{t}")).collect::<Vec<_>>();
        assert_eq!(opts(&f.areas), ["1:일", "2:일 > 회사", "3:집"]);
        assert_eq!(opts(&f.projects), ["0:정리 안 됨", "9:이사", "77:77"]);
        assert_eq!(opts(&f.types), ["회의:회의"]);
        assert_eq!(f.clear.as_deref(), Some("/notes"));
    }
}
