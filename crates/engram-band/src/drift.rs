//! 조용한 변경 띠(D-7674). API `/drift`(`ops.drift_days`) 답으로 낡은 지식 노트, 긴 노트 덮어쓰기 거절, 칸 채우기의 본문 변경을 본다.

use engram_core::json::Value;

use engram_base::v::get;

/// 칸 채우기 띠: 오늘 본문을 바꾼 횟수가 이만큼 넘고, 앞 날들 가운데 값의 이 배수보다 많으면 띄운다.
const FILL_MIN: i64 = 3;
const FILL_RISE: i64 = 2;

fn num(d: &Value, k: &str) -> Option<i64> {
    match get(d, k) {
        Ok(Value::Int(n)) => n.parse::<i64>().ok(),
        _ => None,
    }
}

/// 낡은 지식 노트 줄의 앞머리. 띠가 이 줄을 맨 앞에 보이면 시스템 화면의 그 목록(#stale)으로 바로 간다(D-7960).
pub const STALE_LINE: &str = "30일 넘게 수정 안 한 지식 노트";

/// 띠에 적을 줄. 답 모양이 다르면(옛 API) 아무것도 적지 않는다.
pub fn alarms(d: &Value) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(n) = num(d, "old_knowledge").filter(|n| *n > 0) {
        out.push(format!("{STALE_LINE} {n}개"));
    }
    let Ok(Value::List(rows)) = get(d, "rows") else { return out };
    // 긴 노트 덮어쓰기 거절(D-7701): 오늘 한 건이라도 있으면 띄운다. 거절된 저장은 글을 잃지 않았지만 쓴 쪽은 모를 수 있다
    if let Some(n) = rows.first().and_then(|r| num(r, "cuts")).filter(|n| *n > 0) {
        out.push(format!("긴 노트 덮어쓰기 거절 오늘 {n}건"));
    }
    let fills: Vec<i64> = rows.iter().filter_map(|r| num(r, "fills")).collect();
    if let Some((&today, before)) = fills.split_first()
        && !before.is_empty()
    {
        let mut base = before.to_vec();
        base.sort_unstable();
        let mid = base[base.len() / 2];
        if today >= FILL_MIN && today > mid * FILL_RISE {
            out.push(format!("칸 채우기가 본문을 자주 바꿈(오늘 {today}번, 평소 {mid}번)"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use engram_core::json;
    use engram_testkit::json as j;

    fn d(old: i64, fills: &[i64]) -> Value {
        let rows: Vec<_> = fills.iter().map(|n| j!({"day": "d", "fills": n})).collect();
        json::loads(&j!({"days": 8, "old_knowledge": old, "rows": rows}).to_string()).unwrap()
    }

    #[test]
    fn old_notes_show_as_a_count_only() {
        assert_eq!(alarms(&d(4, &[0, 0])), ["30일 넘게 수정 안 한 지식 노트 4개"]);
        assert!(alarms(&d(0, &[0, 0])).is_empty(), "0 이면 안 보인다");
    }

    #[test]
    fn fills_alarm_when_today_doubles_the_usual() {
        assert_eq!(alarms(&d(0, &[7, 3, 2, 3, 4])), ["칸 채우기가 본문을 자주 바꿈(오늘 7번, 평소 3번)"]);
        assert!(alarms(&d(0, &[6, 3, 2, 3, 4])).is_empty(), "두 배가 안 되면 안 띄운다");
        assert!(alarms(&d(0, &[2, 0, 0, 0])).is_empty(), "적은 날은 안 띄운다");
        assert_eq!(alarms(&d(0, &[3, 0, 0, 1])), ["칸 채우기가 본문을 자주 바꿈(오늘 3번, 평소 0번)"]);
        assert!(alarms(&d(0, &[9])).is_empty(), "견줄 날이 없으면 안 띄운다");
        assert!(alarms(&Value::Null).is_empty());
    }

    #[test]
    fn long_body_cuts_alarm_on_any_today() {
        let rows = |cuts: &[i64]| {
            let rows: Vec<_> = cuts.iter().map(|n| j!({"day": "d", "fills": 0, "cuts": n})).collect();
            json::loads(&j!({"days": 8, "old_knowledge": 0, "rows": rows}).to_string()).unwrap()
        };
        assert_eq!(alarms(&rows(&[2, 0])), ["긴 노트 덮어쓰기 거절 오늘 2건"]);
        assert_eq!(alarms(&rows(&[1])), ["긴 노트 덮어쓰기 거절 오늘 1건"], "한 건이어도, 견줄 날이 없어도 띄운다");
        assert!(alarms(&rows(&[0, 5])).is_empty(), "어제 것만 있으면 안 띄운다");
        assert!(alarms(&d(0, &[0, 0])).is_empty(), "cuts 가 없는 옛 답은 조용하다");
    }
}
