//! 요청이 끝나는 방식.

use engram_core::json::Value;
use engram_core::pg::PgFail;
use indexmap::IndexMap;

pub type D = IndexMap<String, Value>;
pub type Q = IndexMap<String, Vec<String>>;
pub type R<T = Value> = Result<T, Fail>;

#[derive(Debug)]
pub enum Fail {
    /// `BadRequest`
    Bad(String),
    /// `KbReject`. 이유 코드와 응답에 덧붙일 본문.
    Reject(String, D),
    /// `Secret`
    Secret(&'static str),
    /// `PgError`
    Db,
    /// 그 밖의 예외. 값이 섞이지 않게 예외 이름만 로그에 남긴다.
    Crash(&'static str),
}

pub fn reject(reason: &str) -> Fail {
    Fail::Reject(reason.to_owned(), D::new())
}

pub fn bad(detail: impl Into<String>) -> Fail {
    Fail::Bad(detail.into())
}

impl From<PgFail> for Fail {
    fn from(e: PgFail) -> Fail {
        match e {
            PgFail::Reject(reason) => Fail::Reject(reason, D::new()),
            PgFail::Error => Fail::Db,
            PgFail::Timeout => Fail::Crash("TimeoutExpired"),
            PgFail::NotJson => Fail::Crash("JSONDecodeError"),
        }
    }
}

/// 봇이 자주 틀리는 거절에 붙이는 「다음에 할 명령」 한 줄. 답의 `next` 칸으로 나간다.
pub fn next_step(reason: &str) -> Option<&'static str> {
    Some(match reason {
        "not_claimed" => "먼저 잡아요: engram-cli work claim <id> --actor <이름표>",
        "claimed" => "다른 봇이나 다른 세션이 잡고 있어요. engram-cli get <id> 로 누가 잡았는지 보고 다른 일을 잡아요",
        "ledger_moved" => "회계는 따로 도는 서버(registro)로 옮겼어요. 여기서는 받은 내역 넣기만 돼요",
        "ledger_down" => "회계 서버에 못 넣었어요. 같은 줄을 나중에 다시 보내면 한 번만 들어가요",
        "unknown_project" => "engram-cli projects 로 있는 이름을 확인해요. 프로젝트를 새로 만들지 않아요",
        _ => return None,
    })
}

/// `STATUS.get(reason, 409)`.
pub fn status(reason: &str) -> u16 {
    match reason {
        "host_mismatch" | "epoch_mismatch" | "not_owner" | "actor_mismatch" | "token_scope" | "memory_owner_only" => 403,
        "bad_token" | "token_required" => 401,
        "meta_missing" | "ledger_down" => 503,
        "read_only" => 423,
        "ledger_moved" => 410,
        "not_found" | "connection_off" => 404,
        "empty_query"
        | "unknown_actor"
        | "invalid_change"
        | "bad_star_name"
        | "invalid_occurred_at"
        | "future_occurred_at"
        | "before_creation"
        | "invalid_props"
        | "invalid_status"
        | "invalid_type"
        | "invalid_link"
        | "invalid_event_range"
        | "not_a_project"
        | "not_manuscript"
        | "unknown_model"
        | "unknown_account"
        | "unknown_entity"
        | "unknown_module"
        | "project_via_capture"
        | "unknown_routine"
        | "tag_same"
        | "tag_no_scope"
        | "bad_via"
        | "via_required" => 400,
        "ungated_write" => 500,
        _ => 409,
    }
}

#[cfg(test)]
mod tests {
    use super::status;

