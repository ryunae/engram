//! 복원 점검 결과 파일(`last-restore-check.json`)로 본 띠 줄. 결과 파일은 `engram-restore` 가 쓴다.

use engram_base::v::{R, Value, get, truthy};

/// state 폴더 안 결과 파일 이름.
pub const RESULT: &str = "last-restore-check.json";

/// 결과 파일의 `notes` 로 본 장애 띠 글. 없거나(null) 어긋남이 0 이면 None.
pub fn notes_alarm(n: &Value) -> Option<&'static str> {
    if get(n, "why").is_ok_and(truthy) {
        return Some("노트 정합성 확인 실패");
    }
    ["version_drift", "vector_drift"].iter().any(|k| get(n, k).is_ok_and(truthy)).then_some("노트 정합성 어긋남")
}

/// 결과 파일의 `share` 로 본 장애 띠 글. 없거나(null) 열린 것이 0 이면 None.
pub fn share_alarm(n: &Value) -> Option<&'static str> {
    if get(n, "why").is_ok_and(truthy) {
        return Some("공유 역할 권한 확인 실패");
    }
    ["usage", "execute"].iter().any(|k| get(n, k).is_ok_and(truthy)).then_some("공유 역할 권한 어긋남")
}

/// 장부 검사 결과가 통과인가. 장부가 없으면(null) 통과, 운영·복원 중 하나라도 ok 가 아니면 실패.
/// 복원이 앞 단계에서 실패해 복원 쪽이 null 이면 그쪽은 이미 다른 사유로 실패다.
pub fn ledger_ok(l: &Value) -> R<bool> {
    if *l == Value::Null {
        return Ok(true);
    }
    for side in ["live", "restored"] {
        let v = get(l, side)?;
        if *v != Value::Null && !truthy(get(v, "ok")?) {
            return Ok(false);
        }
    }
    Ok(true)
}
