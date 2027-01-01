//! 노트 화면의 왼쪽 나무(2026-12-20, 노트 1-1): 고정, 오늘, 최근, 영역 > 프로젝트, 태그, 틀, 정리 안 됨, 봇이 쓴 글.
//! 재료는 `GET /note_tree`(`core.note_tree`)다. 가지를 누르면 그 조건 하나로 `/notes` 를 다시 연다(태그·찾기·거르기는 비운다).
//! 정렬·쓴 사람·「이 가지만 보기」(`root`)는 가지마다 들고 간다. 접고 편 것과 스크롤 자리는 edit.js 가 기기에 남긴다.
//! 「최근」 가지 밑은 최근 연 노트다(노트 1-8, 재료의 `recent`). 번호가 서버 설정에 쌓여 어느 기기에서 열었든 같다.
//! 태그 가지(노트 3-2): 도구 줄(`li.tgb`)에 태그 정리(`/tags`) 링크를 그리고, edit.js 가 좁히기 칸과 「이름순」 단추를 단다. 태그 줄을 ⌘-클릭하면 지금 조건에 더한다.
//! 중첩 태그(노트 3-1): `요리/메인` 은 `요리` 줄 밑에 접는 가지로 선다(`li.tgc`). 윗가지 줄과 그 수는 재료가 준다(`core.tag_paths`).
//! 좁은 화면(1200px 아래)에서는 나무가 한 단계다(노트 1-7): `/notes` 주소 끝에 `#ntree` 가 붙으면 나무만 보이고, 없으면 숨는다(page.css, edit.js).

use super::*;

/// 태그 가지에 바로 펼치는 태그 수. 그 뒤의 두 번 넘게 쓴 태그는 「그 밖」 으로 접고, 한 번 쓴 태그는 숨겨 두고 수만 적어 태그 화면으로 보낸다.
const TREE_TAGS: usize = 20;

/// 나무가 아는 지금 화면. `narrow` 는 쓴 사람을 뺀 거르기(`area`·`project`·`type`·`from`·`to`)다.
pub(super) struct Seen<'a> {
    pub tags: &'a [String],
    pub searching: bool,
    pub narrow: &'a [(&'a str, &'a str)],
    pub sort: Option<&'a str>,
    pub who: &'a str,
    pub root: Option<&'a str>,
    /// 지금 열린 노트가 사는 가지(노트 한 장 화면, 노트 1-4): `("project", id)`·`("area", id)`, 정리 안 됐으면 `("project", "0")`
    pub home: Option<(&'a str, &'a str)>,
}