    /// 거절 코드마다의 HTTP 상태. `status` 가 맞춰야 할 답이다.
    const PY_STATUS: &[(&str, u16)] = &[
        ("host_mismatch", 403),
        ("epoch_mismatch", 403),
        ("meta_missing", 503),
        ("read_only", 423),
        ("ledger_moved", 410),
        ("ledger_down", 503),
        ("version_conflict", 409),
        ("already_exists", 409),
        ("not_found", 404),
        ("connection_off", 404),
        ("empty_query", 400),
        ("unknown_actor", 400),
        ("invalid_change", 400),
        ("bad_star_name", 400),
        ("invalid_occurred_at", 400),
        ("future_occurred_at", 400),
        ("before_creation", 400),
        ("source_key_reused", 409),
        ("invalid_props", 400),
        ("invalid_status", 400),
        ("invalid_type", 400),
        ("invalid_link", 400),
        ("invalid_event_range", 400),
        ("not_a_project", 400),
        ("project_via_capture", 400),
        ("unknown_project", 409),
        ("unknown_area", 409),
        ("unknown_with", 409),
        ("alias_taken", 409),
        ("claimed", 409),
        ("not_claimed", 409),
        ("parent_exists", 409),
        ("link_cycle", 409),
        ("type_in_use", 409),
        ("ungated_write", 500),
        ("purge_closed", 409),
        ("purge_entangled", 409),
        ("purge_changed", 409),
        ("not_owner", 403),
        ("memory_owner_only", 403),
        ("too_many_proposals", 409),
        ("actor_mismatch", 403),
        ("token_scope", 403),
        ("bad_token", 401),
        ("token_required", 401),
        ("unknown_routine", 400),
        ("unknown_model", 400),
        ("unknown_module", 400),
        ("routine_exists", 409),
        ("tag_protected", 409),
        ("tag_same", 400),
        ("tag_no_scope", 400),
        ("tag_undone", 409),
        ("waiting", 409),
        ("blocked", 409),
        ("done", 409),
        ("reserved", 409),
    ];

    /// 054 의 일정 기간 거절은 잘못 보낸 값이라 400 이다.
    #[test]
    fn event_range_is_400() {
        let sql = include_str!("../../../engram/migrations/054_event_end_day.sql");
        assert!(sql.contains("kb_reject:invalid_event_range"));
        assert_eq!(status("invalid_event_range"), 400);
    }

    #[test]
    fn frequent_rejections_carry_the_next_command() {
        for (reason, word) in [("not_claimed", "work claim"), ("claimed", "engram-cli get"), ("unknown_project", "engram-cli projects")] {
            assert!(super::next_step(reason).is_some_and(|n| n.contains(word)), "{reason}");
        }
        assert_eq!(super::next_step("waiting"), None);
    }

    #[test]
    fn via_status_is_400() {
        assert_eq!(status("bad_via"), 400);
        assert_eq!(status("via_required"), 400);
    }

    /// S1·S2. 실행 파일 안 함수라 통합 시험 대신 여기서 본다.
    #[test]
    fn foundation_api_status() {
        let mut c = engram_testkit::Checks::new("foundation_api S");
        let sql = include_str!("../../../engram/migrations/009_projects_types_links.sql");
        let mut codes: Vec<&str> = sql
            .match_indices("kb_reject:")
            .filter_map(|(i, m)| {
                let tail = &sql[i + m.len()..];
                let end = tail.find(|ch: char| !(ch.is_ascii_lowercase() || ch == '_')).unwrap_or(tail.len());
                (end > 0).then(|| &tail[..end])
            })
            .collect();
        codes.sort();
        codes.dedup();
        let py = |k: &str| PY_STATUS.iter().find(|r| r.0 == k).map(|r| r.1);
        let off: Vec<&&str> = codes.iter().filter(|k| py(k) != Some(status(k))).collect();
        c.check_d("S1 009 의 거절 코드는 모두 STATUS 에 있다", !codes.is_empty() && off.is_empty(), format!("{off:?}"));
        let want = [
            ("invalid_props", 400),
            ("invalid_status", 400),
            ("invalid_type", 400),
            ("invalid_link", 400),
            ("not_a_project", 400),
            ("project_via_capture", 400),
            ("unknown_project", 409),
            ("unknown_area", 409),
            ("alias_taken", 409),
            ("parent_exists", 409),
            ("link_cycle", 409),
            ("type_in_use", 409),
            ("ungated_write", 500),
        ];
        let off: Vec<_> = want.iter().filter(|(k, s)| status(k) != *s).collect();
        c.check_d("S2 새 거절 코드의 HTTP 상태", off.is_empty(), format!("{off:?}"));
    }
}
