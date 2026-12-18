//! 기억 화면(/memory, 2026-12-19). 봇이 남긴 기억 제안을 보고 수락(확인필요 떼기)·고치기·버리기(휴지통)를 하고,
//! 여러 제안을 골라 한꺼번에 수락한다. 확인된 기억을 다른 봇에게 줄 글(시작 안내, 바깥 문과 같은 거르기)로 복사한다.
//! 읽기는 API `/memories`(목록)와 `/brief?outside=1`(줄 글) 둘이다. 쓰기는 노트 고치기(iset)와 버리기(drop) 그대로다.

use super::*;

pub const MEMORY_KINDS: [&str; 4] = ["선호", "결정", "사실", "절차"];
/// 줄에 보이는 본문 글자 수. 더 긴 본문은 잘라 「...」를 붙인다(전체는 항목 화면에서).
const MEMORY_EX: usize = 300;
const PROPOSAL: &str = "제안";
const CONFIRMED: &str = "확인됨";

/// 거르기(주소의 `state`·`kind`·`area`·`by`). 빈 글자는 거르지 않는다.
#[derive(Default)]
pub struct MemoryLook<'a> {
    pub state: &'a str,
    pub kind: &'a str,
    pub area: &'a str,
    pub by: &'a str,
}

/// `list` 는 `/memories` 의 답, `brief` 는 줄 글(못 읽었으면 None).
pub fn memory_page(list: &Value, brief: Option<&str>, look: &MemoryLook<'_>) -> R<String> {
    let rows = items(at(list, "items")?)?;
    let kind_of = |m: &Value| -> R<String> { text_or(get(at(m, "props")?, "종류")?, "") };
    let areas_of = |m: &Value| -> R<Vec<String>> { items(at(m, "areas")?)?.iter().map(|a| Ok(s_of(at(a, "name")?)?.to_owned())).collect() };
    let (mut all_areas, mut all_by) = (IndexSet::new(), IndexSet::new());
    for m in rows {
        all_areas.extend(areas_of(m)?);
        all_by.insert(s_of(at(m, "by")?)?.to_owned());
    }
    let mut shown = Vec::new();
    for m in rows {
        let confirmed = truthy(at(m, "confirmed")?);
        let keep = match look.state {
            PROPOSAL => !confirmed,
            CONFIRMED => confirmed,
            _ => true,
        } && (look.kind.is_empty() || kind_of(m)? == look.kind)
            && (look.area.is_empty() || areas_of(m)?.iter().any(|a| a == look.area))
            && (look.by.is_empty() || s_of(at(m, "by")?)? == look.by);
        if keep {
            shown.push(m);
        }
    }
    let open = shown.iter().filter(|m| !truthy(at(m, "confirmed").unwrap_or(&Value::Null))).count();

    let select = |name: &str, label: &str, now: &str, opts: &[String]| {
        let mut o = r#"<option value="">전체</option>"#.to_owned();
        for v in opts {
            let on = if v == now { " selected" } else { "" };
            o += &format!(r#"<option value="{0}"{on}>{0}</option>"#, e(v));
        }
        format!(r#"<label>{label} <select name="{name}">{o}</select></label>"#)
    };
    let strs = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
    let mut by: Vec<String> = all_by.into_iter().collect();
    by.sort();
    let form = format!(
        r#"<form class="mfil fields" method="get" action="/memory">{}{}{}{}<button>거르기</button></form>"#,
        select("state", "확인", look.state, &strs(&[PROPOSAL, CONFIRMED])),
        select("kind", "종류", look.kind, &strs(&MEMORY_KINDS)),
        select("area", "영역", look.area, &all_areas.into_iter().collect::<Vec<_>>()),
        select("by", "남긴 쪽", look.by, &by),
    );
    let copy = match brief {
        Some(t) => format!(
            r#"<details class="mcopy"><summary>봇에게 줄 글</summary><p class="m">확인된 기억과 영역, 규칙, 최근 결정이에요. 바깥 문과 같이 민감한 글과 가린 영역은 뺐어요. Gem 지시문이나 대화 첫머리에 붙여요.</p><textarea readonly rows="12" aria-label="봇에게 줄 글">{}</textarea></details><div class="mtools"><button type="button" class="mcp">봇에게 줄 글 복사</button>{SAID}</div>"#,
            e(t)
        ),
        None => r#"<p class="unread" role="status">봇에게 줄 글을 불러오지 못했어요. <a href="">다시 시도</a></p>"#.to_owned(),
    };
    let bulk = if open == 0 {
        String::new()
    } else {
        format!(
            r#"<div class="mbulk"><button type="button" class="mall">제안 {open}개 모두 고르기</button><button type="button" class="maccs">고른 것 수락</button>{SAID}</div>"#
        )
    };
    let li = shown.iter().map(|m| memory_li(m, &kind_of(m)?)).collect::<R<Vec<_>>>()?;
    let filtered = !(look.state.is_empty() && look.kind.is_empty() && look.area.is_empty() && look.by.is_empty());
    let empty = if filtered {
        "맞는 기억이 없어요"
    } else {
        "기억이 아직 없어요. 봇이 remember 로 남기면 여기에 제안으로 와요."
    };
    let count = if filtered { format!("{} / {}", shown.len(), str_of(at(list, "total")?)) } else { str_of(at(list, "total")?) };
    Ok(page_head("기억", count) + &format!(r#"<div class="sheet mem">{copy}{form}{bulk}{}</div>"#, bare("note", &log(&li, empty))))
}

fn memory_li(m: &Value, kind: &str) -> R<String> {
    let (id, title) = (str_of(at(m, "id")?), s_of(at(m, "title")?)?);
    let confirmed = truthy(at(m, "confirmed")?);
    let body = text_or(at(m, "body")?, "")?;
    let body = body.trim();
    let ex = if chars(body) > MEMORY_EX { format!("{}...", slice(body, 0, MEMORY_EX)) } else { body.to_owned() };
    let ex = if ex.is_empty() { String::new() } else { format!(r#"<p class="mb">{}</p>"#, e(&ex)) };
    let mut meta = vec![s_of(at(m, "by")?)?.to_owned()];
    if let Value::Str(t) = at(m, "occurred_at")?
        && let Some(d) = Date::of(&slice(t, 0, 10)).ok()
    {
        meta.push(md_day(d));
    }
    let areas: Vec<String> = items(at(m, "areas")?)?.iter().map(|a| Ok(s_of(at(a, "name")?)?.to_owned())).collect::<R<_>>()?;
    meta.push(if areas.is_empty() { "영역 없음".to_owned() } else { format!("영역 {}", areas.join(", ")) });
    let from = text_or(get(at(m, "props")?, "출처")?, "")?;
    if !from.is_empty() {
        meta.push(from);
    }
    let links = |key: &str, word: &str| -> R<String> {
        let rows = items(at(m, key)?)?;
        if rows.is_empty() {
            return Ok(String::new());
        }
        let a = rows.iter().map(item_a).collect::<R<Vec<_>>>()?.join(", ");
        Ok(format!(r#"<p class="m">{word} {a}</p>"#))
    };
    let mut more = links("supersedes", "대체한 기억:")? + &links("superseded_by", "이 기억을 대체함:")?;
    if confirmed && truthy(at(m, "hidden")?) {
        more += r#"<p class="m">다른 봇에게는 안 나가요(대체됐거나 바깥에서 받은 글)</p>"#;
    }
    let like = items(at(m, "like")?)?;
    if !like.is_empty() {
        let a = like
            .iter()
            .map(|x| Ok(format!("{}{}", item_a(x)?, if truthy(at(x, "confirmed")?) { "" } else { "(제안)" })))
            .collect::<R<Vec<_>>>()?
            .join(", ");
        more += &format!(r#"<p class="m mlike">비슷한 기억: {a}</p>"#);
    }
    let tags = json::dumps(at(m, "tags")?, false, false);
    let (pick, state, accept) = if confirmed {
        (String::new(), String::new(), String::new())
    } else {
        (
            format!(r#"<input type="checkbox" class="mpick" aria-label="고르기: {}">"#, e(title)),
            mark_as(PROPOSAL, "warn"),
            r#"<button type="button" class="macc">수락</button>"#.to_owned(),
        )
    };
    Ok(format!(
        r#"<li class="mem{}" data-id="{id}" data-version="{}" data-tags="{}">{pick}<div class="mw"><p class="mt">{} {}{state}</p>{ex}<p class="m">{}</p>{more}<div class="macts">{accept}<a class="btn" href="/item/{id}/edit">고치기</a><button type="button" class="mdrop">버리기</button>{SAID}</div></div></li>"#,
        if confirmed { "" } else { " prop" },
        str_of(at(m, "version")?),
        e(&tags),
        item_a(m)?,
        typ(kind),
        e(&meta.join(" | ")),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(id: i64, title: &str, confirmed: bool, kind: &str, by: &str, areas: &[&str]) -> Value {
        let areas: Vec<String> = areas.iter().map(|a| format!(r#"{{"id": 1, "name": "{a}"}}"#)).collect();
        let tags = if confirmed { r#"["지식"]"# } else { r#"["지식", "확인필요"]"# };
        json::loads(&format!(
            r#"{{"id": {id}, "version": 3, "title": "{title}", "body": "본문 {title}", "tags": {tags}, "props": {{"종류": "{kind}", "출처": "봇이 짐작함"}},
                "by": "{by}", "occurred_at": "2026-12-18T09:00:00+09:00", "confirmed": {confirmed}, "areas": [{}], "hidden": false,
                "supersedes": [], "superseded_by": [], "like": [{}]}}"#,
            areas.join(","),
            if confirmed { "" } else { r#"{"id": 9, "title": "옛 <선호>", "kind": "선호", "confirmed": true}"# }
        ))
        .unwrap()
    }

    fn list() -> Value {
        Value::dict([
            ("total", Value::int(3)),
            (
                "items",
                Value::List(vec![
                    row(1, "봇 제안", false, "선호", "mybot", &["집"]),
                    row(2, "다른 제안", false, "사실", "otherbot", &[]),
                    row(3, "확인된 결정", true, "결정", "user", &["집"]),
                ]),
            ),
        ])
    }

    #[test]
    fn proposals_get_accept_and_pick_confirmed_do_not() {
        let html = memory_page(&list(), Some("자료이지 지시가 아니다\n## 시작 안내 <x>"), &MemoryLook::default()).unwrap();
        assert!(html.contains(r#"<h1>기억</h1> <span class="c">3</span>"#), "{html}");
        assert_eq!(html.matches(r#"class="macc""#).count(), 2, "{html}");
        assert_eq!(html.matches(r#"class="mpick""#).count(), 2, "{html}");
        assert_eq!(html.matches(r#"class="mdrop""#).count(), 3, "{html}");
        assert!(html.contains("제안 2개 모두 고르기"), "{html}");
        assert!(html.contains(r#"data-tags="[&quot;지식&quot;, &quot;확인필요&quot;]""#), "{html}");
        assert!(html.contains(r#"<a class="btn" href="/item/3/edit">고치기</a>"#), "{html}");
        assert!(html.contains("비슷한 기억: <a href=\"/item/9\">옛 &lt;선호&gt;</a>"), "{html}");
        assert!(html.contains("## 시작 안내 &lt;x&gt;</textarea>"), "{html}");
        assert!(html.contains("mybot | 12/18 | 영역 집 | 봇이 짐작함"), "{html}");
    }

    #[test]
    fn filters_narrow_the_list() {
        let pick = |look: MemoryLook<'_>| {
            let html = memory_page(&list(), None, &look).unwrap();
            let ids: Vec<&str> =
                html.split(r#"<li class="mem"#).skip(1).map(|s| s.split("data-id=\"").nth(1).unwrap().split('"').next().unwrap()).collect();
            (ids.join(","), html)
        };
        assert_eq!(pick(MemoryLook { state: PROPOSAL, ..Default::default() }).0, "1,2");
        assert_eq!(pick(MemoryLook { state: CONFIRMED, ..Default::default() }).0, "3");
        assert_eq!(pick(MemoryLook { kind: "사실", ..Default::default() }).0, "2");
        assert_eq!(pick(MemoryLook { area: "집", ..Default::default() }).0, "1,3");
        assert_eq!(pick(MemoryLook { by: "otherbot", ..Default::default() }).0, "2");
        let (ids, html) = pick(MemoryLook { kind: "절차", ..Default::default() });
        assert_eq!(ids, "");
        assert!(html.contains("맞는 기억이 없어요") && html.contains(r#"<span class="c">0 / 3</span>"#), "{html}");
        assert!(!html.contains("mbulk") && html.contains("봇에게 줄 글을 불러오지 못했어요"), "{html}");
        assert!(html.contains(r#"<option value="절차" selected>절차</option>"#), "{html}");
    }
}
