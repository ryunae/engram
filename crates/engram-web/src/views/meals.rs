//! 식단 표 읽기(`/about/_meals`, 별자리 안). 옛 화면의 틀 표 `/types/items?type=식단` 과 첫 화면 식단 칸을 옮겼다(2026-12-28).
//!
//! API `GET /type/items?type=식단&limit=` 하나를 부른다(최근 것부터, 1000개까지, `total` 은 모두의 수). 틀이 없으면(404) 빈 표다.
//! 찾기(`q`)는 옛 화면처럼 화면이 날 이름과 끼니 칸에서 거른다(그때는 1000개를 다 읽는다). 50일씩 더 보이고(`n`), 1000일이 끝이다.
//! 식단 적기는 입력 칸의 `식단 점심 비빔밥` 과 같은 쓰기(`write` + 칸 kind=meal, `POST /daily`)이고, 적은 뒤 이 화면으로 돌아온다.

use engram_core::json::Value;
use engram_core::py::quote_plus;
use jiff::civil::Date;

use crate::Web;
use crate::actions::find;
use crate::api::{ApiFail, bearer};
use crate::doc::{Act, Block, Doc, FindBar, StarHead, StarsPage, Tab, You};
use crate::guard::Caller;
use crate::ledger::{get, id, list, s};
use crate::meals::{MealDay, MealsView, TYPE, day_label, matches, near, shown};
use crate::views::item::PREFIX as ITEM;
use crate::views::now::{Flash, toast_at};
use crate::views::stars;
use crate::words;

pub const PATH: &str = "/about/_meals";
/// 한 번에 더 보이는 날 수.
const STEP: usize = 50;
/// 한 화면에 보이는 날의 끝(API 한도).
const MAX: usize = 1000;
/// 찾는 말 길이 한도.
const QUERY_MAX: usize = 200;

/// 화면이 받는 물음.
#[derive(Default)]
pub struct Ask<'a> {
    pub q: Option<&'a str>,
    pub n: Option<&'a str>,
    pub flash: Flash<'a>,
}

/// 보일 날 수(`n`, 50 단위, 50~1000). 못 읽으면 50.
fn shown_n(n: Option<&str>) -> usize {
    let n = n.and_then(|n| n.parse::<usize>().ok()).unwrap_or(STEP).clamp(STEP, MAX);
    n.div_ceil(STEP) * STEP
}

/// 이 화면 주소. 기본값(찾는 말 없음, 50일)은 적지 않는다.
pub fn href(q: &str, n: usize) -> String {
    let mut parts = Vec::new();
    if !q.is_empty() {
        parts.push(format!("q={}", quote_plus(q)));
    }
    if n != STEP {
        parts.push(format!("n={n}"));
    }
    if parts.is_empty() { PATH.to_owned() } else { format!("{PATH}?{}", parts.join("&")) }
}

fn today_of(web: &Web) -> Date {
    web.clock.now().to_zoned_datetime(web.cfg.tz.clone()).date()
}

/// 틀의 칸(숨긴 칸 빼고): (칸 이름, 보이는 이름).
fn slots_of(data: &Value) -> Vec<(String, String)> {
    let ty = get(data, "type").cloned().unwrap_or(Value::Null);
    list(&ty, "props")
        .iter()
        .filter(|p| !matches!(get(p, "hidden"), Some(Value::Bool(true))))
        .filter_map(|p| {
            let name = s(p, "name").trim();
            let label = s(p, "label").trim();
            (!name.is_empty()).then(|| (name.to_owned(), if label.is_empty() { name } else { label }.to_owned()))
        })
        .collect()
}

fn day_of(it: &Value) -> Option<Date> {
    let raw = Some(s(it, "day")).filter(|d| !d.is_empty()).unwrap_or(s(it, "occurred_at"));
    raw.get(..10)?.parse().ok()
}

fn rows_of(data: &Value, slots: &[(String, String)], today: Date) -> Vec<MealDay> {
    let mut out: Vec<MealDay> = list(data, "items")
        .iter()
        .filter_map(|it| {
            let id = Some(id(it, "id")).filter(|i| !i.is_empty())?;
            let day = day_of(it)?;
            let props = get(it, "props");
            let cells = slots.iter().map(|(name, _)| shown(props.and_then(|p| get(p, name)))).collect();
            Some(MealDay { href: format!("{ITEM}{id}"), id, day, label: day_label(day, today), near: near(day, today), cells })
        })
        .collect();
    out.sort_by(|a, b| b.day.cmp(&a.day).then_with(|| b.id.len().cmp(&a.id.len()).then_with(|| b.id.cmp(&a.id))));
    out
}