/// 가지 한 줄. `icon` 은 이미 그린 아이콘(없으면 빈 글), `n` 은 옆에 적을 수.
/// `cur` 는 `aria-current` 값이다: 지금 목록의 가지는 `page`, 목록은 다른 가지인데 지금 노트가 사는 가지는 `location`.
fn line(href: &str, icon: &str, name: &str, n: Option<&Value>, cur: Option<&str>) -> String {
    let count = n.map_or(String::new(), |n| format!(r#"<span class="c">{}</span>"#, str_of(n)));
    format!(
        r#"<a class="tl" href="{}"{}>{icon}<span class="tn">{}</span>{count}</a>"#,
        e(href),
        cur.map_or(String::new(), |c| format!(r#" aria-current="{c}""#)),
        e(name)
    )
}

/// 링크가 아닌 가지 머리(태그, 틀, 오늘, 그 밖).
fn label(icon: &str, name: &str, n: usize) -> String {
    format!(r#"<span class="tl">{icon}<span class="tn">{name}</span><span class="c">{n}</span></span>"#)
}

/// 태그 한 줄(`li.tgr`, 밑의 줄은 `li.tgc`). 아랫가지(`below`)가 있으면 접는 가지이고 이름은 윗가지 뒤의 글자만 적는다(`skip`).
/// 지금 목록의 태그를 품은 가지는 펴서 그린다. `a` 는 (태그, 적을 이름, 수)로 링크를 그린다.
fn tag_row(t: &Value, cls: &str, skip: usize, below: &IndexMap<&str, Vec<&Value>>, a: &dyn Fn(&str, &str, &Value) -> String) -> R<String> {
    let name = s_of(at(t, "tag")?)?;
    let head = a(name, name.get(skip..).filter(|x| !x.is_empty()).unwrap_or(name), at(t, "n")?);
    let Some(kids) = below.get(name) else { return Ok(format!(r#"<li class="{cls}">{head}</li>"#)) };
    let kids = kids.iter().map(|k| tag_row(k, "tgc", name.len() + 1, below, a)).collect::<R<String>>()?;
    let open = if kids.contains("aria-current") { " open" } else { "" };
    Ok(format!(r#"<li class="{cls}"><details data-k="t:{}"{open}><summary>{head}</summary><ul>{kids}</ul></details></li>"#, e(name)))
}

/// `tree` 가 없으면(옛 API, 읽기 실패) 빈 글이다.
pub(super) fn note_tree(tree: &Value, s: &Seen<'_>) -> R<String> {
    if !matches!(tree, Value::Dict(_)) {
        return Ok(String::new());
    }
    let go = |cond: &[(&str, &str)], sort: Option<&str>, who: &str, root: Option<&str>| {
        let mut pairs: Vec<(&str, &str)> = cond.iter().copied().filter(|(k, _)| *k == "tag").collect();
        pairs.extend(sort.map(|x| ("sort", x)));
        pairs.extend((!who.is_empty()).then_some(("who", who)));
        pairs.extend(cond.iter().copied().filter(|(k, _)| *k != "tag"));
        pairs.extend(root.map(|r| ("root", r)));
        let qs = engram_core::py::urlencode(&pairs);
        if qs.is_empty() { "/notes".to_owned() } else { format!("/notes?{qs}") }
    };
    let to = |cond: &[(&str, &str)]| go(cond, s.sort, s.who, s.root);
    // 지금 화면이 꼭 이 조건 하나인가(찾는 중이면 어느 가지도 아니다)
    let here = |cond: &[(&str, &str)]| {
        let (tags, rest): (Vec<_>, Vec<_>) = cond.iter().copied().partition(|(k, _)| *k == "tag");
        !s.searching && s.tags.iter().map(String::as_str).eq(tags.iter().map(|(_, v)| *v)) && s.narrow == rest.as_slice()
    };
    // 가지의 표시: 지금 목록의 가지, 아니면 지금 노트가 사는 가지
    let cur = |cond: &[(&str, &str)]| {
        if here(cond) { Some("page") } else { s.home.filter(|h| cond == [*h]).map(|_| "location") }
    };
    let leaf =
        |cond: &[(&str, &str)], icon: &str, name: &str, n: &Value| format!("<li>{}</li>", line(&to(cond), icon, name, Some(n), cur(cond)));
    // 접는 가지. 지금 화면의 가지나 지금 노트가 사는 가지를 품으면 펴서 그린다. 「이 가지만 보기」 로 뿌리가 된 가지(`fixed`)는 접지 않는다
    let now: Vec<(&str, &str)> = s.tags.iter().map(|t| ("tag", t.as_str())).chain(s.narrow.iter().copied()).collect();
    let branch = |key: &str, root: Option<&str>, head: &str, kids: &str| {
        if root.is_some() && root == s.root {
            return format!("<li>{head}<ul>{kids}</ul></li>");
        }
        let only = root.map_or(String::new(), |r| {
            format!(r#"<a class="th" href="{}" title="이 가지만 보기">이 가지만</a>"#, e(&go(&now, s.sort, s.who, Some(r))))
        });
        let open = if kids.contains("aria-current") { " open" } else { "" };
        format!(r#"<li><details data-k="{key}"{open}><summary>{head}{only}</summary><ul>{kids}</ul></details></li>"#)
    };
    let rows = |k: &str| items(at(tree, k)?);

    // 영역 > (작은 영역 | 프로젝트). 프로젝트는 붙은 영역마다 보인다
    let (areas, homes) = (rows("areas")?, rows("projects")?);
    let known = |id: &Value| areas.iter().any(|a| get(a, "id").is_ok_and(|x| same(x, id)));
    let home_li = |p: &Value| -> R<String> {
        let id = str_of(at(p, "id")?);
        Ok(leaf(&[("project", id.as_str())], "", s_of(at(p, "name")?)?, at(p, "n")?))
    };
    let area_li = |a: &Value, small: &str| -> R<String> {
        let (aid, id) = (at(a, "id")?, str_of(at(a, "id")?));
        let mut kids = small.to_owned();
        for p in homes {
            if items(at(p, "areas")?)?.iter().any(|x| same(x, aid)) {
                kids += &home_li(p)?;
            }
        }
        let cond = [("area", id.as_str())];
        let head = line(&to(&cond), "", s_of(at(a, "name")?)?, Some(at(a, "n")?), cur(&cond));
        Ok(if kids.is_empty() { format!("<li>{head}</li>") } else { branch(&format!("a{id}"), Some(&id), &head, &kids) })
    };
    let with_small = |a: &Value| -> R<String> {
        let mut small = String::new();
        for c in areas {
            if same(at(c, "parent_id")?, at(a, "id")?) {
                small += &area_li(c, "")?;
            }
        }
        area_li(a, &small)
    };
    let mut place = String::new();
    for a in areas {
        if !known(at(a, "parent_id")?) {
            place += &with_small(a)?;
        }
    }
    for p in homes {
        if !items(at(p, "areas")?)?.iter().any(known) {
            place += &home_li(p)?;
        }
    }

    // 태그: 많이 쓴 순. 고정은 맨 위 줄이 따로 있어 재료에서 빠져 온다
    // 줄마다 `li.tgr` 다(노트 3-2). edit.js 가 이 줄들을 이름순으로 다시 세우고 좁히기 칸에 친 글자로 거른다.
    // 조건이 여럿인 목록(⌘-클릭으로 더한 태그, 태그와 거르기)에 든 태그도 표시한다(`aria-current="true"`).
    let tags = rows("tags")?;
    let tag_a = |name: &str, shown: &str, n: &Value| {
        let cond = [("tag", name)];
        line(&to(&cond), "", shown, Some(n), cur(&cond).or_else(|| s.tags.iter().any(|x| x == name).then_some("true")))
    };
    // 중첩 태그(노트 3-1): `요리/메인` 은 `요리` 줄 밑에 접혀 선다. 윗가지 줄은 재료가 같이 준다(core.tag_paths). 없으면(옛 API) 제 이름 그대로 뿌리 줄이다
    let names = tags.iter().map(|t| s_of(at(t, "tag")?)).collect::<R<Vec<_>>>()?;
    let mut below: IndexMap<&str, Vec<&Value>> = IndexMap::new();
    let mut roots = Vec::new();
    for (t, name) in tags.iter().zip(&names) {
        match name.rfind('/').map(|i| &name[..i]).filter(|p| names.contains(p)) {
            Some(p) => below.entry(p).or_default().push(t),
            None => roots.push(t),
        }
    }
    let tag_li = |t: &Value, cls: &str| tag_row(t, cls, 0, &below, &tag_a);
    let rare = |t: &&&Value| int_get(t, "n", 0).is_ok_and(|n| n < 2);
    let (top, rest) = roots.split_at(roots.len().min(TREE_TAGS));
    // 도구 줄: 태그 정리 화면(합치기·이름 바꾸기)으로 가는 링크. 좁히기 칸과 이름순 단추는 edit.js 가 이 줄에 단다
    let mut tag_rows = r#"<li class="tgb"><a href="/tags" title="태그 합치기, 이름 바꾸기">정리</a></li>"#.to_owned();
    tag_rows += &top.iter().map(|t| tag_li(t, "tgr")).collect::<R<String>>()?;
    // 한 번 쓴 태그: 줄은 그려 두되 숨긴다(page.css 의 `li.tg1`). 좁히기 칸에 글자를 치면 이 줄들도 걸린다. 지금 목록의 태그면 보인다
    tag_rows += &rest.iter().filter(rare).map(|t| tag_li(t, "tgr tg1")).collect::<R<String>>()?;
    let once = rest.iter().filter(rare).count();
    let more = rest.iter().filter(|t| !rare(t)).map(|t| tag_li(t, "tgr")).collect::<R<String>>()?;
    if !more.is_empty() {
        tag_rows +=
            &if s.root == Some("tags") { more } else { branch("tags-more", None, &label("", "나머지", rest.len() - once), &more) };
    }
    if once > 0 {
        tag_rows += &format!("<li>{}</li>", line("/tags?max=1", "", "한 번 쓴 태그", Some(&Value::int(once as i128)), None));
    }
    let tag_branch = branch("tags", Some("tags"), &label(&icon("tag"), "태그", tags.len()), &tag_rows);

    let types = rows("types")?;
    let type_rows = types
        .iter()
        .map(|t| {
            let name = s_of(at(t, "name")?)?;
            Ok(leaf(&[("type", name)], "", name, at(t, "n")?))
        })
        .collect::<R<String>>()?;
    let type_branch = branch("types", Some("types"), &label(&icon("layout-grid"), "양식", types.len()), &type_rows);

    // 「이 가지만 보기」: 그 가지만 뿌리로 세운다. 가지가 없어졌으면(노트가 빠진 영역) 전체 나무를 그린다
    let hoisted = match s.root {
        Some("tags") => Some(tag_branch.clone()),
        Some("types") => Some(type_branch.clone()),
        Some(id) => areas.iter().find(|a| get(a, "id").is_ok_and(|x| str_of(x) == id)).map(with_small).transpose()?,
        None => None,
    };
    let inner = if let Some(one) = hoisted {
        format!(
            r#"<a class="tl tup" href="{}">{}<span class="tn">전체 보기</span></a><ul>{one}</ul>"#,
            e(&go(&now, s.sort, s.who, None)),
            icon("chevron-left")
        )
    } else {
        // 오늘: 그날 노트가 있으면 그 노트들, 없으면 일간 화면(만드는 곳)으로 보낸다
        let today = rows("today")?;
        let day = if today.is_empty() {
            format!("<li>{}</li>", line("/", &icon("calendar"), "오늘", None, None))
        } else {
            let mut kids = String::new();
            for t in today {
                kids += &format!("<li>{}</li>", line(&format!("/item/{}", str_of(at(t, "id")?)), "", s_of(at(t, "title")?)?, None, None));
            }
            branch("today", None, &label(&icon("calendar"), "오늘", today.len()), &kids)
        };
        let plain = now.is_empty() && !s.searching;
        let all = format!(
            "<li>{}</li>",
            line(&to(&[]), &icon("file-text"), "전체", Some(at(tree, "total")?), (plain && s.who != "bot").then_some("page"))
        );
        // 최근: 줄은 「최근 고친 순」 목록으로 가고, 가지를 펴면 최근 연 노트(서버 설정에 쌓인 것이라 맥과 폰이 같다)가 나온다
        let head = line(&go(&[], Some("edited"), s.who, s.root), &icon("activity"), "최근", None, None);
        let mut opened = String::new();
        for t in get(tree, "recent").ok().and_then(|r| items(r).ok()).unwrap_or(&[]) {
            opened += &format!("<li>{}</li>", line(&format!("/item/{}", str_of(at(t, "id")?)), "", s_of(at(t, "title")?)?, None, None));
        }
        let recent = if opened.is_empty() { format!("<li>{head}</li>") } else { branch("recent", None, &head, &opened) };
        // 봇이 쓴 글: 주인 이름표를 모르면 가를 수 없어 수가 없다(그리지 않는다)
        let bot = match at(tree, "bot")? {
            Value::Null => String::new(),
            n => {
                format!(
                    "<li>{}</li>",
                    line(&go(&[], s.sort, "bot", s.root), &icon("bot"), "봇이 쓴 글", Some(n), (plain && s.who == "bot").then_some("page"))
                )
            }
        };
        format!(
            r#"<ul>{all}{}{day}{recent}</ul><ul>{place}</ul><ul>{tag_branch}{type_branch}</ul><ul>{}{bot}</ul>"#,
            leaf(&[("tag", PIN_TAG)], &icon("bookmark"), PIN_TAG, at(tree, "pinned")?),
            leaf(&[("project", "0")], &icon("inbox"), "정리 안 됨", at(tree, "loose")?)
        )
    };
    Ok(format!(
        r#"<details class="ntree" id="ntree"><summary class="chip">{}탐색</summary><div class="ntr" role="navigation" aria-label="노트 탐색">{inner}</div></details>"#,
        icon("list")
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree() -> Value {
        json::loads(
            r#"{"total": 9, "bot": 4, "pinned": 1, "loose": 3,
                "areas": [{"id": 21, "name": "부엌", "parent_id": 20, "n": 2}, {"id": 20, "name": "집 <b>", "parent_id": null, "n": 5},
                          {"id": 30, "name": "일터", "parent_id": null, "n": 1}],
                "projects": [{"id": 7, "name": "가게", "subkind": "project", "n": 2, "areas": [21]},
                             {"id": 8, "name": "떠돌이", "subkind": "repo", "n": 1, "areas": []}],
                "types": [{"name": "레시피", "n": 2}],
                "tags": [{"tag": "요리", "n": 3}, {"tag": "a&b", "n": 1}],
                "today": [{"id": 99, "title": "오늘 일기"}]}"#,
        )
        .unwrap()
    }

    fn seen<'a>(tags: &'a [String], narrow: &'a [(&'a str, &'a str)]) -> Seen<'a> {
        Seen { tags, searching: false, narrow, sort: None, who: "", root: None, home: None }
    }

    #[test]
    fn tree_lists_branches_with_counts_and_marks_where_we_are() {
        let narrow = [("project", "7")];
        let html = note_tree(&tree(), &seen(&[], &narrow)).unwrap();
        // 지금 프로젝트의 줄이 표시되고, 그 줄을 품은 영역 가지 둘이 펴져 있다
        assert!(
            html.contains(
                r#"<a class="tl" href="/notes?project=7" aria-current="page"><span class="tn">가게</span><span class="c">2</span></a>"#
            ),
            "{html}"
        );
        assert!(html.contains(r#"<details data-k="a20" open><summary><a class="tl" href="/notes?area=20"><span class="tn">집 &lt;b&gt;</span><span class="c">5</span></a>"#), "{html}");
        assert!(html.contains(r#"<details data-k="a21" open>"#) && html.contains(r#"<details data-k="tags">"#), "{html}");
        // 품은 것이 없는 영역과 영역 밖 프로젝트는 접는 가지가 아니다
        assert!(
            html.contains(r#"<li><a class="tl" href="/notes?area=30"><span class="tn">일터</span><span class="c">1</span></a></li>"#),
            "{html}"
        );
        assert!(html.contains(r#"<li><a class="tl" href="/notes?project=8"><span class="tn">떠돌이</span>"#), "{html}");
        for want in [
            r##"href="/notes"><svg class="i" aria-hidden="true"><use href="#i-file-text"/></svg><span class="tn">전체</span><span class="c">9</span>"##,
            r#"href="/notes?tag=%EA%B3%A0%EC%A0%95">"#,
            r#"href="/notes?sort=edited">"#,
            r#"href="/item/99"><span class="tn">오늘 일기</span>"#,
            r#"href="/notes?tag=a%26b"><span class="tn">a&amp;b</span><span class="c">1</span>"#,
            r#"href="/notes?type=%EB%A0%88%EC%8B%9C%ED%94%BC">"#,
            r##"href="/notes?project=0"><svg class="i" aria-hidden="true"><use href="#i-inbox"/></svg><span class="tn">정리 안 됨</span><span class="c">3</span>"##,
            r##"href="/notes?who=bot"><svg class="i" aria-hidden="true"><use href="#i-bot"/></svg><span class="tn">봇이 쓴 글</span><span class="c">4</span>"##,
            r#"<a class="th" href="/notes?project=7&amp;root=20" title="이 가지만 보기">이 가지만</a>"#,
        ] {
            assert!(html.contains(want), "{want}: {html}");
        }
        assert!(!html.contains("<b>"), "{html}");
        // 재료가 없으면 나무도 없다
        assert_eq!(note_tree(&Value::Null, &seen(&[], &[])).unwrap(), "");
    }

    #[test]
    fn tree_links_carry_sort_who_and_root() {
        let tags = ["요리".to_owned()];
        let s = Seen { tags: &tags, searching: false, narrow: &[], sort: Some("title"), who: "bot", root: Some("20"), home: None };
        let html = note_tree(&tree(), &s).unwrap();
        // 뿌리가 된 가지는 접지 않고, 그 밖의 가지(일터, 태그, 전체)는 없다. 「전체 나무」 는 보던 조건을 들고 root 만 뺀다
        assert!(html.contains(r#"<a class="tl tup" href="/notes?tag=%EC%9A%94%EB%A6%AC&amp;sort=title&amp;who=bot">"#), "{html}");
        assert!(html.contains(r#"<ul><li><a class="tl" href="/notes?sort=title&amp;who=bot&amp;area=20&amp;root=20">"#), "{html}");
        assert!(html.contains(r#"href="/notes?sort=title&amp;who=bot&amp;project=7&amp;root=20""#), "{html}");
        assert!(!html.contains("일터") && !html.contains("전체</span>") && !html.contains(r#"data-k="a20""#), "{html}");
        // 태그를 뿌리로 세우면 지금 태그의 줄이 표시된다. 없는 가지를 뿌리로 주면 전체 나무다
        let html = note_tree(&tree(), &Seen { root: Some("tags"), ..s }).unwrap();
        assert!(
            html.contains(r#"href="/notes?tag=%EC%9A%94%EB%A6%AC&amp;sort=title&amp;who=bot&amp;root=tags" aria-current="page">"#),
            "{html}"
        );
        let html = note_tree(&tree(), &Seen { root: Some("777"), ..seen(&[], &[]) }).unwrap();
        assert!(html.contains(r#"<span class="tn">전체</span>"#) && html.contains("root=777"), "{html}");
    }

    /// 지금 노트가 사는 가지(노트 1-4): 목록이 다른 가지면 `location` 으로 표시하고 그 가지를 품은 가지를 편다. 목록이 그 가지면 `page` 하나다.
    #[test]
    fn tree_marks_the_branch_the_open_note_lives_in() {
        let tags = ["요리".to_owned()];
        let html = note_tree(&tree(), &Seen { home: Some(("project", "7")), ..seen(&tags, &[]) }).unwrap();
        assert!(html.contains(r#"href="/notes?tag=%EC%9A%94%EB%A6%AC" aria-current="page">"#), "{html}");
        assert!(html.contains(r#"<a class="tl" href="/notes?project=7" aria-current="location"><span class="tn">가게</span>"#), "{html}");
        assert!(html.contains(r#"<details data-k="a20" open>"#) && html.contains(r#"<details data-k="a21" open>"#), "{html}");
        let narrow = [("area", "21")];
        let html = note_tree(&tree(), &Seen { home: Some(("area", "21")), ..seen(&[], &narrow) }).unwrap();
        assert!(html.contains(r#"href="/notes?area=21" aria-current="page">"#) && !html.contains("location"), "{html}");
        let html = note_tree(&tree(), &Seen { home: Some(("project", "0")), ..seen(&tags, &[]) }).unwrap();
        assert!(html.contains(r#"href="/notes?project=0" aria-current="location">"#), "{html}");
    }

    /// 조건이 여럿인 목록(⌘-클릭으로 더한 태그, 태그와 거르기, 찾는 중)에 든 태그는 줄마다 표시되고 태그 가지가 펴진다. 조건이 그 태그 하나면 `page` 다.
    #[test]
    fn tree_marks_every_tag_of_a_many_tag_list() {
        let tags = ["요리".to_owned(), "a&b".to_owned()];
        let html = note_tree(&tree(), &seen(&tags, &[])).unwrap();
        assert!(html.contains(r#"<details data-k="tags" open>"#) && !html.contains(r#"aria-current="page""#), "{html}");
        for t in ["%EC%9A%94%EB%A6%AC", "a%26b"] {
            assert!(html.contains(&format!(r#"<li class="tgr"><a class="tl" href="/notes?tag={t}" aria-current="true">"#)), "{t}: {html}");
        }
        let (one, narrow) = (["요리".to_owned()], [("area", "30")]);
        let html = note_tree(&tree(), &seen(&one, &narrow)).unwrap();
        assert!(
            html.contains(r#"href="/notes?tag=%EC%9A%94%EB%A6%AC" aria-current="true">"#) && !html.contains(r#"tag=a%26b" aria-current"#),
            "{html}"
        );
        let html = note_tree(&tree(), &Seen { searching: true, ..seen(&one, &[]) }).unwrap();
        assert!(html.contains(r#"href="/notes?tag=%EC%9A%94%EB%A6%AC" aria-current="true">"#), "{html}");
        let html = note_tree(&tree(), &seen(&one, &[])).unwrap();
        assert!(
            html.contains(r#"href="/notes?tag=%EC%9A%94%EB%A6%AC" aria-current="page">"#) && !html.contains(r#"aria-current="true""#),
            "{html}"
        );
    }

    /// 봇이 남긴 노트의 태그는 봇 글 목록으로 간다(기본 목록은 내 글이라 그 노트가 안 보인다). 주인 이름표를 모르면 가르지 않는다.
    #[test]
    fn tags_of_bot_notes_open_the_bot_list() {
        let (mine, bots) = (json::loads(r#"{"created_by": "user"}"#).unwrap(), json::loads(r#"{"created_by": "mybot"}"#).unwrap());
        let (owner, tags) = (Value::str("user"), [Value::str("요리")]);
        let link = |it: &Value, owner: &Value| tag_links(&tags, true, by_bot(it, owner).unwrap()).unwrap();
        assert_eq!(link(&mine, &owner), r#" <a class="tag" href="/notes?tag=%EC%9A%94%EB%A6%AC">요리</a>"#);
        assert_eq!(link(&bots, &owner), r#" <a class="tag" href="/notes?tag=%EC%9A%94%EB%A6%AC&amp;who=bot">요리</a>"#);
        assert_eq!(link(&bots, &Value::Null), link(&mine, &owner));
    }

    /// 최근 연 노트가 있으면 「최근」 이 접는 가지가 되고 그 밑에 노트가 선다. 줄 자체는 그대로 「최근 고친 순」 으로 간다.
    #[test]
    fn recent_branch_lists_opened_notes() {
        let mut t = tree();
        let plain = note_tree(&t, &seen(&[], &[])).unwrap();
        assert!(plain.contains(r#"<span class="tn">최근</span></a></li>"#) && !plain.contains(r#"data-k="recent""#), "{plain}");
        if let Value::Dict(d) = &mut t {
            d.insert(
                "recent".to_owned(),
                json::loads(r#"[{"id": 5, "kind": "note", "title": "연 <노트>"}, {"id": 6, "kind": "note", "title": "둘째"}]"#).unwrap(),
            );
        }
        let html = note_tree(&t, &seen(&[], &[])).unwrap();
        assert!(html.contains(r#"<details data-k="recent"><summary><a class="tl" href="/notes?sort=edited">"#), "{html}");
        assert!(
            html.contains(concat!(
                r#"<span class="tn">최근</span></a></summary><ul><li><a class="tl" href="/item/5"><span class="tn">연 &lt;노트&gt;</span></a></li>"#,
                r#"<li><a class="tl" href="/item/6"><span class="tn">둘째</span></a></li></ul></details>"#
            )),
            "{html}"
        );
    }

    /// 중첩 태그(노트 3-1): 아랫가지는 윗가지 줄 밑에 접혀 서고 이름은 끝 글자만이다. 링크와 표시는 태그 전체 이름을 쓴다.
    #[test]
    fn nested_tags_fold_under_their_parent() {
        let mut t = tree();
        if let Value::Dict(d) = &mut t {
            let rows = r#"[{"tag": "요리", "n": 3}, {"tag": "요리/메인", "n": 2}, {"tag": "요리/메인/면", "n": 1}, {"tag": "요리/후식", "n": 1},
                           {"tag": "차/잎", "n": 1}, {"tag": "a/", "n": 1}, {"tag": "a", "n": 1}]"#;
            d.insert("tags".to_owned(), json::loads(rows).unwrap());
        }
        let html = note_tree(&t, &seen(&[], &[])).unwrap();
        let (y, m) = ("%EC%9A%94%EB%A6%AC", "%EB%A9%94%EC%9D%B8");
        assert!(
            html.contains(&format!(
                concat!(
                    r#"<li class="tgr"><details data-k="t:요리"><summary><a class="tl" href="/notes?tag={y}"><span class="tn">요리</span><span class="c">3</span></a></summary>"#,
                    r#"<ul><li class="tgc"><details data-k="t:요리/메인"><summary><a class="tl" href="/notes?tag={y}%2F{m}"><span class="tn">메인</span><span class="c">2</span></a></summary>"#,
                    r#"<ul><li class="tgc"><a class="tl" href="/notes?tag={y}%2F{m}%2F%EB%A9%B4"><span class="tn">면</span><span class="c">1</span></a></li></ul></details></li>"#,
                    r#"<li class="tgc"><a class="tl" href="/notes?tag={y}%2F%ED%9B%84%EC%8B%9D"><span class="tn">후식</span>"#
                ),
                y = y,
                m = m
            )),
            "{html}"
        );
        // 윗가지 줄이 없는 태그(옛 API)는 제 이름 그대로 뿌리 줄이다. 뒤가 빈 이름(`a/`)은 전체 이름으로 적는다
        assert!(
            html.contains(r#"<li class="tgr"><a class="tl" href="/notes?tag=%EC%B0%A8%2F%EC%9E%8E"><span class="tn">차/잎</span>"#),
            "{html}"
        );
        assert!(html.contains(r#"<li class="tgc"><a class="tl" href="/notes?tag=a%2F"><span class="tn">a/</span>"#), "{html}");
        // 아랫가지가 지금 목록이면 그 위의 가지가 모두 펴진다. 윗가지가 지금 목록이면 접힌 채다
        let deep = ["요리/메인/면".to_owned()];
        let html = note_tree(&t, &seen(&deep, &[])).unwrap();
        for k in ["tags", "t:요리", "t:요리/메인"] {
            assert!(html.contains(&format!(r#"<details data-k="{k}" open>"#)), "{k}: {html}");
        }
        assert!(html.contains(&format!(r#"href="/notes?tag={y}%2F{m}%2F%EB%A9%B4" aria-current="page">"#)), "{html}");
        let top = ["요리".to_owned()];
        let html = note_tree(&t, &seen(&top, &[])).unwrap();
        assert!(
            html.contains(&format!(r#"<details data-k="t:요리"><summary><a class="tl" href="/notes?tag={y}" aria-current="page">"#)),
            "{html}"
        );
        // 뿌리 줄만 「한 번 쓴 태그」 로 숨는다. 가지 머리의 수는 줄 전체다
        assert!(html.contains(r#"<span class="tn">태그</span><span class="c">7</span>"#) && !html.contains("tg1"), "{html}");
    }

    #[test]
    fn tree_folds_rare_tags() {
        let mut t = tree();
        let many: Vec<String> = (0..30).map(|i| format!(r#"{{"tag": "t{i}", "n": {}}}"#, if i < 25 { 5 } else { 1 })).collect();
        if let Value::Dict(d) = &mut t {
            d.insert("tags".to_owned(), json::loads(&format!("[{}]", many.join(","))).unwrap());
            d.insert("today".to_owned(), Value::List(Vec::new()));
        }
        let html = note_tree(&t, &seen(&[], &[])).unwrap();
        assert!(html.contains(r#"<details data-k="tags-more"><summary><span class="tl"><span class="tn">나머지</span><span class="c">5</span></span></summary>"#), "{html}");
        assert!(
            html.contains(r#"<a class="tl" href="/tags?max=1"><span class="tn">한 번 쓴 태그</span><span class="c">5</span></a>"#),
            "{html}"
        );
        // 한 번 쓴 태그는 숨긴 줄(`li.tg1`)로 「그 밖」 앞에 선다(좁히기 칸이 찾는다). 두 번 넘게 쓴 것은 「그 밖」 안이다
        assert!(html.contains(r#"<li class="tgr"><a class="tl" href="/notes?tag=t24"><span class="tn">t24</span>"#), "{html}");
        let (rare, more) = (html.find(r#"<li class="tgr tg1"><a class="tl" href="/notes?tag=t25">"#), html.find(r#"data-k="tags-more""#));
        assert!(rare.is_some() && rare < more && html.matches("tg1").count() == 5, "{html}");
        // 도구 줄: 태그 정리 화면으로 가는 링크가 가지의 첫 줄이다(좁히기 칸과 이름순 단추는 스크립트가 단다)
        assert!(html.contains(r#"<ul><li class="tgb"><a href="/tags" title="태그 합치기, 이름 바꾸기">정리</a></li><li class="tgr"><a class="tl" href="/notes?tag=t0">"#), "{html}");
        assert!(!html.contains("<button") && !html.contains("<input"), "{html}");
        // 오늘 노트가 없으면 일간 화면으로 보낸다
        assert!(html.contains(r##"<li><a class="tl" href="/"><svg class="i" aria-hidden="true"><use href="#i-calendar"/></svg><span class="tn">오늘</span></a></li>"##), "{html}");
    }
}
