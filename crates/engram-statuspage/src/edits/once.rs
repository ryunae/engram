//! API·DB 에 중복 막는 열쇠 칸이 없는 만들기(원고 스냅샷 `ms-snap`, 공유 링크 `make`·`form`)를 화면 서버가 한 번만 보내게 한다.
//!
//! 화면은 누름 한 번에 `request_id` 하나를 짓고, 답을 못 받아 다시 누르면 같은 열쇠로 보낸다(폰이 tailnet 에서 끊길 때).
//! 같은 동작·같은 글·같은 열쇠가 [`ONCE_FOR`] 안에 다시 오면 API 를 부르지 않고 처음 답을 돌려준다. 같은 열쇠가 겹쳐 오면
//! 뒤의 것은 앞의 것이 끝날 때까지 기다렸다 그 답을 받는다. 처음 것이 실패했으면 남기지 않아 다시 하게 둔다.
//! 화면 서버 안에만 두니 화면 서버를 다시 띄우면 잊는다. 화면 서버와 API 사이(같은 맥 안)가 끊긴 것은 막지 못한다.

use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex, PoisonError};
use std::time::{Duration, Instant};

use engram_core::json::Value;

use super::{E, Edit};
use crate::v::str_of;

/// 같은 열쇠를 기억하는 동안. 화면의 「다시 해 주세요」 뒤 다시 누르기에 넉넉하다.
pub const ONCE_FOR: Duration = Duration::from_secs(600);

type Slot = Arc<Mutex<Option<Value>>>;
static SEEN: LazyLock<Mutex<HashMap<String, (Instant, Slot)>>> = LazyLock::new(Mutex::default);

/// `edit` 에 열쇠가 있으면 한 번만 `run` 하고, 없으면 그냥 `run` 한다.
pub fn once(edit: &Edit, run: impl FnOnce() -> E<Value>) -> E<Value> {
    let Value::Str(key) = &edit.request_id else { return run() };
    once_by(&format!("{}:{}", edit.op, str_of(&edit.id)), Some(key), run)
}

/// [`once`] 와 같되 무엇에 대한 열쇠인지(`scope`)를 부르는 쪽이 정한다. 열쇠가 없으면 그냥 `run` 한다.
pub fn once_by(scope: &str, key: Option<&str>, run: impl FnOnce() -> E<Value>) -> E<Value> {
    let Some(key) = key else { return run() };
    let slot = {
        let mut seen = SEEN.lock().unwrap_or_else(PoisonError::into_inner);
        let now = Instant::now();
        seen.retain(|_, (at, _)| now.duration_since(*at) < ONCE_FOR);
        seen.entry(format!("{scope}:{key}")).or_insert_with(|| (now, Slot::default())).1.clone()
    };
    let mut got = slot.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(first) = got.as_ref() {
        return Ok(first.clone());
    }
    let out = run()?;
    *got = Some(out.clone());
    Ok(out)
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;
    use crate::edits::{Changes, Fail, Refused};

    fn n(i: i64) -> Value {
        Value::Int(i.to_string())
    }

    fn snap(id: i64, key: Option<&str>) -> Edit {
        Edit {
            op: "ms-snap".to_owned(),
            id: n(id),
            version: Value::Null,
            changes: Changes::new(),
            request_id: key.map_or(Value::Null, Value::str),
        }
    }

    #[test]
    fn same_key_runs_once_and_gives_the_first_answer() {
        let runs = Cell::new(0);
        let run = |k: i64| {
            runs.set(runs.get() + 1);
            Ok(n(k))
        };
        let key = "0123456789abcdef0123456789abcd01";
        assert_eq!(once(&snap(7, Some(key)), || run(1)).ok(), Some(n(1)));
        assert_eq!(once(&snap(7, Some(key)), || run(2)).ok(), Some(n(1)), "다시 와도 처음 답");
        assert_eq!(runs.get(), 1);
        assert_eq!(once(&snap(8, Some(key)), || run(3)).ok(), Some(n(3)), "다른 글은 따로");
        assert_eq!(once(&snap(7, None), || run(4)).ok(), Some(n(4)), "열쇠가 없으면 늘 보낸다");
        assert_eq!(once(&snap(7, None), || run(5)).ok(), Some(n(5)));
        assert_eq!(runs.get(), 4);
    }

    #[test]
    fn failed_first_try_is_not_kept() {
        let key = "0123456789abcdef0123456789abcd02";
        let failed = once(&snap(9, Some(key)), || Err(Fail::Refused(Refused::new("api_down"))));
        assert!(failed.is_err());
        assert_eq!(once(&snap(9, Some(key)), || Ok(n(1))).ok(), Some(n(1)), "실패한 것은 남기지 않아 다시 한다");
        assert_eq!(once(&snap(9, Some(key)), || Ok(n(2))).ok(), Some(n(1)));
    }
}