pub async fn load(web: &Web, who: &Caller, ask: &Ask<'_>) -> Doc {
    let q = ask.q.unwrap_or("").trim();
    if q.chars().count() > QUERY_MAX {
        return Doc::fail(422, "too_long", None);
    }
    let n = shown_n(ask.n);
    let today = today_of(web);
    let limit = if q.is_empty() { n } else { MAX };
    let b = bearer(who, || web.cfg.owner_token());
    let got = web.api.get(b, format!("/type/items?type={}&limit={limit}", quote_plus(TYPE))).await;
    let (data, has_type) = match got {
        Ok(v) => (v, true),
        // 틀이 아직 없으면 빈 표다(적기도 없다: 끼니 칸을 모른다)
        Err(ApiFail::Refused(404, _)) => (Value::Null, false),
        Err(e) => {
            let (code, why) = e.status();
            return Doc::fail(code, why, None);
        }
    };
    let slots = slots_of(&data);
    let mut days = rows_of(&data, &slots, today);
    let total = if q.is_empty() {
        match get(&data, "total") {
            Some(Value::Int(t)) => t.parse().unwrap_or(days.len()),
            _ => days.len(),
        }
    } else {
        days.retain(|d| matches(d, q));
        days.len()
    };
    days.truncate(n);
    let more = total.saturating_sub(days.len());
    let you = You::of(who);
    let key = engram_cli::ids::uuid4().replace('-', "");
    let add = has_type
        .then(|| Act::new(find("write"), &[], true))
        .flatten()
        .map(|a| a.named(words::MEAL_ADD).with("kind", Some("meal".to_owned())));
    let view = MealsView {
        find: FindBar {
            action: PATH.to_owned(),
            label: words::MEALS_FIND_LABEL,
            placeholder: words::MEALS_FIND_PLACEHOLDER,
            q: q.to_owned(),
            keep: Vec::new(),
            chips: Vec::new(),
        },
        slots: slots.into_iter().map(|(_, label)| label).collect(),
        days,
        add,
        key: Some(key.clone()),
        more,
        more_href: (more > 0 && n < MAX).then(|| href(q, n + STEP)),
        empty: if q.is_empty() { words::MEALS_EMPTY } else { words::MEALS_EMPTY_FIND },
    };

    let mut d = Doc::page(PATH, format!("{} | {}", words::STARS_MEALS, words::STARS_TITLE), Tab::Stars, you);
    d.blocks.push(Block::Star(Box::new(StarHead {
        id: None,
        name: words::STARS_MEALS.to_owned(),
        crumbs: vec![(words::STARS_TITLE.to_owned(), stars::PATH.to_owned())],
        counts: Vec::new(),
        note: None,
        split: None,
        split_open: None,
        fix_open: None,
        rename_open: None,
        merge_open: None,
        merged: None,
        chips: Vec::new(),
    })));
    d.blocks.push(Block::Meals(Box::new(view)));
    d.toast = toast_at(&d, &ask.flash, Some(PATH));
    d.stars = Some(StarsPage { side: Some(format!("{}?part={}", stars::PATH, stars::PART)) });
    d.capture_key = Some(key);
    d
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paging_and_address() {
        assert_eq!(shown_n(None), 50);
        assert_eq!(shown_n(Some("x")), 50);
        assert_eq!(shown_n(Some("10")), 50);
        assert_eq!(shown_n(Some("60")), 100);
        assert_eq!(shown_n(Some("99999")), 1000);
        assert_eq!(href("", 50), PATH);
        assert_eq!(href("비빔 밥", 100), format!("{PATH}?q=%EB%B9%84%EB%B9%94+%EB%B0%A5&n=100"));
    }

    #[test]
    fn rows_follow_type_slots_newest_first() {
        let data = engram_core::json::loads(
            r#"{"type": {"name": "식단", "props": [{"name": "아침"}, {"name": "점심", "label": "낮"}, {"name": "메모", "hidden": true}]},
                "total": 2, "items": [
                  {"id": 7, "day": "2026-12-27", "props": {"점심": "국수", "메모": "숨김"}},
                  {"id": 9, "day": "2026-12-28", "props": {"아침": ["빵", "우유"]}},
                  {"id": 3, "day": null, "props": {}}]}"#,
        )
        .unwrap();
        let slots = slots_of(&data);
        assert_eq!(slots, vec![("아침".to_owned(), "아침".to_owned()), ("점심".to_owned(), "낮".to_owned())]);
        let rows = rows_of(&data, &slots, "2026-12-28".parse().unwrap());
        assert_eq!(rows.len(), 2);
        assert_eq!(
            (rows[0].id.as_str(), rows[0].near, rows[0].cells.clone()),
            ("9", Some(words::TODAY), vec!["빵, 우유".to_owned(), String::new()])
        );
        assert_eq!((rows[1].href.as_str(), rows[1].cells.clone()), ("/items/7", vec![String::new(), "국수".to_owned()]));
    }
}
