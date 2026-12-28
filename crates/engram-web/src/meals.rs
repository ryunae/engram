//! 식단 표(`/about/_meals`, 별자리 안). 옛 화면의 틀 표(`/types/items?type=식단`)와 첫 화면 식단 칸을 옮겼다(2026-12-28).
//! 날마다 한 줄(새 날부터), 끼니마다 한 칸. 칸 이름은 틀 「식단」의 칸 그대로다. 줄을 누르면 그날 항목 화면이고, 칸 고치기는
//! 거기서 한다(틀 칸 고치기). 읽기는 `views::meals`, HTML 은 `parts::meals`.

use engram_core::json::Value;
use jiff::civil::Date;

use crate::doc::{Act, FindBar, act_value, find_bar_json, find_bar_md, inline};
use crate::{role, words};

/// 식단 틀 이름(하루 한 항목, 끼니마다 칸).
pub const TYPE: &str = "식단";

/// 하루 한 줄.
#[derive(Clone, Debug)]
pub struct MealDay {
    pub id: String,
    pub day: Date,
    /// `12월 28일 월`.
    pub label: String,
    /// 오늘, 어제.
    pub near: Option<&'static str>,
    /// 끼니 칸 값(`MealsView::slots` 와 같은 차례, 빈 칸은 빈 글).
    pub cells: Vec<String>,
    pub href: String,
}

#[derive(Clone, Debug)]
pub struct MealsView {
    /// 식단에서 찾기(공용 찾기 칸). 적기 칸 아래, 표 위에 놓인다.
    pub find: FindBar,
    /// 끼니 칸 이름(틀의 칸 차례, 아침 점심 저녁 간식).
    pub slots: Vec<String>,
    pub days: Vec<MealDay>,
    /// 식단 적기(`write`, 칸 kind=meal). 틀이 없으면 없다.
    pub add: Option<Act>,
    pub key: Option<String>,
    /// 보이지 않은 날 수와 더 보는 주소.
    pub more: usize,
    pub more_href: Option<String>,
    pub empty: &'static str,
}

/// 줄의 날 이름(`12월 28일 월`). 올해가 아니면 해까지.
pub fn day_label(d: Date, today: Date) -> String {
    format!("{} {}", words::date_short(d, today.year()), words::weekday_short(d.weekday()))
}

pub fn near(d: Date, today: Date) -> Option<&'static str> {
    match d.since(today).ok().map(|s| s.get_days()) {
        Some(-1) => Some(words::YESTERDAY),
        Some(0) => Some(words::TODAY),
        _ => None,
    }
}

/// 칸 값을 화면 글로. 여러 개면 쉼표로 잇는다(옛 화면 틀 표와 같다).
pub fn shown(v: Option<&Value>) -> String {
    match v {
        None | Some(Value::Null) => String::new(),
        Some(Value::Str(s)) => s.trim().to_owned(),
        Some(Value::List(l)) => l.iter().map(|x| shown(Some(x))).filter(|x| !x.is_empty()).collect::<Vec<_>>().join(", "),
        Some(Value::Int(n)) => n.clone(),
        Some(Value::Float(f)) => f.to_string(),
        Some(Value::Bool(b)) => if *b { "예" } else { "" }.to_owned(),
        Some(_) => String::new(),
    }
}

/// 찾는 말이 날 이름이나 끼니 칸에 들었는지(크고 작은 글자는 가리지 않는다).
pub fn matches(d: &MealDay, q: &str) -> bool {
    let q = q.trim().to_lowercase();
    q.is_empty() || d.label.to_lowercase().contains(&q) || d.cells.iter().any(|c| c.to_lowercase().contains(&q))
}

pub fn to_json(v: &MealsView) -> Value {
    let days = v
        .days
        .iter()
        .map(|d| {
            Value::dict([
                ("id", Value::str(&d.id)),
                ("day", Value::str(d.day.to_string())),
                ("label", Value::str(&d.label)),
                ("near", d.near.map_or(Value::Null, Value::str)),
                ("href", Value::str(&d.href)),
                ("meals", Value::Dict(v.slots.iter().zip(&d.cells).map(|(k, c)| (k.clone(), Value::str(c))).collect())),
            ])
        })
        .collect();
    Value::dict([
        ("role", Value::str(role::MEALS)),
        ("find", find_bar_json(&v.find)),
        ("slots", Value::List(v.slots.iter().map(Value::str).collect())),
        ("days", Value::List(days)),
        ("more", Value::Int(v.more.to_string())),
        ("more_href", v.more_href.as_deref().map_or(Value::Null, Value::str)),
        ("empty", if v.days.is_empty() { Value::str(v.empty) } else { Value::Null }),
        ("add", v.add.as_ref().map_or(Value::Null, act_value)),
    ])
}

pub fn to_md(v: &MealsView) -> String {
    let mut out = String::new();
    if let Some(a) = &v.add {
        let fields: String = a.fields.iter().filter(|(k, _)| *k != "key" && *k != "back").map(|(k, v)| format!(" {k}={v}")).collect();
        out.push_str(&format!(
            "- {}: `{} {}`{fields} text=\"{}\" ({})\n\n",
            words::MEAL_ADD_LABEL,
            a.action.method.as_str(),
            a.path,
            words::MEAL_ADD_PLACEHOLDER,
            crate::doc::who_words(a.action.who)
        ));
    }
    out.push_str(&find_bar_md(&v.find));
    if v.days.is_empty() {
        out.push_str(&format!("{}\n\n", v.empty));
        return out;
    }
    out.push_str(&format!("| {} | {} |\n", words::MEALS_DAY, v.slots.iter().map(|s| inline(s)).collect::<Vec<_>>().join(" | ")));
    out.push_str(&format!("|---|{}\n", "---|".repeat(v.slots.len())));
    for d in &v.days {
        let near = d.near.map(|n| format!(" ({n})")).unwrap_or_default();
        let cells: Vec<String> = d.cells.iter().map(|c| inline(c)).collect();
        out.push_str(&format!("| [{}{near}]({}) | {} |\n", d.label, d.href, cells.join(" | ")));
    }
    out.push('\n');
    if let Some(h) = &v.more_href {
        out.push_str(&format!("- [{}]({h})\n\n", words::more_link(v.more)));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> Date {
        s.parse().unwrap()
    }

    #[test]
    fn labels_and_values() {
        let today = d("2026-12-28");
        assert_eq!(day_label(d("2026-12-28"), today), "12월 28일 월");
        assert_eq!(day_label(d("2025-12-31"), today), "2025년 12월 31일 수");
        assert_eq!(near(d("2026-12-27"), today), Some(words::YESTERDAY));
        assert_eq!(near(d("2026-12-26"), today), None);
        assert_eq!(shown(Some(&Value::List(vec![Value::str("밥"), Value::str(" "), Value::str("국")]))), "밥, 국");
        assert_eq!(shown(Some(&Value::Null)), "");
        let row = MealDay {
            id: "1".into(),
            day: today,
            label: "12월 28일 월".into(),
            near: None,
            cells: vec!["비빔밥".into(), String::new()],
            href: "/items/1".into(),
        };
        assert!(matches(&row, "비빔") && matches(&row, "12월 28") && matches(&row, " ") && !matches(&row, "김치"));
    }
}
