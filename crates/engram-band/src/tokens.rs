//! 봇 토큰 만료 경고. 토큰은 만들 때 정한 날(기본 30일, 최대 366일)에 끊기고, 끊긴 날 봇 쓰기와 화면의 회계 읽기가 401 로 멈춘다.
//! 시스템 화면과 장애 띠가 그 전에 알려 준다. `auth.token_list()` 의 답(옛 화면은 psql, 새 화면은 API `GET /band`)을 읽기만 한다(해시는 그 함수가 내지 않는다).
//! 이름표마다 끊지 않은 토큰 가운데 가장 늦은 만료일을 본다. 새 토큰으로 바꿔 두었으면 옛 토큰은 경고하지 않는다.

use std::collections::BTreeMap;

use engram_core::json::Value;

use engram_base::date::parse_stamp;
use engram_base::v::{get, truthy};

/// 만료가 이 날 수 안이면 경고한다.
pub const WARN_DAYS: i64 = 14;
/// 만료된 지 이보다 오래된 이름표는 안 쓰는 것으로 보고 경고하지 않는다.
const FORGET_DAYS: i64 = 30;
const DAY_MICROS: i64 = 86_400_000_000;

/// 곧 끊기거나 이미 끊긴 이름표. `days` 는 남은 날(내림), 음수면 만료된 뒤다.
#[derive(Clone, Debug, PartialEq)]
pub struct Soon {
    pub actor: String,
    pub days: i64,
}

/// `auth.token_list()` 의 답에서 경고할 이름표를 남은 날이 적은 순으로.
pub fn soon(list: &Value, now_micros: i64) -> Vec<Soon> {
    let Value::List(rows) = list else { return Vec::new() };
    let mut last: BTreeMap<&str, i64> = BTreeMap::new();
    for r in rows {
        let (Ok(Value::Str(actor)), Ok(Value::Str(until)), Ok(revoked)) = (get(r, "actor"), get(r, "expires_at"), get(r, "revoked_at"))
        else {
            continue;
        };
        if truthy(revoked) {
            continue;
        }
        let Some((t, true)) = parse_stamp(until) else { continue };
        let slot = last.entry(actor).or_insert(i64::MIN);
        *slot = (*slot).max(t.micros);
    }
    let mut out: Vec<Soon> = last
        .into_iter()
        .map(|(actor, until)| Soon { actor: actor.to_owned(), days: (until - now_micros).div_euclid(DAY_MICROS) })
        .filter(|s| s.days < WARN_DAYS && s.days >= -FORGET_DAYS)
        .collect();
    out.sort_by(|a, b| a.days.cmp(&b.days).then_with(|| a.actor.cmp(&b.actor)));
    out
}

fn left(days: i64) -> String {
    match days {
        d if d < 0 => "만료됨".to_owned(),
        0 => "오늘 만료".to_owned(),
        d => format!("{d}일 남음"),
    }
}

/// 시스템 화면에 적는 한 줄. 없으면 None.
pub fn line(soon: &[Soon]) -> Option<String> {
    if soon.is_empty() {
        return None;
    }
    let each: Vec<String> = soon.iter().map(|s| format!("{} {}", s.actor, left(s.days))).collect();
    Some(format!("토큰 만료 확인 필요({})", each.join(", ")))
}

/// 장애 띠에 적는 짧은 말. 없으면 None.
pub fn alarm(soon: &[Soon]) -> Option<String> {
    let first = soon.first()?;
    Some(if first.days < 0 { format!("토큰 만료 {}개", soon.len()) } else { format!("토큰 만료 임박 {}개", soon.len()) })
}

pub fn values(soon: &[Soon]) -> Value {
    Value::List(soon.iter().map(|s| Value::dict([("actor", Value::str(&s.actor)), ("days", Value::int(s.days.into()))])).collect())
}

/// `values` 가 만든 목록을 되읽는다(시스템 화면).
pub fn of_values(v: &Value) -> Vec<Soon> {
    let Value::List(rows) = v else { return Vec::new() };
    rows.iter()
        .filter_map(|r| match (get(r, "actor"), get(r, "days")) {
            (Ok(Value::Str(actor)), Ok(Value::Int(days))) => Some(Soon { actor: actor.clone(), days: days.parse().ok()? }),
            _ => None,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use engram_core::json;

    use super::*;

    fn now() -> i64 {
        parse_stamp("2026-12-02T12:00:00+09:00").unwrap().0.micros
    }

    #[test]
    fn warns_per_name_by_the_latest_token_that_is_not_revoked() {
        let list = json::loads(
            r#"[{"actor": "claude-code", "expires_at": "2026-12-05T03:00:00+00:00", "revoked_at": null},
                {"actor": "user", "expires_at": "2026-12-10T03:00:00+00:00", "revoked_at": null},
                {"actor": "user", "expires_at": "2027-11-28T03:00:00+00:00", "revoked_at": null},
                {"actor": "box", "expires_at": "2026-12-02T09:00:00+00:00", "revoked_at": null},
                {"actor": "box", "expires_at": "2027-11-28T03:00:00+00:00", "revoked_at": "2026-11-29T03:00:00+00:00"},
                {"actor": "old", "expires_at": "2026-11-30T03:00:00+00:00", "revoked_at": null},
                {"actor": "gone", "expires_at": "2026-10-01T03:00:00+00:00", "revoked_at": null},
                {"actor": "far", "expires_at": "2026-12-16T03:00:01+00:00", "revoked_at": null},
                {"actor": "broken", "expires_at": "어제", "revoked_at": null}]"#,
        )
        .unwrap();
        let got = soon(&list, now());
        let want = [("old", -2), ("box", 0), ("claude-code", 3)].map(|(a, d)| Soon { actor: a.to_owned(), days: d });
        assert_eq!(got, want, "새 토큰이 있는 user, 끊은 토큰, 오래전에 끝난 이름표, 14일 넘게 남은 것은 뺀다");
        assert_eq!(line(&got).unwrap(), "토큰 만료 확인 필요(old 만료됨, box 오늘 만료, claude-code 3일 남음)");
        assert_eq!(alarm(&got).unwrap(), "토큰 만료 3개");
        assert_eq!(alarm(&got[1..]).unwrap(), "토큰 만료 임박 2개");
        assert_eq!(of_values(&values(&got)), got);
    }

    #[test]
    fn nothing_to_say_without_tokens_or_with_a_broken_answer() {
        assert!(soon(&Value::Null, now()).is_empty());
        assert!(soon(&json::loads("[]").unwrap(), now()).is_empty());
        assert_eq!(line(&[]), None);
        assert_eq!(alarm(&[]), None);
    }
}
