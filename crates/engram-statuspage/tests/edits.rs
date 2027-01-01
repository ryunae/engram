//! 화면에서 고치기(edits)의 판정과 `/edit` 손잡이의 문들.
//!
//! `Edits` 시험은 함수를 `--calls` 로 부른다. `edits.device` 는 `run` 대신 같은 답을 내는 가짜
//! tailscale 프로그램을 준다. `Gates` 시험은 가짜 API 와 가짜 tailscale(셸 스크립트)을 두고 실행 파일 화면을 띄운다.
//! 실행 파일의 제한 시간(요청 10초, API 30초)은 고정이라 그만큼 기다린다.

mod common;

use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use common::{Calls, Fail, Screen, answer_of, ascii_json, connect, fake_tailscale, head, nfd, read_all, send, with, without};
use engram_testkit::fake::{Fake, Reply};
use engram_testkit::{Tmp, Value, json};

const RID: &str = "0123456789abcdef0123456789abcdef";
/// `str(ipaddress.ip_network("100.64.0.0/10")[9])`. 주소를 글로 적지 않는다(공개 저장소 경계 검사).
fn ip() -> String {
    std::net::Ipv4Addr::from(u32::from(std::net::Ipv4Addr::new(100, 64, 0, 0)) + 9).to_string()
}
const EDIT: [(&str, &str); 2] = [("X-Engram-Edit", "1"), ("Content-Type", "application/json")];
/// `edits.BODY_MAX`.
const BODY_MAX: usize = 256 * 1024;

fn task() -> Value {
    json!({"id": 7, "kind": "task", "version": 1, "title": "가계부", "day": null, "status": "todo", "project_id": null, "project": null})
}

fn done() -> Value {
    json!({"op": "done", "id": 7, "version": 1})
}

fn check_op() -> Value {
    json!({"op": "check", "day": "2026-10-30", "key": "r2", "label": "산책", "done": true, "request_id": RID})
}

fn add_yoga() -> Value {
    json!({"op": "routine", "act": "add", "version": 3, "name": "요가", "days": [3, 1]})
}

fn set_piano() -> Value {
    json!({"op": "routine", "act": "set", "version": 3, "key": "r1", "days": [2]})
}

/// `Edit(op, id, version, changes, request_id)`.
fn edit(op: &str, id: Value, version: Value, changes: Value, request_id: Value) -> Value {
    json!({"op": op, "id": id, "version": version, "changes": changes, "request_id": request_id})
}

/// `edits` 모듈을 부르는 `--calls` 자식.
struct E(Calls);

impl E {
    fn new() -> E {
        E(Calls::new())
    }

    fn parse(&mut self, raw: Value) -> Result<Value, Fail> {
        self.0.call("edits.parse", json!([raw]))
    }

    fn p(&mut self, raw: Value) -> Value {
        self.0.ok("edits.parse", json!([raw]))
    }

    #[allow(clippy::wrong_self_convention)] // 부르는 함수 이름 edits.to_api 를 따른다
    fn to_api(&mut self, e: &Value, owner: &str) -> Value {
        self.0.ok("edits.to_api", json!([e, owner]))
    }

    /// `to_api(parse(raw), owner)`.
    fn api(&mut self, raw: Value, owner: &str) -> Value {
        let e = self.p(raw);
        self.to_api(&e, owner)
    }

    fn answer(&mut self, raw: Value, out: Value) -> Value {
        let e = self.p(raw);
        self.0.ok("edits.answer", json!([e, out]))
    }

    fn ops(&mut self) -> HashMap<String, Value> {
        let rows = self.0.ok("edits.ops", json!([]));
        rows.as_array().unwrap().iter().map(|r| (r["name"].as_str().unwrap().to_owned(), r.clone())).collect()
    }

    fn kinds(&mut self, op: &str) -> Value {
        self.ops()[op]["kinds"].clone()
    }

    /// `f(arg)` 가 `code`, `field` 로 거절되는지 본다.
    fn refused(&mut self, f: &str, arg: Value, code: &str, field: Option<&str>) {
        match self.0.call(f, json!([arg])) {
            Err(e) => assert_eq!(e.refused(), (code.to_owned(), json!(field)), "{arg}"),
            Ok(v) => panic!("거절되지 않음 {arg} -> {v}"),
        }
    }
}

#[test]
fn test_parse_each_op() {
    let mut e = E::new();
    let title = nfd("  회의록 정리 ");
    assert_eq!(
        e.p(json!({"op": "set", "id": 7, "version": 3, "title": title, "day": null, "project_id": 12})),
        edit("set", json!(7), json!(3), json!({"title": "회의록 정리", "day": null, "project_id": 12}), Value::Null)
    );
    assert_eq!(
        e.p(json!({"op": "set", "id": 7, "version": 3, "project_id": null})),
        edit("set", json!(7), json!(3), json!({"project_id": null}), Value::Null)
    );
    assert_eq!(e.p(json!({"op": "done", "id": 7, "version": 3})), edit("done", json!(7), json!(3), json!({"status": "done"}), Value::Null));
    let top = (1i64 << 31) - 1;
    assert_eq!(
        e.p(json!({"op": "drop", "id": 7, "version": top})),
        edit("drop", json!(7), json!(top), json!({"status": "cancelled"}), Value::Null)
    );
    assert_eq!(
        e.p(json!({"op": "reopen", "id": 7, "version": 3})),
        edit("reopen", json!(7), json!(3), json!({"status": "todo"}), Value::Null)
    );
    assert_eq!(
        e.p(json!({"op": "add", "request_id": RID, "title": "우유 사기", "day": "2026-10-30"})),
        edit("add", Value::Null, Value::Null, json!({"title": "우유 사기", "day": "2026-10-30"}), json!(RID))
    );
    assert_eq!(e.p(json!({"op": "add", "request_id": RID, "title": "가".repeat(200)}))["changes"]["title"], json!("가".repeat(200)));
    // (보낸 글, NFC) — "e" + 결합 악센트만 합쳐진다
    for (kept, nfc) in [
        ("회의\u{a0}준비", "회의\u{a0}준비"),
        ("\u{1f34e} 사기", "\u{1f34e} 사기"),
        ("e\u{301}", "\u{e9}"),
        ("\u{1f9d1}\u{200d}\u{1f4bb} 코딩", "\u{1f9d1}\u{200d}\u{1f4bb} 코딩"),
        ("\u{1f3c3}\u{200d}\u{2640}\u{fe0f} 달리기", "\u{1f3c3}\u{200d}\u{2640}\u{fe0f} 달리기"),
        ("\u{2764}\u{fe0f}\u{200d}\u{1f525}", "\u{2764}\u{fe0f}\u{200d}\u{1f525}"),
        ("\u{1f3f3}\u{fe0f}\u{200d}\u{1f308}", "\u{1f3f3}\u{fe0f}\u{200d}\u{1f308}"),
        ("\u{645}\u{6cc}\u{200c}\u{62e}\u{648}\u{627}\u{647}\u{645}", "\u{645}\u{6cc}\u{200c}\u{62e}\u{648}\u{627}\u{647}\u{645}"),
    ] {
        assert_eq!(e.p(json!({"op": "add", "request_id": RID, "title": kept}))["changes"]["title"], json!(nfc), "{kept:?}");
    }
}

#[test]
fn test_parse_refusals() {
    let mut e = E::new();
    let d = json!({"op": "done", "id": 7, "version": 3});
    let add = json!({"op": "add", "request_id": RID, "title": "우유 사기"});
    let t = |s: &str| with(&add, json!({"title": s}));
    let cases = [
        (with(&d, json!({"op": "move"})), "op"),
        (with(&d, json!({"op": ["done"]})), "op"),
        (json!({"id": 7, "version": 3}), "op"),
        (with(&d, json!({"actor": "mybot"})), "actor"),
        (with(&d, json!({"title": "새 제목"})), "title"),
        (with(&add, json!({"id": 7})), "id"),
        (json!({"op": "set", "id": 7, "version": 3}), "changes"),
        (with(&d, json!({"op": "reopen", "day": null})), "day"),
        (json!({"op": "reopen", "id": 7}), "version"),
        (t(&"가".repeat(201)), "title"),
        (t(" \t "), "title"),
        (t("줄\n바꿈"), "title"),
        (t("널\x00"), "title"),
        (t("\x7f"), "title"),
        (with(&add, json!({"title": 5})), "title"),
        (t("줄\u{2028}바꿈"), "title"),
        (t("문단\u{2029}바꿈"), "title"),
        (t("\u{200b}"), "title"),
        (t("가\u{202e}나"), "title"),
        (t("\u{feff}우유"), "title"),
        (t("\u{301}"), "title"),
        (t("\u{301}\u{302} \u{303}"), "title"),
        (t("\u{3164}"), "title"),
        (t("\u{115f}\u{1160}"), "title"),
        (t("\u{2800}"), "title"),
        (t("\u{3164} \u{2800}\u{200d}"), "title"),
        (t("\u{200d}"), "title"),
        (t("\u{200e}우유"), "title"),
        (t("우유\u{2066}"), "title"),
        (t("우\u{202a}유"), "title"),
        (with(&add, json!({"day": "2026-02-30"})), "day"),
        (with(&add, json!({"day": "20261030"})), "day"),
        (with(&add, json!({"day": "\u{662}\u{660}\u{662}\u{666}-\u{661}\u{660}-\u{663}\u{660}"})), "day"),
        (with(&add, json!({"day": 20261030})), "day"),
        (with(&d, json!({"version": 0})), "version"),
        (with(&d, json!({"version": 1i64 << 31})), "version"),
        (with(&d, json!({"version": true})), "version"),
        (with(&d, json!({"id": 0})), "id"),
        (with(&d, json!({"id": 7.0})), "id"),
        (with(&d, json!({"id": "7"})), "id"),
        (with(&d, json!({"id": 1_000_000_000_000_000_000i64})), "id"),
        (json!({"op": "set", "id": 7, "version": 3, "project_id": 0}), "project_id"),
        (with(&add, json!({"request_id": RID.to_uppercase()})), "request_id"),
        (with(&add, json!({"request_id": &RID[..31]})), "request_id"),
        (json!({"op": "done", "version": 3}), "id"),
        (json!({"op": "add", "title": "우유 사기"}), "request_id"),
        (Value::Null, "body"),
        (json!(["done"]), "body"),
    ];
    for (raw, field) in cases {
        e.refused("edits.parse", raw, "bad_request", Some(field));
    }
    // 짝 없는 대리 글자는 serde_json 이 만들지 못해 JSON 글로 보낸다
    let lone = e.0.raw("edits.parse", &format!(r#"[{{"op": "add", "request_id": "{RID}", "title": "\ud800"}}]"#));
    assert_eq!(lone.unwrap_err().refused(), ("bad_request".to_owned(), json!("title")));
}

#[test]
fn test_order_goes_to_the_prefs_api() {
    let mut e = E::new();
    assert_eq!(
        e.api(json!({"op": "order", "name": "nav", "keys": ["/tasks", "/m/digest"]}), "user"),
        json!(["POST", "/prefs", {"actor": "user", "name": "nav", "value": ["/tasks", "/m/digest"]}])
    );
}

#[test]
fn test_tag_ops_go_to_the_tag_api() {
    let mut e = E::new();
    assert_eq!(
        e.api(json!({"op": "tags", "tag_op": "merge", "names": ["가", "나"], "target": "다", "apply": true}), "user"),
        json!(["POST", "/tags", {"actor": "user", "op": "merge", "tags": ["가", "나"], "target": "다", "scope": [], "apply": true}])
    );
    assert_eq!(e.api(json!({"op": "tags", "tag_op": "add", "scope": ["가"], "target": "다"}), "user")[2]["apply"], json!(false));
    assert_eq!(e.api(json!({"op": "tags-undo", "op_id": 7}), "user"), json!(["POST", "/tags/undo", {"actor": "user", "op_id": 7}]));
    assert!(matches!(e.parse(json!({"op": "tags", "tag_op": "drop", "names": ["가"]})), Err(Fail::Refused(_))));
}

#[test]
fn test_to_api_mapping() {
    let mut e = E::new();
    let owner = "other";
    let put = |changes: Value| json!(["PUT", "/item", {"actor": owner, "id": 7, "expected_version": 3, "changes": changes}]);
    assert_eq!(
        e.api(json!({"op": "set", "id": 7, "version": 3, "title": "새 제목", "day": null}), owner),
        put(json!({"title": "새 제목", "day": null}))
    );
    assert_eq!(e.api(json!({"op": "done", "id": 7, "version": 3}), owner), put(json!({"status": "done"})));
    assert_eq!(e.api(json!({"op": "drop", "id": 7, "version": 3}), owner), put(json!({"status": "cancelled"})));
    assert_eq!(e.api(json!({"op": "reopen", "id": 7, "version": 3}), owner), put(json!({"status": "todo"})));
    assert_eq!(
        e.api(json!({"op": "add", "request_id": RID, "title": "우유 사기", "project_id": 12}), owner),
        json!(["POST", "/capture", {"actor": owner, "source_key": format!("dashboard:{RID}"), "said_by": "user", "text": "우유 사기",
                                    "items": [{"kind": "task", "title": "우유 사기", "project_id": 12}]}])
    );
}

#[test]
fn test_add_takes_project_name_tags_and_said_text() {
    let mut e = E::new();
    let add = e.p(json!({"op": "add", "request_id": RID, "title": "원장님 미팅", "day": "2026-10-30", "project": " 병원 ",
                         "tags": ["확인필요", "급함"], "text": "내일 원장님 미팅 @병원 #확인필요 #급함"}));
    assert_eq!(
        add["changes"],
        json!({"title": "원장님 미팅", "day": "2026-10-30", "project": "병원", "tags": ["확인필요", "급함"], "text": "내일 원장님 미팅 @병원 #확인필요 #급함"})
    );
    assert_eq!(
        e.to_api(&add, "me"),
        json!(["POST", "/capture", {"actor": "me", "source_key": format!("dashboard:{RID}"), "said_by": "user", "text": "내일 원장님 미팅 @병원 #확인필요 #급함",
                                    "items": [{"kind": "task", "title": "원장님 미팅", "day": "2026-10-30", "project": "병원", "tags": ["확인필요", "급함"]}]}])
    );
    for (bad, field) in [
        (json!({"project": "병원", "project_id": 3}), "project"),
        (json!({"tags": []}), "tags"),
        (json!({"tags": ["a", "a"]}), "tags"),
        (json!({"tags": ["가".repeat(41)]}), "tags"),
        (json!({"tags": "확인필요"}), "tags"),
        (json!({"project": ""}), "project"),
        (json!({"project": "가".repeat(81)}), "project"),
        (json!({"text": ""}), "text"),
        (json!({"text": "가".repeat(1001)}), "text"),
        (json!({"text": "a\u{202e}b"}), "text"),
    ] {
        e.refused("edits.parse", with(&json!({"op": "add", "request_id": RID, "title": "원장님 미팅"}), bad), "bad_request", Some(field));
    }
}

#[test]
fn test_review_ops_work_on_projects() {
    let mut e = E::new();
    assert_eq!(
        e.p(json!({"op": "keep", "id": 9, "request_id": RID})),
        edit("keep", json!(9), Value::Null, json!({"journal": "검토: 계속 진행"}), json!(RID))
    );
    assert_eq!(e.p(json!({"op": "hold", "id": 9})), edit("hold", json!(9), Value::Null, json!({"stage": "보류"}), Value::Null));
    assert_eq!(e.p(json!({"op": "finish", "id": 9})), edit("finish", json!(9), Value::Null, json!({"stage": "완료"}), Value::Null));
    for bad in [
        json!({"op": "keep", "id": 9}),
        json!({"op": "hold"}),
        json!({"op": "hold", "id": 9, "status": "보류"}),
        json!({"op": "finish", "id": 9, "version": 2}),
    ] {
        assert!(matches!(e.parse(bad.clone()), Err(Fail::Refused(_))), "{bad}");
    }
    assert_eq!(e.p(json!({"op": "resume", "id": 9})), edit("resume", json!(9), Value::Null, json!({"stage": "진행중"}), Value::Null));
    let mut only: Vec<String> = e.ops().into_iter().filter(|(_, op)| op["kinds"] == json!(["project"])).map(|(k, _)| k).collect();
    only.sort();
    assert_eq!(e.p(json!({"op": "archive", "id": 9})), edit("archive", json!(9), Value::Null, json!({"stage": "보관"}), Value::Null));
    assert_eq!(
        e.api(json!({"op": "ms-purge", "id": 9, "apply": true, "inside": 3}), "user"),
        json!(["POST", "/ms/purge", {"actor": "user", "id": 9, "reason": "화면에서 지움", "inside": 3, "apply": true}])
    );
    assert_eq!(e.api(json!({"op": "ms-purge", "id": 9}), "user")[2]["apply"], json!(false));
    assert_eq!(
        e.api(json!({"op": "ms-empty", "id": 9, "apply": true, "inside": 3}), "user"),
        json!(["POST", "/ms/purge-trash", {"actor": "user", "id": 9, "reason": "화면에서 지움", "inside": 3, "apply": true}])
    );
    assert_eq!(e.api(json!({"op": "ms-empty", "id": 9}), "user")[2]["apply"], json!(false));
    assert_eq!(
        e.api(json!({"op": "ms-snap-name", "id": 9, "snapshot": 4, "note": "퇴고 전"}), "user"),
        json!(["POST", "/ms/snapshot/rename", {"actor": "user", "id": 4, "label": "퇴고 전"}])
    );
    assert_eq!(e.api(json!({"op": "ms-snap-name", "id": 9, "snapshot": 4}), "user")[2]["label"], json!(""));
    assert_eq!(
        only,
        ["adopt", "archive", "finish", "hold", "keep", "ms-goal", "ms-purge", "ms-replace", "ms-unreplace", "pset", "resume", "spot"]
    );
    // 찾아 바꾸기: 말은 자르지 않고 그대로 보낸다. 빈칸뿐인 찾을 말, 줄바꿈, 101자, 쌍이 아닌 rows 는 거절한다
    assert_eq!(
        e.api(json!({"op": "ms-replace", "id": 9, "find": " 민서", "with": "지우 ", "case": true, "rows": [[3, 1], [4, 2]]}), "user"),
        json!(["POST", "/ms/replace", {"actor": "user", "id": 9, "find": " 민서", "with": "지우 ", "rows": [[3, 1], [4, 2]], "case": true}])
    );
    for (k, bad) in [
        ("find", json!({"find": "  "})),
        ("find", json!({"find": "가\n나"})),
        ("with", json!({"with": "가".repeat(101)})),
        ("with", json!({"with": ""})),
        ("rows", json!({"rows": []})),
        ("rows", json!({"rows": [[3]]})),
        ("rows", json!({"rows": [[3, 0]]})),
        ("rows", json!({"rows": [3, 1]})),
        ("case", json!({"case": 1})),
    ] {
        let mut body = json!({"op": "ms-replace", "id": 9, "find": "가", "with": "나", "rows": [[3, 1]]});
        body.as_object_mut().unwrap().extend(bad.as_object().unwrap().clone());
        e.refused("edits.parse", body, "bad_request", Some(k));
    }
    // 하루 목표: 화면은 글자로 보내고(손잡이가 props 로 옮긴다) 숫자가 아니거나 8자리면 거절한다
    assert_eq!(
        e.api(json!({"op": "ms-goal", "id": 9, "version": 2, "daily_target": "3000"}), "user"),
        json!(["PUT", "/item", {"actor": "user", "id": 9, "expected_version": 2, "changes": {"daily_target": "3000"}}])
    );
    for bad in [json!("삼천"), json!(3000), json!("12345678")] {
        e.refused("edits.parse", json!({"op": "ms-goal", "id": 9, "version": 2, "daily_target": bad}), "bad_request", Some("daily_target"));
    }
    // 지적: 표시만 바꾼다. finding 이 지적, mark 가 새 상태다
    assert_eq!(
        e.api(json!({"op": "ms-finding", "id": 9, "finding": 4, "mark": "fixed"}), "user"),
        json!(["POST", "/ms/finding/set", {"actor": "user", "id": 4, "status": "fixed"}])
    );
    for (k, bad) in [
        ("mark", json!({"mark": "done"})),
        ("mark", json!({"mark": 1})),
        ("finding", json!({"finding": 0})),
        ("finding", json!({"finding": "4"})),
    ] {
        let mut body = json!({"op": "ms-finding", "id": 9, "finding": 4, "mark": "open"});
        body.as_object_mut().unwrap().extend(bad.as_object().unwrap().clone());
        e.refused("edits.parse", body, "bad_request", Some(k));
    }
    assert_eq!(
        e.api(json!({"op": "ms-unreplace", "id": 9, "rows": [[11, 2]]}), "user"),
        json!(["POST", "/ms/replace/undo", {"actor": "user", "id": 9, "rows": [[11, 2]]}])
    );
    assert_eq!(
        e.api(json!({"op": "keep", "id": 9, "request_id": RID}), "user"),
        json!(["POST", "/capture", {"actor": "user", "source_key": format!("dashboard:{RID}"), "said_by": "user", "text": "검토: 계속 진행",
                                    "items": [{"kind": "log", "title": "검토: 계속 진행", "project_id": 9, "tags": ["작업일지"]}]}])
    );
    let hub = json!({"name": "client-hub", "statuses": [{"value": "활성", "stage": "진행중"}, {"value": "일시중지", "stage": "보류"},
                                                         {"value": "종료", "stage": "완료"}]});
    let plain = json!({"name": "project", "statuses": []});
    let project = |t: Option<&str>| json!({"id": 9, "kind": "project", "version": 4, "type": t});
    let mut got = |op: &str, item: Value, types: Value| -> Result<Value, Fail> {
        let parsed = e.p(json!({"op": op, "id": 9}));
        let fit = e.0.call("edits.for_project", json!([parsed, item, types]))?;
        Ok(e.to_api(&fit, "user"))
    };
    let put = |status: &str| json!(["PUT", "/item", {"actor": "user", "id": 9, "expected_version": 4, "changes": {"status": status}}]);
    assert_eq!(got("hold", project(None), json!([])), Ok(put("보류")));
    assert_eq!(got("finish", project(Some("project")), json!([hub, plain])), Ok(put("완료")));
    assert_eq!(got("hold", project(Some("client-hub")), json!([hub, plain])), Ok(put("일시중지")));
    assert_eq!(got("finish", project(Some("client-hub")), json!([hub])), Ok(put("종료")));
    assert_eq!(got("hold", project(Some("gone")), json!([hub])), Ok(put("보류")));
    assert_eq!(got("resume", project(Some("client-hub")), json!([hub])), Ok(put("활성")));
    assert_eq!(got("resume", project(None), json!([])), Ok(put("진행중")));
    let skipped = json!({"name": "client-hub", "statuses": [hub["statuses"][0], hub["statuses"][2]]});
    let no = got("hold", project(Some("client-hub")), json!([skipped])).unwrap_err();
    assert_eq!(no.refused().0, "no_stage");
    let keep = e.p(json!({"op": "keep", "id": 9, "request_id": RID}));
    let kept = e.0.ok("edits.for_project", json!([keep, project(Some("client-hub")), []]));
    assert_eq!((kept["version"].clone(), kept["changes"].clone()), (json!(4), json!({"journal": "검토: 계속 진행"})));
}

/// 할 일의 반복 칸. 글을 규칙으로 바꿔 보내고 비우면 지운다. 못 읽는 글과 이미 지난 끝 날짜는 거절한다.
#[test]
fn test_task_repeat_text_becomes_a_rule() {
    let mut e = E::new();
    let item = with(&task(), json!({"version": 3, "day": "2099-03-10", "repeat": null, "props": {}}));
    let mut set = |item: &Value, kw: Value| -> Result<Value, Fail> {
        let parsed = e.p(with(&json!({"op": "set", "id": 7, "version": 3}), kw));
        let fit = e.0.call("edits.task_fits", json!([parsed, item, []]))?;
        Ok(e.to_api(&fit, "user")[2]["changes"].clone())
    };
    assert_eq!(set(&item, json!({"repeat": "매주 월수"})), Ok(json!({"repeat": {"every": "week", "days": [1, 3]}})));
    assert_eq!(set(&item, json!({"repeat": "3일마다"})), Ok(json!({"repeat": {"every": "day", "interval": 3}})));
    // 끝 날짜의 해는 할 일의 날짜를 기준으로 읽는다(날짜가 오늘보다 뒤일 때)
    assert_eq!(set(&item, json!({"repeat": "매달 | 1/15까지"})), Ok(json!({"repeat": {"every": "month", "until": "2100-01-15"}})));
    assert_eq!(set(&item, json!({"repeat": ""})), Ok(json!({"repeat": null})));
    assert_eq!(set(&item, json!({"repeat": null})), Ok(json!({"repeat": null})));
    // 날짜 없는 할 일도 규칙을 둔다. 다른 칸만 고치면 규칙을 건드리지 않는다
    let undated = with(&item, json!({"day": null}));
    assert_eq!(set(&undated, json!({"repeat": "격주"})), Ok(json!({"repeat": {"every": "week", "interval": 2}})));
    assert_eq!(set(&item, json!({"title": "새 제목"})), Ok(json!({"title": "새 제목"})));
    assert_eq!(set(&item, json!({"repeat": "매주 | 10번"})), Ok(json!({"repeat": {"every": "week", "count": 10}})));
    for bad in ["가끔", "매주 2000-01-01까지", "매주 | 10번 | 2100-01-01까지"] {
        assert_eq!(set(&item, json!({"repeat": bad})).unwrap_err().refused(), ("bad_request".to_owned(), json!("repeat")));
    }
}

/// 할 일 더하기 칸의 반복 글(D-8272). 화면이 읽은 글을 규칙으로 바꿔 보낸다. 첫 날짜(`day`)는 화면이 골라 보낸다.
#[test]
fn test_add_repeat_text_becomes_a_rule() {
    let mut e = E::new();
    let add = json!({"op": "add", "request_id": RID, "title": "대금 납부", "day": "2026-11-10"});
    let sent = e.api(with(&add, json!({"repeat": "매달", "text": "매달 10일 대금 납부"})), "user")[2].clone();
    assert_eq!(sent["items"], json!([{"kind": "task", "title": "대금 납부", "day": "2026-11-10", "repeat": {"every": "month"}}]));
    assert_eq!(sent["text"], "매달 10일 대금 납부");
    let mut rule = |text: &str| e.api(with(&add, json!({"repeat": text})), "user")[2]["items"][0]["repeat"].clone();
    assert_eq!(rule("매주 월"), json!({"every": "week", "days": [1]}));
    assert_eq!(rule("2주마다 | 1/15까지"), json!({"every": "week", "interval": 2, "until": "2027-01-15"}));
    assert_eq!(rule("매일 5번"), json!({"every": "day", "count": 5}));
    // 「없음」은 한 번짜리 할 일이다
    assert_eq!(
        e.api(with(&add, json!({"repeat": "없음"})), "user")[2]["items"],
        json!([{"kind": "task", "title": "대금 납부", "day": "2026-11-10"}])
    );
    for bad in [json!("가끔"), json!("매달 월"), json!("매주 2026-11-02까지"), json!({"every": "week"}), json!("가".repeat(61))] {
        e.refused("edits.parse", with(&add, json!({"repeat": bad})), "bad_request", Some("repeat"));
    }
    // 날짜 없이 반복만 보내면 받지 않는다(끝 날짜의 해를 읽을 기준이 없다)
    e.refused("edits.parse", json!({"op": "add", "request_id": RID, "title": "운동", "repeat": "매일"}), "bad_request", Some("repeat"));
}

/// 항목 페이지의 「막힘 종류」. wkind 는 작업 칸 kind 가 되고, 다른 칸은 그대로 실어 props 를 통째로 보낸다.
#[test]
fn test_work_kind_becomes_the_kind_prop_and_keeps_the_rest() {
    let mut e = E::new();
    let blocked = |props: Value| with(&task(), json!({"status": "blocked", "version": 3, "props": props}));
    let mut got = |kind: &str, item: Value| -> Result<Value, Fail> {
        let parsed = e.p(json!({"op": "set", "id": 7, "version": 3, "wkind": kind}));
        let fit = e.0.call("edits.for_work_kind", json!([parsed, item, []]))?;
        Ok(e.to_api(&fit, "user"))
    };
    let put = |props: Value| json!(["PUT", "/item", {"actor": "user", "id": 7, "expected_version": 3, "changes": {"props": props}}]);
    let had = json!({"repo": "o/a", "blocked_on": "규칙 둘"});
    assert_eq!(got("decision", blocked(had.clone())), Ok(put(json!({"repo": "o/a", "blocked_on": "규칙 둘", "kind": "decision"}))));
    assert_eq!(got("hold", blocked(json!({"kind": "decision"}))), Ok(put(json!({"kind": "hold"}))));
    assert_eq!(got("", blocked(json!({"blocked_on": "규칙 둘", "kind": "hold"}))), Ok(put(json!({"blocked_on": "규칙 둘"}))));
    assert_eq!(got("", blocked(json!({}))), Ok(put(json!({}))));
    // 막히지 않은 일에는 쓰지 못한다. 그새 판이 바뀐 일은 그대로 보내 서버가 version_conflict 로 답하게 한다
    let open = with(&task(), json!({"version": 3, "props": {}}));
    assert_eq!(got("hold", open).unwrap_err().refused(), ("bad_request".to_owned(), json!("wkind")));
    assert!(got("hold", with(&task(), json!({"version": 4, "props": {}}))).is_ok());
    // 다른 칸만 고치면 props 를 건드리지 않는다
    let plain = e.p(json!({"op": "set", "id": 7, "version": 3, "title": "새 제목"}));
    let kept = e.0.ok("edits.for_work_kind", json!([plain, blocked(had), []]));
    assert_eq!(kept["changes"], json!({"title": "새 제목"}));
    for bad in [json!("later"), json!(null), json!(1)] {
        e.refused("edits.parse", json!({"op": "set", "id": 7, "version": 3, "wkind": bad}), "bad_request", Some("wkind"));
    }
}

#[test]
fn test_log_writes_a_work_note() {
    let mut e = E::new();
    let text = "  화면 고침 끝\n버튼 두 개 더함\n\t- 시험 통과  ";
    assert_eq!(
        e.p(json!({"op": "log", "id": 7, "request_id": RID, "log": text})),
        edit("log", json!(7), Value::Null, json!({"log": "화면 고침 끝\n버튼 두 개 더함\n\t- 시험 통과"}), json!(RID))
    );
    for bad in [String::new(), "  \n ".to_owned(), "가".repeat(10001), "벨\x07소리".to_owned(), "숨은\u{202e}글자".to_owned()] {
        assert!(matches!(e.parse(json!({"op": "log", "id": 7, "request_id": RID, "log": bad})), Err(Fail::Refused(_))), "{bad:?}");
    }
    assert!(matches!(e.parse(json!({"op": "log", "id": 7, "log": "제목"})), Err(Fail::Refused(_))));
    assert_eq!(e.kinds("log"), json!(["task", "project"]));
    // 작업일지 한 건은 노트처럼 고치고 지운다(고정은 노트만)
    for (op, want) in [
        ("iset", json!(["note", "log", "event"])),
        ("drop", json!(["task", "note", "log", "event"])),
        ("restore", json!(["note", "log", "event"])),
        ("back", json!(["note", "log"])),
        ("pin", json!(["note"])),
    ] {
        assert_eq!(e.kinds(op), want, "{op}");
    }
    let mut prep = |log: &str, item: &Value| {
        let parsed = e.p(json!({"op": "log", "id": item["id"], "request_id": RID, "log": log}));
        e.0.ok("edits.for_log", json!([parsed, item, []]))
    };
    let (t, loose, project) = (
        json!({"id": 7, "kind": "task", "project_id": 12}),
        json!({"id": 8, "kind": "task", "project_id": null}),
        json!({"id": 12, "kind": "project"}),
    );
    let made = prep("화면 고침 끝\n버튼 두 개 더함", &t);
    let pick = |v: &Value| json!([v["changes"]["title"], v["changes"]["body"], v["changes"]["project_id"]]);
    let (a, b) = (prep("한 줄", &loose), prep("회의 정리\n결정 셋", &project));
    let long = "가".repeat(130) + "\n둘째 줄";
    let got = prep(&long, &project);
    assert_eq!(
        e.to_api(&made, "user"),
        json!(["POST", "/capture", {"actor": "user", "source_key": format!("dashboard:{RID}"), "said_by": "user", "text": "화면 고침 끝\n버튼 두 개 더함",
                                    "items": [{"kind": "log", "title": "화면 고침 끝", "body": "버튼 두 개 더함\n\n[[#7]]", "tags": ["작업일지"], "project_id": 12}]}])
    );
    assert_eq!(pick(&a), json!(["한 줄", "[[#8]]", null]));
    assert_eq!(pick(&b), json!(["회의 정리", "결정 셋", 12]));
    assert_eq!(json!([got["changes"]["title"], got["changes"]["body"]]), json!(["가".repeat(117) + "...", long]));
}

#[test]
fn test_note_and_event_ops() {
    let mut e = E::new();
    let src = format!("dashboard:{RID}");
    assert_eq!(
        e.api(json!({"op": "note", "request_id": RID, "log": "회의 정리\n결정 셋", "tags": ["메모"]}), "user"),
        json!(["POST", "/capture", {"actor": "user", "source_key": src, "said_by": "user", "text": "회의 정리\n결정 셋",
                                    "items": [{"kind": "note", "title": "회의 정리", "body": "결정 셋", "tags": ["메모"]}]}])
    );
    assert_eq!(
        e.api(json!({"op": "note", "request_id": RID, "log": "태그 없는 노트"}), "user")[2]["items"],
        json!([{"kind": "note", "title": "태그 없는 노트", "body": "", "tags": []}])
    );
    // 파일 가져오기가 긴 글을 같은 칸으로 보낸다: 노트 글은 노트 본문 한도(4만 자)까지, 작업일지는 그대로 1만 자
    let long = format!("가져온 글\n{}", "가".repeat(39990));
    assert_eq!(e.api(json!({"op": "note", "request_id": RID, "log": long}), "user")[2]["items"][0]["body"], json!("가".repeat(39990)));
    assert!(matches!(e.parse(json!({"op": "note", "request_id": RID, "log": "가".repeat(40001)})), Err(Fail::Refused(_))));
    assert!(matches!(e.parse(json!({"op": "log", "id": 7, "request_id": RID, "log": "가".repeat(10001)})), Err(Fail::Refused(_))));
    let ev = json!({"op": "event", "request_id": RID, "title": "원장님 미팅", "day": "2026-11-04"});
    assert_eq!(
        e.api(with(&ev, json!({"starts_at": "15:00", "ends_at": "16:30", "text": "내일 15:00-16:30 원장님 미팅"})), "user"),
        json!(["POST", "/capture", {"actor": "user", "source_key": src, "said_by": "user", "text": "내일 15:00-16:30 원장님 미팅",
                                    "items": [{"kind": "event", "title": "원장님 미팅", "day": "2026-11-04", "starts_at": "15:00", "ends_at": "16:30"}]}])
    );
    assert_eq!(e.api(ev.clone(), "user")[2]["items"], json!([{"kind": "event", "title": "원장님 미팅", "day": "2026-11-04"}]));
    // 빠른 추가 칸의 @영역: 메모와 일정도 그 영역에 붙는다(capture 가 areas 를 읽는다)
    assert_eq!(
        e.api(json!({"op": "note", "request_id": RID, "log": "떠오른 생각", "tags": ["메모"], "areas": ["개인"]}), "user")[2]["items"],
        json!([{"kind": "note", "title": "떠오른 생각", "body": "", "tags": ["메모"], "areas": ["개인"]}])
    );
    assert_eq!(
        e.api(with(&ev, json!({"areas": ["개인"]})), "user")[2]["items"],
        json!([{"kind": "event", "title": "원장님 미팅", "day": "2026-11-04", "areas": ["개인"]}])
    );
    for (bad, field) in [
        (with(&ev, json!({"starts_at": "24:00"})), "starts_at"),
        (with(&ev, json!({"starts_at": "9:00"})), "starts_at"),
        (with(&ev, json!({"ends_at": "10:00"})), "ends_at"),
        (with(&ev, json!({"starts_at": "10:00", "ends_at": "10:00"})), "ends_at"),
        (with(&ev, json!({"day": null})), "day"),
        (without(&ev, "day"), "day"),
        (with(&ev, json!({"end_day": "2026-11-03"})), "end_day"),
        (with(&ev, json!({"end_day": "11/5"})), "end_day"),
        (with(&ev, json!({"end_day": "2026-11-04", "starts_at": "15:00", "ends_at": "11:00"})), "ends_at"),
    ] {
        e.refused("edits.parse", bad, "bad_request", Some(field));
    }
    // 여러 날 일정은 끝 시각이 시작 시각보다 일러도 된다(다른 날의 시각이다)
    assert_eq!(
        e.api(with(&ev, json!({"end_day": "2026-11-06", "starts_at": "15:00", "ends_at": "11:00"})), "user")[2]["items"],
        json!([{"kind": "event", "title": "원장님 미팅", "day": "2026-11-04", "end_day": "2026-11-06", "starts_at": "15:00", "ends_at": "11:00"}])
    );
}

#[test]
fn test_project_new_and_set_ops() {
    let mut e = E::new();
    assert_eq!(
        e.api(json!({"op": "pnew", "request_id": RID, "pname": "  새 일감 ", "subkind": "client"}), "user"),
        json!(["POST", "/project", {"actor": "user", "source_key": format!("dashboard:{RID}"), "name": "새 일감", "subkind": "client"}])
    );
    assert_eq!(e.api(json!({"op": "pnew", "request_id": RID, "pname": "기본은 프로젝트"}), "user")[2]["subkind"], json!("project"));
    // 영역 탭 만들기 줄의 큰 영역 고르기: 고른 영역이 parent 로 간다
    assert_eq!(
        e.api(json!({"op": "pnew", "request_id": RID, "pname": "가족", "subkind": "area", "parent": 40}), "user")[2],
        json!({"actor": "user", "source_key": format!("dashboard:{RID}"), "name": "가족", "subkind": "area", "parent": 40})
    );
    // /write 의 「원고 만들기」는 틀을 함께 보낸다. 틀이 없으면 type 칸을 보내지 않는다(위)
    assert_eq!(
        e.api(json!({"op": "pnew", "request_id": RID, "pname": "겨울 소설", "subkind": "project", "type": "원고"}), "user")[2],
        json!({"actor": "user", "source_key": format!("dashboard:{RID}"), "name": "겨울 소설", "subkind": "project", "type": "원고"})
    );
    assert_eq!(
        e.answer(json!({"op": "pnew", "request_id": RID, "pname": "가"}), json!({"project": {"id": 5}, "replayed": false})),
        json!({"ok": true, "item": {"id": 5}})
    );
    assert_eq!(
        e.api(json!({"op": "pset", "id": 9, "version": 3, "pname": "새 이름", "status": "보류", "due": null, "summary": ""}), "user"),
        json!(["PUT", "/item", {"actor": "user", "id": 9, "expected_version": 3, "changes": {"title": "새 이름", "status": "보류", "day": null, "body": ""}}])
    );
    assert_eq!(
        e.api(json!({"op": "pset", "id": 9, "version": 3, "due": "2026-12-01"}), "user")[2]["changes"],
        json!({"day": "2026-12-01"})
    );
    for (bad, field) in [
        (json!({"op": "pset", "id": 9, "version": 3}), "changes"),
        (json!({"op": "pset", "id": 9, "pname": "x"}), "version"),
        (json!({"op": "pset", "id": 9, "version": 3, "pname": " "}), "pname"),
        (json!({"op": "pset", "id": 9, "version": 3, "summary": "가".repeat(2001)}), "summary"),
        (json!({"op": "pset", "id": 9, "version": 3, "due": "12/1"}), "due"),
        (json!({"op": "pset", "id": 9, "version": 3, "repos": "owner/name, 주소 아님"}), "repos"),
        (json!({"op": "pset", "id": 9, "version": 3, "repos": ["owner/name"]}), "repos"),
        (json!({"op": "pnew", "request_id": RID, "pname": "x", "subkind": "team"}), "subkind"),
        (json!({"op": "pnew", "request_id": RID, "pname": "x", "type": " "}), "type"),
    ] {
        e.refused("edits.parse", bad, "bad_request", Some(field));
    }
    assert_eq!(e.kinds("pset"), json!(["project"]));
}

#[test]
fn test_body_tags_and_note_event_edits() {
    let mut e = E::new();
    assert_eq!(
        e.api(json!({"op": "set", "id": 7, "version": 3, "body": " 본문\n둘째 줄 ", "tag_list": ["급함", "회의"]}), "user")[2]["changes"],
        json!({"body": "본문\n둘째 줄", "tags": ["급함", "회의"]})
    );
    // 맨 앞 빈 줄은 줄 수만큼 남는다(공백만 든 줄도 빈 줄 하나). 공백뿐인 본문은 빈 본문이다
    assert_eq!(
        e.api(json!({"op": "set", "id": 7, "version": 3, "body": "\n \r\n  첫 글\n\n둘째 \n"}), "user")[2]["changes"],
        json!({"body": "\n\n첫 글\n\n둘째"})
    );
    assert_eq!(e.api(json!({"op": "set", "id": 7, "version": 3, "body": " \n\n "}), "user")[2]["changes"], json!({"body": ""}));
    assert_eq!(
        e.api(json!({"op": "set", "id": 7, "version": 3, "tag_list": [], "body": ""}), "user")[2]["changes"],
        json!({"tags": [], "body": ""})
    );
    for (bad, field) in [
        (json!({"op": "set", "id": 7, "version": 3, "tag_list": ["a", "a"]}), "tag_list"),
        (json!({"op": "set", "id": 7, "version": 3, "body": "가".repeat(10001)}), "body"),
        (json!({"op": "set", "id": 7, "version": 3, "starts": "10:00"}), "starts"),
    ] {
        e.refused("edits.parse", bad, "bad_request", Some(field));
    }
    let note = json!({"id": 30, "kind": "note", "version": 2});
    let event = json!({"id": 31, "kind": "event", "version": 4, "starts_at": "09:00:00", "ends_at": null});
    let mut iset = |item: &Value, kw: Value| -> Result<Value, Fail> {
        let parsed = e.p(with(&json!({"op": "iset", "id": item["id"], "version": item["version"]}), kw));
        let fit = e.0.call("edits.item_fits", json!([parsed, item, []]))?;
        Ok(e.to_api(&fit, "user"))
    };
    assert_eq!(
        iset(&note, json!({"title": "새 제목", "tag_list": ["지식"]})).unwrap()[2],
        json!({"actor": "user", "id": 30, "expected_version": 2, "changes": {"title": "새 제목", "tags": ["지식"]}})
    );
    // 노트 편집기의 본문도 맨 앞 빈 줄을 지킨다. 「# 제목」 줄 다음 빈 줄도 그대로다
    assert_eq!(iset(&note, json!({"body": "\n\n첫 글 "})).unwrap()[2]["changes"], json!({"body": "\n\n첫 글"}));
    assert_eq!(iset(&note, json!({"body": "# 제목\n\n본문\n"})).unwrap()[2]["changes"], json!({"body": "# 제목\n\n본문"}));
    assert_eq!(
        iset(&event, json!({"ends": "10:30", "day": "2026-11-05"})).unwrap()[2]["changes"],
        json!({"ends_at": "10:30", "day": "2026-11-05"})
    );
    assert_eq!(iset(&event, json!({"starts": null})).unwrap()[2]["changes"], json!({"starts_at": null}));
    // 여러 날 일정: 끝 날짜를 주면 끝 시각을 시작과 비교하지 않는다. 비우면 null 로 보낸다
    let stay = with(&event, json!({"day": "2026-11-05", "end_day": "2026-11-07", "starts_at": "15:00:00"}));
    assert_eq!(iset(&stay, json!({"ends": "11:00"})).unwrap()[2]["changes"], json!({"ends_at": "11:00"}));
    assert_eq!(
        iset(&with(&event, json!({"day": "2026-11-05"})), json!({"end_day": "2026-11-07", "ends": "08:00"})).unwrap()[2]["changes"],
        json!({"end_day": "2026-11-07", "ends_at": "08:00"})
    );
    assert_eq!(iset(&stay, json!({"end_day": null})).unwrap()[2]["changes"], json!({"end_day": null}));
    for (item, kw, field) in [
        (note.clone(), json!({"starts": "10:00"}), "starts"),
        (event.clone(), json!({"day": null}), "day"),
        (event.clone(), json!({"ends": "08:00"}), "ends"),
        (with(&event, json!({"starts_at": null})), json!({"ends": "10:00"}), "ends"),
        (note.clone(), json!({"end_day": "2026-11-06"}), "end_day"),
        (with(&event, json!({"day": "2026-11-05"})), json!({"end_day": "2026-11-04"}), "end_day"),
        (with(&event, json!({"day": "2026-11-05", "end_day": "2026-11-07"})), json!({"day": "2026-11-08"}), "end_day"),
        (with(&event, json!({"day": "2026-11-05", "end_day": "2026-11-07"})), json!({"end_day": null, "ends": "08:00"}), "ends"),
    ] {
        assert_eq!(iset(&item, kw).unwrap_err().refused(), ("bad_request".to_owned(), json!(field)));
    }
    assert_eq!(e.kinds("drop"), json!(["task", "note", "log", "event"]));
    assert_eq!(e.api(json!({"op": "restore", "id": 30, "version": 2}), "user")[2]["changes"], json!({"status": "active"}));
}

/// 반복 일정(055): 반복 글을 규칙으로 바꿔 보내고, 한 회차만 빼기·되살리기·따로 떼기를 한다.
#[test]
fn test_repeat_ops() {
    let mut e = E::new();
    let ev = json!({"op": "event", "request_id": RID, "title": "주간 회의", "day": "2026-11-03"});
    assert_eq!(
        e.api(with(&ev, json!({"repeat": "매주 화목 12/31까지", "starts_at": "10:00"})), "user")[2]["items"],
        json!([{"kind": "event", "title": "주간 회의", "day": "2026-11-03", "starts_at": "10:00",
                "repeat": {"every": "week", "days": [2, 4], "until": "2026-12-31"}}])
    );
    assert_eq!(e.api(with(&ev, json!({"repeat": "격주"})), "user")[2]["items"][0]["repeat"], json!({"every": "week", "interval": 2}));
    // 「없음」과 null 은 한 번짜리 일정이다
    assert_eq!(
        e.api(with(&ev, json!({"repeat": "없음"})), "user")[2]["items"],
        json!([{"kind": "event", "title": "주간 회의", "day": "2026-11-03"}])
    );
    assert_eq!(
        e.api(with(&ev, json!({"repeat": null})), "user")[2]["items"],
        json!([{"kind": "event", "title": "주간 회의", "day": "2026-11-03"}])
    );
    // 시간대(056)는 이름 모양만 보고 그대로 보낸다. 실제로 있는 이름인지는 API 가 본다
    assert_eq!(
        e.api(with(&ev, json!({"starts_at": "19:00", "tz": "America/Los_Angeles"})), "user")[2]["items"],
        json!([{"kind": "event", "title": "주간 회의", "day": "2026-11-03", "starts_at": "19:00", "tz": "America/Los_Angeles"}])
    );
    for bad in [json!("LA"), json!("Asia/서울"), json!("Asia/Seoul\nX"), json!(9), json!("")] {
        e.refused("edits.parse", with(&ev, json!({"tz": bad})), "bad_request", Some("tz"));
    }
    for bad in [json!("가끔"), json!("매주 2026-11-02까지"), json!("매달 월"), json!({"every": "week"}), json!("가".repeat(61))] {
        e.refused("edits.parse", with(&ev, json!({"repeat": bad})), "bad_request", Some("repeat"));
    }

    let rule = json!({"every": "week", "days": [2, 4], "skip": ["2026-11-10"]});
    let item = json!({"id": 31, "kind": "event", "version": 4, "title": "주간 회의", "day": "2026-11-03", "starts_at": "10:00:00",
                      "ends_at": "11:00:00", "end_day": null, "repeat": rule, "body": "안건", "body_parts": 1, "tags": ["회의"], "project_id": 12});
    let once = with(&item, json!({"repeat": null}));
    let mut iset = |item: &Value, kw: Value| -> Result<Value, Fail> {
        let parsed = e.p(with(&json!({"op": "iset", "id": item["id"], "version": item["version"]}), kw));
        let fit = e.0.call("edits.item_fits", json!([parsed, item, []]))?;
        Ok(e.to_api(&fit, "user"))
    };
    // 규칙을 고쳐도 「이 날만」 뺀 날은 남는다. 비우면 null 로 보낸다
    assert_eq!(
        iset(&item, json!({"repeat": "매주 화 | 10번"})).unwrap()[2]["changes"],
        json!({"repeat": {"every": "week", "days": [2], "count": 10, "skip": ["2026-11-10"]}})
    );
    assert_eq!(iset(&once, json!({"repeat": "매달"})).unwrap()[2]["changes"], json!({"repeat": {"every": "month"}}));
    assert_eq!(iset(&item, json!({"repeat": ""})).unwrap()[2]["changes"], json!({"repeat": null}));
    assert_eq!(iset(&item, json!({"repeat": null})).unwrap()[2]["changes"], json!({"repeat": null}));
    // 끝 날짜의 해는 함께 보낸 날짜를 기준으로 읽는다
    assert_eq!(
        iset(&once, json!({"repeat": "매주 1/15까지", "day": "2026-12-01"})).unwrap()[2]["changes"]["repeat"],
        json!({"every": "week", "until": "2027-01-15"})
    );
    let ended = with(&item, json!({"repeat": {"every": "week", "until": "2026-11-30"}}));
    for (item, kw, field) in [
        (json!({"id": 30, "kind": "note", "version": 2}), json!({"repeat": "매주"}), "repeat"),
        (json!({"id": 30, "kind": "note", "version": 2}), json!({"tz": "Asia/Tokyo"}), "tz"),
        (item.clone(), json!({"repeat": "가끔"}), "repeat"),
        (item.clone(), json!({"repeat": "매주 2026-11-02까지"}), "repeat"),
        (ended.clone(), json!({"day": "2026-12-01"}), "day"),
    ] {
        assert_eq!(iset(&item, kw).unwrap_err().refused(), ("bad_request".to_owned(), json!(field)));
    }
    assert!(iset(&ended, json!({"day": "2026-11-30"})).is_ok());
    assert_eq!(iset(&item, json!({"tz": "Europe/Paris"})).unwrap()[2]["changes"], json!({"tz": "Europe/Paris"}));
    assert_eq!(iset(&item, json!({"tz": null})).unwrap()[2]["changes"], json!({"tz": null}));

    let mut occ = |op: &str, f: &str, item: &Value, day: &str| -> Result<Value, Fail> {
        let mut raw = json!({"op": op, "id": item["id"], "day": day});
        if op == "detach" {
            raw["request_id"] = json!(RID);
        }
        let parsed = e.p(raw);
        let fit = e.0.call(f, json!([parsed, item, []]))?;
        Ok(e.to_api(&fit, "user"))
    };
    // 이 날만 제외: 버전은 읽은 항목의 값, 뺀 날은 정렬해 규칙에 넣는다
    assert_eq!(
        occ("skip", "edits.for_skip", &item, "2026-11-05").unwrap(),
        json!(["PUT", "/item", {"actor": "user", "id": 31, "expected_version": 4,
                                "changes": {"repeat": {"every": "week", "days": [2, 4], "skip": ["2026-11-05", "2026-11-10"]}}}])
    );
    assert_eq!(
        occ("unskip", "edits.for_skip", &item, "2026-11-10").unwrap()[2]["changes"],
        json!({"repeat": {"every": "week", "days": [2, 4]}})
    );
    for (op, item, day) in [("skip", &once, "2026-11-05"), ("unskip", &once, "2026-11-05"), ("skip", &item, "2026-11-02")] {
        assert_eq!(occ(op, "edits.for_skip", item, day).unwrap_err().refused(), ("bad_request".to_owned(), json!("day")));
    }
    // 이 날만 수정: 그 회차와 같은 한 번짜리 일정을 만든다. 규칙은 옮기지 않는다
    assert_eq!(
        occ("detach", "edits.for_detach", &item, "2026-11-12").unwrap()[2]["items"],
        json!([{"kind": "event", "title": "주간 회의", "day": "2026-11-12", "starts_at": "10:00", "ends_at": "11:00", "body": "안건",
                "tags": ["회의"], "project_id": 12}])
    );
    let trip = with(&item, json!({"end_day": "2026-11-05", "body": "", "tags": [], "project_id": null, "body_parts": 3}));
    assert_eq!(
        occ("detach", "edits.for_detach", &trip, "2026-11-17").unwrap()[2]["items"],
        json!([{"kind": "event", "title": "주간 회의", "day": "2026-11-17", "starts_at": "10:00", "ends_at": "11:00", "end_day": "2026-11-19"}])
    );
    for (item, day) in [(&once, "2026-11-05"), (&item, "2026-11-02")] {
        assert_eq!(occ("detach", "edits.for_detach", item, day).unwrap_err().refused(), ("bad_request".to_owned(), json!("day")));
    }
    for op in ["skip", "unskip", "detach"] {
        assert_eq!(e.kinds(op), json!(["event"]));
    }
    e.refused("edits.parse", json!({"op": "skip", "id": 31, "day": "11/5"}), "bad_request", Some("day"));
    e.refused("edits.parse", json!({"op": "detach", "id": 31, "day": "2026-11-05"}), "bad_request", Some("request_id"));
}

#[test]
fn test_canvas_ops() {
    let mut e = E::new();
    assert_eq!(
        e.p(json!({"op": "link", "from": 7, "to": 8})),
        edit("link", Value::Null, Value::Null, json!({"from": 7, "to": 8}), Value::Null)
    );
    assert_eq!(e.p(json!({"op": "unlink", "link": 3})), edit("unlink", Value::Null, Value::Null, json!({"link": 3}), Value::Null));
    assert_eq!(e.p(json!({"op": "adopt", "id": 7, "parent": 9})), edit("adopt", json!(7), Value::Null, json!({"parent": 9}), Value::Null));
    // 판 전체 자리를 덮어쓰는 spots 는 화이트보드에서 걷었다
    assert!(E::new().0.call("edits.parse", json!([{"op": "spots", "id": 7, "spots": {}}])).is_err());
    // 카드 하나를 놓을 때는 열쇠 몇 개만 보낸다
    assert_eq!(
        e.p(json!({"op": "spot", "id": 7, "spots": {"c12": [5, 5]}, "drop": ["c13", "own"]})),
        edit("spot", json!(7), Value::Null, json!({"spots": {"c12": [5, 5]}, "drop": ["c13", "own"]}), Value::Null)
    );
    for bad in [
        json!({"op": "spot", "id": 7, "spots": {"c12": [5, 5]}}),
        json!({"op": "spot", "id": 7, "spots": {}, "drop": ["x1"]}),
        json!({"op": "spot", "id": 7, "spots": {}, "drop": [12]}),
        json!({"op": "spot", "id": 7, "spots": {}, "drop": "c12"}),
    ] {
        assert!(matches!(e.parse(bad.clone()), Err(Fail::Refused(_))), "{bad}");
    }
    let many: serde_json::Map<String, Value> = (0..2001).map(|n| (format!("k{n}"), json!([0, 0]))).collect();
    for bad in [
        json!([]),
        json!({"x": [0, 0]}),
        json!({"open": [0]}),
        json!({"open": [0, -1]}),
        json!({"open": [0, 1.5]}),
        json!({"open": [true, 1]}),
        json!({"open": [0, 100001]}),
        Value::Object(many),
    ] {
        assert!(matches!(e.parse(json!({"op": "spots", "id": 7, "spots": bad})), Err(Fail::Refused(_))));
    }
    assert_eq!(
        e.api(json!({"op": "link", "from": 7, "to": 8}), "other"),
        json!(["POST", "/link", {"actor": "other", "from": 7, "to": 8, "kind": "related", "props": {"via": "canvas"}}])
    );
    assert_eq!(
        e.api(json!({"op": "unlock", "id": 7}), "other"),
        json!(["POST", "/work/release", {"actor": "other", "id": 7, "force": true}])
    );
    assert_eq!(e.answer(json!({"op": "unlock", "id": 7}), json!({"item": {"id": 7}})), json!({"ok": true}));
    // 론도 연결 켜고 끄기. on 은 참이나 거짓만
    assert_eq!(e.api(json!({"op": "door", "on": true}), "user"), json!(["POST", "/rondo/switch", {"actor": "user", "on": true}]));
    assert_eq!(e.api(json!({"op": "pm_door", "on": false}), "user"), json!(["POST", "/pm/switch", {"actor": "user", "on": false}]));
    assert!(matches!(e.parse(json!({"op": "door", "on": "yes"})), Err(Fail::Refused(_))));
    assert!(matches!(e.parse(json!({"op": "door"})), Err(Fail::Refused(_))));
    // 봇 묶음 되돌리기. 주인 이름표로 보내고 번호는 숫자만
    assert_eq!(e.api(json!({"op": "set_revert", "set_id": 12}), "user"), json!(["POST", "/sets/revert", {"actor": "user", "id": 12}]));
    assert_eq!(
        e.answer(json!({"op": "set_revert", "set_id": 12}), json!({"id": 12, "items": 3, "links": 0, "kept": []})),
        json!({"ok": true})
    );
    for bad in [json!({"op": "set_revert", "set_id": "12; drop"}), json!({"op": "set_revert"}), json!({"op": "set_revert", "id": 12})] {
        assert!(matches!(e.parse(bad.clone()), Err(Fail::Refused(_))), "{bad}");
    }
    assert_eq!(
        e.api(json!({"op": "dep", "from": 7, "to": 8}), "other"),
        json!(["POST", "/link", {"actor": "other", "from": 7, "to": 8, "kind": "depends_on"}])
    );
    assert_eq!(e.answer(json!({"op": "dep", "from": 7, "to": 8}), json!({"id": 5})), json!({"ok": true, "link": 5}));
    // 달력의 「할 일 더하기」가 새 할 일을 일정에 잇는다
    assert_eq!(
        e.api(json!({"op": "attach", "from": 81, "to": 70}), "other"),
        json!(["POST", "/link", {"actor": "other", "from": 81, "to": 70, "kind": "related"}])
    );
    assert_eq!(e.api(json!({"op": "unlink", "link": 3}), "other"), json!(["POST", "/link/remove", {"actor": "other", "id": 3}]));
    assert_eq!(
        e.p(json!({"op": "area", "from": 7, "to": 8})),
        edit("area", Value::Null, Value::Null, json!({"from": 7, "to": 8}), Value::Null)
    );
    assert_eq!(
        e.api(json!({"op": "area", "from": 7, "to": 8}), "other"),
        json!(["POST", "/link", {"actor": "other", "from": 7, "to": 8, "kind": "area"}])
    );
    assert_eq!(e.answer(json!({"op": "area", "from": 7, "to": 8}), json!({"id": 5})), json!({"ok": true, "link": 5}));
    // 기억 화면의 「이 기억 대체하며 수락」이 먼저 보내는 대체 연결
    assert_eq!(
        e.api(json!({"op": "supersede", "from": 7, "to": 8}), "other"),
        json!(["POST", "/link", {"actor": "other", "from": 7, "to": 8, "kind": "supersedes"}])
    );
    assert_eq!(e.answer(json!({"op": "supersede", "from": 7, "to": 8}), json!({"id": 5})), json!({"ok": true, "link": 5}));
    let got = e.api(json!({"op": "add", "request_id": RID, "title": "병원", "areas": ["아버지", "팡팡이"]}), "other");
    assert_eq!(got[2]["items"][0]["areas"], json!(["아버지", "팡팡이"]));
    let long = "긴".repeat(120);
    assert_eq!(e.p(json!({"op": "add", "request_id": RID, "title": "병원", "areas": [long]}))["changes"]["areas"], json!([long]));
    let areas = json!([{"id": 1, "name": "아버지", "link_id": 3, "via": null}, {"id": 2, "name": "건강", "link_id": null, "via": "보험"}]);
    let log = e.p(json!({"op": "log", "id": 7, "request_id": RID, "log": "연락함"}));
    let made = e.0.ok("edits.for_log", json!([log, with(&task(), json!({"areas": areas})), []]));
    assert_eq!(e.to_api(&made, "other")[2]["items"][0]["areas"], json!(["아버지"]));
    let bare = e.0.ok("edits.for_log", json!([log, task(), []]));
    assert!(e.to_api(&bare, "other")[2]["items"][0].get("areas").is_none());
    assert_eq!(
        e.api(json!({"op": "spot", "id": 7, "spots": {"c12": [1, 2]}, "drop": ["c13"]}), "other"),
        json!(["POST", "/board/spots/patch", {"actor": "other", "id": 7, "set": {"c12": [1, 2]}, "drop": ["c13"]}])
    );
    assert_eq!(
        e.api(json!({"op": "adopt", "id": 7, "parent": 9}), "other"),
        json!(["POST", "/parent", {"actor": "other", "id": 7, "parent": 9}])
    );
    assert_eq!(e.answer(json!({"op": "link", "from": 7, "to": 8}), json!({"id": 5})), json!({"ok": true, "link": 5}));
    assert_eq!(e.answer(json!({"op": "unlink", "link": 3}), json!({"id": 3})), json!({"ok": true}));
    assert_eq!(e.answer(json!({"op": "adopt", "id": 7, "parent": 9}), json!({"link": 5})), json!({"ok": true, "link": 5}));
    // 작은 영역 페이지의 「큰 영역 없음」: 빈 부모는 떼기만 한다(API 가 link null 로 답한다). 부모 칸이 아예 없으면 거절한다(test_canvas_refusals)
    assert_eq!(
        e.api(json!({"op": "adopt", "id": 7, "parent": null}), "other"),
        json!(["POST", "/parent", {"actor": "other", "id": 7, "parent": null}])
    );
    assert_eq!(e.answer(json!({"op": "adopt", "id": 7, "parent": null}), json!({"link": null})), json!({"ok": true, "link": null}));
    e.refused("edits.parse", json!({"op": "adopt", "id": 7, "parent": "x"}), "bad_request", Some("parent"));
}

#[test]
fn test_notes_move_between_projects() {
    let mut e = E::new();
    let moved = e.p(json!({"op": "iset", "id": 7, "version": 3, "project_id": 12}));
    assert_eq!(moved["changes"], json!({"project_id": 12}));
    assert_eq!(
        e.to_api(&moved, "other"),
        json!(["PUT", "/item", {"actor": "other", "id": 7, "expected_version": 3, "changes": {"project_id": 12}}])
    );
    assert_eq!(e.p(json!({"op": "iset", "id": 7, "version": 3, "project_id": null}))["changes"], json!({"project_id": null}));
    assert_eq!(
        e.api(json!({"op": "note", "request_id": RID, "log": "새 노트", "project_id": 12}), "other")[2]["items"][0]["project_id"],
        json!(12)
    );
    assert!(e.api(json!({"op": "note", "request_id": RID, "log": "새 노트"}), "other")[2]["items"][0].get("project_id").is_none());
}

/// 편집기(/notes/new)의 옆 칸: 노트 남기기가 날짜를 같이 받는다. 없으면 보내지 않고(API 가 오늘로 둔다), 날짜 꼴이 아니면 거절한다.
#[test]
fn test_note_takes_a_day() {
    let mut e = E::new();
    let sent = e.api(json!({"op": "note", "request_id": RID, "log": "새 노트", "day": "2026-12-01", "project_id": 12}), "user");
    assert_eq!(json!([sent[2]["items"][0]["day"], sent[2]["items"][0]["project_id"]]), json!(["2026-12-01", 12]));
    assert!(e.api(json!({"op": "note", "request_id": RID, "log": "새 노트"}), "user")[2]["items"][0].get("day").is_none());
    assert!(matches!(e.parse(json!({"op": "note", "request_id": RID, "log": "새 노트", "day": "내일"})), Err(Fail::Refused(_))));
}

/// 새 노트 화면의 틀 고르기(노트 0-6): 고른 틀을 그대로 보낸다. 없으면 보내지 않고, 제 화면이 따로 있는 틀(루틴, 원고 글)은 거절한다.
#[test]
fn test_note_takes_a_type() {
    let mut e = E::new();
    let sent = e.api(json!({"op": "note", "request_id": RID, "log": "성수 카페\n\n## 한줄평", "type": "장소"}), "user");
    assert_eq!(json!([sent[2]["items"][0]["type"], sent[2]["items"][0]["body"]]), json!(["장소", "## 한줄평"]));
    assert!(e.api(json!({"op": "note", "request_id": RID, "log": "새 노트"}), "user")[2]["items"][0].get("type").is_none());
    for typ in ["루틴", "원고 글", ""] {
        assert!(matches!(e.parse(json!({"op": "note", "request_id": RID, "log": "새 노트", "type": typ})), Err(Fail::Refused(_))), "{typ}");
    }
}

#[test]
fn test_canvas_refusals() {
    let mut e = E::new();
    for (raw, field) in [
        (json!({"op": "area", "from": 7}), "to"),
        (json!({"op": "add", "request_id": RID, "title": "x", "areas": "아버지"}), "areas"),
        (json!({"op": "add", "request_id": RID, "title": "x", "areas": []}), "areas"),
        (json!({"op": "link", "from": 7}), "to"),
        (json!({"op": "link", "from": "7", "to": 8}), "from"),
        (json!({"op": "link", "from": 7, "to": 0}), "to"),
        (json!({"op": "link", "from": 7, "to": 8, "kind": "parent"}), "kind"),
        (json!({"op": "unlink", "link": 0}), "link"),
        (json!({"op": "adopt", "id": 7}), "parent"),
        (json!({"op": "adopt", "parent": 9}), "id"),
        (json!({"op": "adopt", "id": 7, "parent": "9"}), "parent"),
        (json!({"op": "cplace", "cards": []}), "op"),
        (json!({"op": "cremove", "id": 7}), "op"),
    ] {
        e.refused("edits.parse", raw, "bad_request", Some(field));
    }
}

#[test]
fn test_unknown_project_passes_candidates() {
    let mut c = Calls::new();
    let names = json!([{"id": 3, "name": "병원 마케팅", "subkind": "client"}]);
    let err = json!({"status": 409, "body": {"error": "unknown_project", "project": "병원", "candidates": names}});
    assert_eq!(
        c.ok("statuspage.api_refusal", json!([err, "add"])),
        json!([409, {"error": "unknown_project", "project": "병원", "candidates": names}])
    );
    let secret = json!({"status": 422, "body": {"error": "secret", "rule": "x"}});
    assert_eq!(c.ok("statuspage.api_refusal", json!([secret, "add"])), json!([422, {"error": "secret"}]));
}

#[test]
fn test_parse_check() {
    let mut e = E::new();
    let ck = check_op();
    assert_eq!(
        e.p(ck.clone()),
        edit("check", Value::Null, Value::Null, json!({"day": "2026-10-30", "key": "r2", "label": "산책", "done": true}), json!(RID))
    );
    assert_eq!(
        e.p(with(&ck, json!({"done": false, "key": "r10", "label": nfd("  줄넘기 ")})))["changes"],
        json!({"day": "2026-10-30", "key": "r10", "label": "줄넘기", "done": false})
    );
    assert_eq!(e.p(with(&ck, json!({"label": "가".repeat(40)})))["changes"]["label"], json!("가".repeat(40)));
    let mut cases: Vec<(Value, &str)> = ["day", "key", "label", "done", "request_id"].into_iter().map(|f| (without(&ck, f), f)).collect();
    let w = |over: Value| with(&ck, over);
    cases.extend([
        (w(json!({"id": 7})), "id"),
        (w(json!({"version": 1})), "version"),
        (w(json!({"title": "산책"})), "title"),
        (w(json!({"done": 1})), "done"),
        (w(json!({"done": "true"})), "done"),
        (w(json!({"done": null})), "done"),
        (w(json!({"key": "x1"})), "key"),
        (w(json!({"key": "r0"})), "key"),
        (w(json!({"key": "r01"})), "key"),
        (w(json!({"key": "R1"})), "key"),
        (w(json!({"key": "r1 "})), "key"),
        (w(json!({"key": 1})), "key"),
        (w(json!({"label": "가".repeat(41)})), "label"),
        (w(json!({"label": "산\u{200b}책"})), "label"),
        (w(json!({"label": "산책\u{200d}"})), "label"),
        (w(json!({"label": "\u{202e}산책"})), "label"),
        (w(json!({"label": "산\n책"})), "label"),
        (w(json!({"label": " \t "})), "label"),
        (w(json!({"label": 5})), "label"),
        (w(json!({"day": null})), "day"),
        (w(json!({"day": "2026-02-30"})), "day"),
        (w(json!({"day": "20261030"})), "day"),
        (w(json!({"request_id": RID.to_uppercase()})), "request_id"),
    ]);
    for (raw, field) in cases {
        e.refused("edits.parse", raw, "bad_request", Some(field));
    }
}

fn fill_op() -> Value {
    json!({"op": "fill", "request_id": RID, "type": "날씨", "day": "2026-10-30", "name": "오전", "value": "맑음"})
}

#[test]
fn test_parse_fill() {
    let mut e = E::new();
    let fill = fill_op();
    assert_eq!(
        e.p(fill.clone()),
        edit("fill", Value::Null, Value::Null, json!({"type": "날씨", "day": "2026-10-30", "name": "오전", "value": "맑음"}), json!(RID))
    );
    assert_eq!(e.p(with(&fill, json!({"value": ""})))["changes"]["value"], json!(""));
    assert_eq!(
        e.p(with(&fill, json!({"type": nfd("  날씨 "), "name": "  오전 "})))["changes"],
        json!({"type": "날씨", "day": "2026-10-30", "name": "오전", "value": "맑음"})
    );
    assert_eq!(
        e.p(with(&fill, json!({"type": "가".repeat(80), "name": "가".repeat(40), "value": "가".repeat(200)})))["changes"]["value"],
        json!("가".repeat(200))
    );
    let mut cases: Vec<(Value, &str)> =
        ["request_id", "type", "day", "name", "value"].into_iter().map(|f| (without(&fill, f), f)).collect();
    let w = |over: Value| with(&fill, over);
    cases.extend([
        (w(json!({"id": 7})), "id"),
        (w(json!({"version": 1})), "version"),
        (w(json!({"title": "날씨"})), "title"),
        (w(json!({"value": null})), "value"),
        (w(json!({"value": 1})), "value"),
        (w(json!({"value": "가".repeat(201)})), "value"),
        (w(json!({"value": "맑\u{202e}음"})), "value"),
        (w(json!({"name": "오\n전"})), "name"),
        (w(json!({"name": "가".repeat(41)})), "name"),
        (w(json!({"name": ""})), "name"),
        (w(json!({"type": "가".repeat(81)})), "type"),
        (w(json!({"type": " \t "})), "type"),
        (w(json!({"type": "날\u{2066}씨"})), "type"),
        (w(json!({"day": "2026-02-30"})), "day"),
        (w(json!({"request_id": RID.to_uppercase()})), "request_id"),
    ]);
    for (raw, field) in cases {
        e.refused("edits.parse", raw, "bad_request", Some(field));
    }
}

#[test]
fn test_fill_to_api() {
    let mut e = E::new();
    let fill = fill_op();
    let daily = |value: &str| json!(["POST", "/daily", {"actor": "other", "type": "날씨", "day": "2026-10-30", "set": {"오전": value}, "source_key": format!("dashboard:{RID}"), "text": "날씨 오전"}]);
    assert_eq!(e.api(fill.clone(), "other"), daily("맑음"));
    assert_eq!(e.api(with(&fill, json!({"value": ""})), "other"), daily(""));
    let note = json!({"id": 50, "type": "날씨", "props": {"오전": "맑음"}});
    assert_eq!(
        e.answer(fill.clone(), json!({"item": note, "created": true, "noop": false, "was": {}, "kept": [], "fields": []})),
        json!({"ok": true, "item": note})
    );
    assert_eq!(
        e.answer(
            with(&fill, json!({"value": ""})),
            json!({"item": null, "created": false, "noop": true, "was": {}, "kept": [], "fields": []})
        ),
        json!({"ok": true, "item": null})
    );
    assert_eq!(e.0.ok("edits.loggable", json!([fill])), json!(["fill", "-"]));
}

#[test]
fn test_check_to_api() {
    let mut e = E::new();
    let ck = check_op();
    let daily = |value: &str, text: &str, rid: &str| json!(["POST", "/daily", {"actor": "other", "type": "루틴", "day": "2026-10-30", "set": {"r2": value}, "source_key": format!("dashboard:{rid}"), "text": text}]);
    assert_eq!(e.api(ck.clone(), "other"), daily("했음", "산책 했음", RID));
    assert_eq!(e.api(with(&ck, json!({"done": false})), "other"), daily("", "산책 체크 풀기", RID));
    let other = "fedcba9876543210fedcba9876543210";
    assert_eq!(e.api(with(&ck, json!({"label": " 산책 ", "request_id": other})), "other"), daily("했음", "산책 했음", other));
    let note = json!({"id": 51, "type": "루틴", "props": {"r2": "했음"}});
    assert_eq!(
        e.answer(ck.clone(), json!({"item": note, "created": true, "noop": false, "was": {}, "kept": [], "fields": []})),
        json!({"ok": true, "item": note})
    );
    assert_eq!(
        e.answer(
            with(&ck, json!({"done": false})),
            json!({"item": null, "created": false, "noop": true, "was": {}, "kept": [], "fields": []})
        ),
        json!({"ok": true, "item": null})
    );
    assert_eq!(e.0.ok("edits.loggable", json!([ck])), json!(["check", "-"]));
}

#[test]
fn test_parse_routine() {
    let mut e = E::new();
    let (yoga, piano) = (add_yoga(), set_piano());
    assert_eq!(
        e.p(with(&yoga, json!({"name": nfd(" 요가 ")}))),
        edit("routine", Value::Null, json!(3), json!({"act": "add", "name": "요가", "days": [1, 3]}), Value::Null)
    );
    assert_eq!(e.p(piano.clone()), edit("routine", Value::Null, json!(3), json!({"act": "set", "key": "r1", "days": [2]}), Value::Null));
    assert_eq!(
        e.p(json!({"op": "routine", "act": "set", "version": 3, "key": "r2", "new_name": "걷기", "days": [7, 6, 5, 4, 3, 2, 1]})),
        edit(
            "routine",
            Value::Null,
            json!(3),
            json!({"act": "set", "key": "r2", "days": [1, 2, 3, 4, 5, 6, 7], "new_name": "걷기"}),
            Value::Null
        )
    );
    for act in ["pause", "resume", "remove"] {
        assert_eq!(
            e.p(json!({"op": "routine", "act": act, "version": 3, "key": "r10"})),
            edit("routine", Value::Null, json!(3), json!({"act": act, "key": "r10"}), Value::Null)
        );
    }
    let pause = json!({"op": "routine", "act": "pause", "version": 3, "key": "r1"});
    let (p, y, s) = (|o: Value| with(&piano, o), |o: Value| with(&yoga, o), |o: Value| with(&pause, o));
    for (raw, field) in [
        (p(json!({"days": []})), "days"),
        (p(json!({"days": [8]})), "days"),
        (p(json!({"days": [0]})), "days"),
        (p(json!({"days": [2, 2]})), "days"),
        (p(json!({"days": [true]})), "days"),
        (p(json!({"days": [2.0]})), "days"),
        (p(json!({"days": "2"})), "days"),
        (p(json!({"days": null})), "days"),
        (without(&yoga, "days"), "days"),
        (without(&yoga, "name"), "name"),
        (y(json!({"key": "r4"})), "key"),
        (y(json!({"new_name": "걷기"})), "new_name"),
        (without(&piano, "key"), "key"),
        (p(json!({"name": "피아노"})), "name"),
        (json!({"op": "routine", "act": "set", "version": 3, "key": "r1"}), "changes"),
        (s(json!({"days": [1]})), "days"),
        (s(json!({"new_name": "걷기"})), "new_name"),
        (s(json!({"key": "x1"})), "key"),
        (s(json!({"act": "move"})), "act"),
        (s(json!({"act": ["pause"]})), "act"),
        (s(json!({"act": null})), "act"),
        (without(&pause, "act"), "act"),
        (without(&pause, "version"), "version"),
        (s(json!({"version": null})), "version"),
        (s(json!({"version": 0})), "version"),
        (s(json!({"id": 7})), "id"),
        (s(json!({"request_id": RID})), "request_id"),
        (s(json!({"title": "피아노"})), "title"),
        (s(json!({"label": "피아노"})), "label"),
        (y(json!({"name": "가".repeat(41)})), "name"),
        (y(json!({"name": " \t "})), "name"),
        (y(json!({"name": "요\u{200b}가"})), "name"),
        (y(json!({"name": 5})), "name"),
        (json!({"op": "routine", "act": "set", "version": 3, "key": "r2", "new_name": "걷\n기"}), "new_name"),
    ] {
        e.refused("edits.parse", raw, "bad_request", Some(field));
    }
}

#[test]
fn test_routine_to_api() {
    let mut e = E::new();
    let body = |over: Value| {
        let mut b = json!({"actor": "other"});
        for (k, v) in over.as_object().unwrap() {
            b[k] = v.clone();
        }
        b["expected_version"] = json!(3);
        json!(["POST", "/routine", b])
    };
    assert_eq!(e.api(add_yoga(), "other"), body(json!({"op": "add", "name": "요가", "days": [1, 3]})));
    assert_eq!(e.api(set_piano(), "other"), body(json!({"op": "set", "key": "r1", "days": [2]})));
    assert_eq!(
        e.api(json!({"op": "routine", "act": "set", "version": 3, "key": "r2", "new_name": "걷기"}), "other"),
        body(json!({"op": "set", "key": "r2", "new_name": "걷기"}))
    );
    for act in ["pause", "resume", "remove"] {
        assert_eq!(e.api(json!({"op": "routine", "act": act, "version": 3, "key": "r3"}), "other"), body(json!({"op": act, "key": "r3"})));
    }
    let row = json!({"key": "r4", "label": "요가", "days": [1, 3], "state": "active", "since": "2026-10-31"});
    assert_eq!(
        e.answer(add_yoga(), json!({"version": 4, "routine": row, "noop": false})),
        json!({"ok": true, "version": 4, "routine": row, "noop": false})
    );
    assert_eq!(e.0.ok("edits.loggable", json!([add_yoga()])), json!(["routine", "-"]));
}

#[test]
fn test_answer_follows_the_op() {
    let mut e = E::new();
    let t = json!({"id": 7, "title": "우유 사기"});
    for op in [
        json!({"op": "set", "id": 7, "version": 3, "day": null}),
        done(),
        with(&done(), json!({"op": "drop"})),
        with(&done(), json!({"op": "reopen"})),
    ] {
        assert_eq!(e.answer(op, json!({"item": t, "replayed": false})), json!({"ok": true, "item": t}));
    }
    let add = json!({"op": "add", "request_id": RID, "title": "우유 사기"});
    assert_eq!(e.answer(add.clone(), json!({"items": [t], "replayed": false})), json!({"ok": true, "item": t}));
    assert_eq!(e.answer(add, json!({"items": [t], "replayed": true})), json!({"ok": true, "item": t, "replayed": true}));
    for (op, out) in
        [(done(), json!({"items": [t], "replayed": false})), (json!({"op": "add", "request_id": RID, "title": "가"}), json!({"item": t}))]
    {
        let parsed = e.p(op);
        match e.0.call("edits.answer", json!([parsed, out])) {
            Err(Fail::Crash(s)) => assert!(s.starts_with("KeyError"), "{s}"),
            other => panic!("KeyError 가 아님: {other:?}"),
        }
    }
}

/// 가짜 tailscale 이 할 일. 실행 파일은 프로그램을 부르므로 같은 답을 내는 스크립트로 바꾼다.
enum Run {
    Answer { code: i32, text: String },
    Timeout,
    Missing,
    NotExecutable,
    NotUtf8,
}

fn whois(stable_id: Option<&str>, name: Option<&str>, code: i32, out: Option<&str>) -> Run {
    let mut node = serde_json::Map::new();
    for (k, v) in [("StableID", stable_id), ("Name", name)] {
        if let Some(v) = v {
            node.insert(k.into(), json!(v));
        }
    }
    node.insert("Hostinfo".into(), json!({"Hostname": "localhost"}));
    let text = out.map_or_else(|| json!({"Node": node, "UserProfile": {"LoginName": "user@example.com"}}).to_string(), str::to_owned);
    Run::Answer { code, text }
}

fn phone() -> Run {
    whois(Some("nFAKEPHONE0CNTRL"), Some("phone.example.ts.net."), 0, None)
}

/// 가짜 tailscale 을 두고 `edits.device` 를 부른다. `(답, 프로그램이 받은 인자)`.
fn device(c: &mut Calls, allowed: &[&str], run: &Run) -> (Result<Value, Fail>, Option<String>) {
    let d = Tmp::new("whois");
    let (fake, argv, out) = (d.join("tailscale"), d.join("argv"), d.join("out"));
    let act = match run {
        Run::Answer { code, text } => {
            std::fs::write(&out, text).unwrap();
            format!("cat \"{}\"; exit {code}", out.display())
        }
        Run::Timeout => "exec sleep 9".to_owned(),
        Run::NotUtf8 => r"printf '\377'".to_owned(),
        Run::Missing | Run::NotExecutable => String::new(),
    };
    if !matches!(run, Run::Missing) {
        std::fs::write(&fake, format!("#!/bin/sh\nprintf \"%s\" \"$*\" > \"{}\"\n{act}\n", argv.display())).unwrap();
        let mode = if matches!(run, Run::NotExecutable) { 0o644 } else { 0o755 };
        std::fs::set_permissions(&fake, std::os::unix::fs::PermissionsExt::from_mode(mode)).unwrap();
    }
    let started = Instant::now();
    let got = c.call("edits.device", json!([allowed, fake.to_string_lossy(), ip()]));
    if matches!(run, Run::Timeout) {
        // 제한 시간 3초
        let took = started.elapsed().as_secs_f64();
        assert!(2.5 < took && took < 4.0, "{took}");
    }
    (got, std::fs::read_to_string(&argv).ok())
}

#[test]
fn test_device_says_why_it_refuses() {
    let mut c = Calls::new();
    let only = ["nFAKEPHONE0CNTRL"];
    let (got, seen) = device(&mut c, &only, &phone());
    assert_eq!(got, Ok(json!("phone.example.ts.net.")));
    assert_eq!(seen.as_deref(), Some(format!("whois --json {}", ip()).as_str()));
    let no_node = json!({"UserProfile": {"LoginName": "user@example.com"}}).to_string();
    let (bot, ph) = (Some("nFAKEBOTBOX0CNTRL"), Some("nFAKEPHONE0CNTRL"));
    let name = Some("phone.example.ts.net.");
    for (run, why) in [
        (whois(bot, Some("botbox.example.ts.net."), 0, None), "not_listed botbox.example.ts.net."),
        (whois(ph, name, 1, None), "whois_exit"),
        (whois(ph, name, 0, Some("{")), "whois_bad_json"),
        (whois(ph, name, 0, Some(&no_node)), "whois_bad_json"),
        (whois(None, name, 0, None), "whois_bad_json"),
        (whois(ph, None, 0, None), "whois_bad_json"),
        (whois(Some(""), name, 0, None), "whois_bad_json"),
        (whois(ph, Some("bot box\n"), 0, None), "whois_bad_json"),
        (whois(bot, Some("bot\nbox"), 0, None), "whois_bad_json"),
        (Run::Timeout, "whois_timeout"),
        (Run::Missing, "whois_missing"),
        (Run::NotExecutable, "whois_missing"),
        (Run::NotUtf8, "whois_bad_json"),
    ] {
        match device(&mut c, &only, &run).0 {
            Err(Fail::Refused(r)) => assert_eq!((r["code"].clone(), r["log_note"].clone()), (json!("view_only"), json!(why)), "{why}"),
            other => panic!("{why}: {other:?}"),
        }
    }
    let (got, seen) = device(&mut c, &[], &phone());
    match got {
        Err(Fail::Refused(r)) => assert_eq!((r["code"].clone(), r["log_note"].clone()), (json!("view_only"), json!("no_devices"))),
        other => panic!("{other:?}"),
    }
    assert_eq!(seen, None);
}

#[test]
fn test_origin_ok() {
    let mut c = Calls::new();
    let host = "127.0.0.1:18818";
    let mut ok = |h: Value| c.ok("edits.origin_ok", json!([h])) == json!(true);
    assert!(ok(json!({"Host": host})));
    assert!(ok(json!({"Host": host, "Origin": format!("http://{host}")})));
    for h in [
        json!({"Host": host, "Origin": "http://127.0.0.1:18820"}),
        json!({"Host": host, "Origin": "null"}),
        json!({"Host": host, "Origin": format!("https://{host}")}),
        json!({"Origin": format!("http://{host}")}),
        json!({}),
        json!({"Host": "", "Origin": "http://"}),
        json!({"Host": "Box.example.ts.net:8766", "Origin": "http://box.example.ts.net:8766"}),
    ] {
        assert!(!ok(h.clone()), "{h}");
    }
}

#[test]
fn test_owner_must_be_a_listed_actor() {
    let mut e = E::new();
    assert_eq!(e.0.ok("edits.owner", json!([{"owner_actor": "user", "engram_actors": ["mybot", "user"]}])), json!("user"));
    for raw in [
        json!({}),
        json!({"owner_actor": "user"}),
        json!({"owner_actor": "user", "engram_actors": ["mybot"]}),
        json!({"owner_actor": "", "engram_actors": [""]}),
        json!({"owner_actor": "u", "engram_actors": "user"}),
    ] {
        e.refused("edits.owner", raw, "edit_off", None);
    }
}

#[test]
fn test_load_body() {
    let mut c = Calls::new();
    let mut load = |b: Option<Vec<u8>>| c.ok("edits.load", json!([b]));
    assert_eq!(load(Some(json!({"op": "done"}).to_string().into_bytes())), json!({"op": "done"}));
    let mut fits = vec![b' '; BODY_MAX - 2];
    fits.extend(b"{}");
    assert_eq!(load(Some(fits)), json!({}));
    let mut over = vec![b' '; BODY_MAX - 1];
    over.extend(b"{}");
    for body in [None, Some(Vec::new()), Some(b"{".to_vec()), Some(vec![0xff]), Some(vec![b'['; 3000]), Some(over)] {
        let shown = body.as_ref().map(|b| b[..b.len().min(8)].to_vec());
        assert_eq!(load(body), Value::Null, "{shown:?}");
    }
    // 2048 겹은 천 겹을 넘어 load 가 None 을 준다. 시험은 parse 가 거절하는지만 본다.
    // 목록이 오면 serde_json 이 읽지 못해(겹 상한 128) 답 글을 그대로 넘긴다
    let nested = [vec![b'['; 2048], vec![b']'; 2048]].concat();
    let line = c.text("edits.load", &json!([nested]).to_string());
    let value = line.strip_prefix("{\"ok\": ").and_then(|l| l.trim_end().strip_suffix('}')).unwrap();
    let got = c.raw("edits.parse", &format!("[{value}]"));
    assert_eq!(got.unwrap_err().refused(), ("bad_request".to_owned(), json!("body")));
}

#[test]
fn test_loggable_and_query_id() {
    let mut c = Calls::new();
    let mut loggable = |raw: &str| c.raw("edits.loggable", &format!("[{raw}]")).unwrap();
    assert_eq!(loggable(r#"{"op": "done", "id": 7, "title": "password=x1"}"#), json!(["done", "7"]));
    assert_eq!(loggable(r#"{"op": "add", "title": "우유"}"#), json!(["add", "-"]));
    assert_eq!(loggable(r#"{"op": "reopen", "id": 7}"#), json!(["reopen", "7"]));
    for raw in ["null", r#"["done"]"#, r#"{"op": "x\ny", "id": "7\n"}"#, r#"{"op": ["done"], "id": 1000000000000000000000000000000}"#] {
        assert_eq!(loggable(raw), json!(["-", "-"]), "{raw}");
    }
    assert_eq!(c.ok("edits.query_id", json!(["7"])), json!(7));
    for s in [String::new(), "0".into(), "-1".into(), "7a".into(), "1".repeat(19), "\u{ff17}".into(), "7\n".into(), "9".repeat(5000)] {
        assert_eq!(c.ok("edits.query_id", json!([s])), Value::Null, "{}", &s[..s.len().min(20)]);
    }
}

// ---------- Gates ----------

#[derive(Clone)]
enum Body {
    J(Value),
    B(&'static [u8]),
}

/// 가짜 API 가 아는 것과 받은 것.
struct ApiState {
    gets: HashMap<String, (u16, Value)>,
    put: (u16, Body, u64),
    writes: Vec<String>,
    bodies: Vec<Value>,
}

/// 가짜 API, 가짜 tailscale, 그 둘을 보는 실행 파일 화면.
struct Gates {
    _work: Tmp,
    stderr: PathBuf,
    whois_as: PathBuf,
    calls: PathBuf,
    st: Arc<Mutex<ApiState>>,
    api: Option<Fake>,
    raw: toml::Table,
    screens: Vec<Screen>,
    local: u16,
    tailnet: u16,
}

impl Gates {
    fn new() -> Gates {
        let work = Tmp::new("gates");
        let (stderr, whois_as, calls) = (work.join("stderr"), work.join("whois-as"), work.join("whois-calls"));
        std::fs::write(&whois_as, "phone").unwrap();
        let st = Arc::new(Mutex::new(ApiState {
            gets: HashMap::from([("/item?id=7".to_owned(), (200, task()))]),
            put: (200, Body::J(json!({"item": with(&task(), json!({"version": 2, "status": "done"})), "replayed": false})), 0),
            writes: Vec::new(),
            bodies: Vec::new(),
        }));
        let state = st.clone();
        let api = Fake::start(move |req| {
            let (status, body, wait) = {
                let mut s = state.lock().unwrap();
                if req.method == "GET" {
                    let (code, v) = s
                        .gets
                        .get(&req.path)
                        .cloned()
                        .or_else(|| common::combined_projects(&req.path, |p| Some(s.gets.get(p).cloned().unwrap_or((200, json!([]))))))
                        .unwrap_or((200, json!([])));
                    (code, Body::J(v), 0)
                } else {
                    s.bodies.push(req.json());
                    s.writes.push(req.path.clone());
                    s.put.clone()
                }
            };
            std::thread::sleep(Duration::from_secs(wait));
            Some(match body {
                Body::J(v) => Reply::json(status, &v),
                Body::B(b) => Reply::bytes(status, "text/html", b),
            })
        });
        let tailscale = fake_tailscale(work.path());
        let raw: toml::Table = toml::from_str(&format!(
            r#"engram_url = "{}"
engram_allowed_hosts = []
owner_actor = "user"
engram_actors = ["mybot", "user"]
[status]
tailscale_bin = "{}"
edit_devices = ["nFAKEPHONE0CNTRL"]
"#,
            api.url(),
            tailscale.display()
        ))
        .unwrap();
        let mut g = Gates { _work: work, stderr, whois_as, calls, st, api: Some(api), raw, screens: Vec::new(), local: 0, tailnet: 0 };
        g.reload();
        g
    }

    /// 실행 파일은 설정을 시작할 때 읽는다. 새로 띄운다.
    fn reload(&mut self) {
        let s = self.screen();
        (self.local, self.tailnet) = (s.local, s.tailnet);
        self.screens.push(s);
    }

    fn screen(&self) -> Screen {
        Screen::start(&self.raw, Some("{}"), &self.stderr, &[("ENGRAM_FAKE_WHOIS", self.whois_as.as_path())])
    }

    /// 화면을 하나 더 띄우고 그 포트를 준다.
    fn handler(&mut self, local: bool) -> u16 {
        let s = self.screen();
        let port = s.port(local);
        self.screens.push(s);
        port
    }

    fn port(&self, local: bool) -> u16 {
        if local { self.local } else { self.tailnet }
    }

    fn log(&self) -> String {
        common::log(&self.stderr)
    }

    fn checks(&self) -> usize {
        self.log().matches("restore-check started").count()
    }

    fn whois_calls(&self) -> usize {
        std::fs::read_to_string(&self.calls).map_or(0, |t| t.lines().count())
    }

    fn who(&self, name: &str) {
        std::fs::write(&self.whois_as, name).unwrap();
    }

    fn writes(&self) -> Vec<String> {
        self.st.lock().unwrap().writes.clone()
    }

    fn last_body(&self) -> Value {
        self.st.lock().unwrap().bodies.last().cloned().unwrap_or(Value::Null)
    }

    fn set_put(&self, status: u16, body: Body) {
        self.st.lock().unwrap().put = (status, body, 0);
    }

    fn get(&self, path: &str, status: u16, body: Value) {
        self.st.lock().unwrap().gets.insert(path.to_owned(), (status, body));
    }

    fn edit(&self, local: bool, body: &Value, headers: &[(&str, &str)]) -> (u16, Value) {
        send(self.port(local), "POST", "/edit", Some(ascii_json(body).as_bytes()), headers)
    }

    fn edit_bytes(&self, local: bool, body: &[u8]) -> (u16, Value) {
        send(self.port(local), "POST", "/edit", Some(body), &EDIT)
    }

    fn form(&self, local: bool, headers: &[(&str, &str)]) -> (u16, Value) {
        send(self.port(local), "GET", "/edit?id=7", None, headers)
    }
}

fn view_only() -> (u16, Value) {
    (403, json!({"error": "view_only"}))
}

const EDIT_ONLY: [(&str, &str); 1] = [("X-Engram-Edit", "1")];

#[test]
fn test_header_gates_never_call_whois() {
    let g = Gates::new();
    assert_eq!(g.edit(false, &done(), &[("Content-Type", "application/json")]), (403, json!({"error": "no_edit_header"})));
    assert_eq!(
        g.edit(false, &done(), &[("X-Engram-Edit", "1"), ("Content-Type", "text/plain")]),
        (415, json!({"error": "bad_content_type"}))
    );
    assert_eq!(g.form(false, &[]), (403, json!({"error": "no_edit_header"})));
    // 머리글 값 끝 공백은 남는다
    assert_eq!(
        g.edit(false, &done(), &[("X-Engram-Edit", "1 "), ("Content-Type", "application/json")]),
        (403, json!({"error": "no_edit_header"}))
    );
    assert_eq!(g.form(false, &[("X-Engram-Edit", "1\t")]), (403, json!({"error": "no_edit_header"})));
    assert_eq!(g.whois_calls(), 0);
    assert_eq!(g.edit(false, &done(), &EDIT).0, 200);
    assert_eq!(g.whois_calls(), 1);
}

/// `soon(check)`. 5초 안에 참이 되면 참.
fn soon(check: impl Fn() -> bool) -> bool {
    let end = Instant::now() + Duration::from_secs(5);
    while Instant::now() < end {
        if check() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    false
}

#[test]
fn test_device_gate_runs_before_the_body_arrives() {
    let g = Gates::new();
    g.who("botbox");
    let (port, body) = (g.port(false), ascii_json(&done()).into_bytes());
    let mut s = connect(port, None);
    s.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
    s.write_all(&head(port, "POST", "/edit", &EDIT, Some(body.len()))).unwrap();
    let asked = soon(|| g.whois_calls() == 1);
    s.write_all(&body).unwrap();
    let got = answer_of(&read_all(&mut s));
    assert!(asked, "기기 검사가 본문을 기다렸어요");
    assert_eq!(got, view_only());
    assert!(g.log().contains("edit done id=7 403 - view_only not_listed botbox.example.ts.net.\n"), "{}", g.log());
    assert_eq!(g.writes(), Vec::<String>::new());
}

#[test]
fn test_malformed_body_from_a_bot_box_is_view_only() {
    let g = Gates::new();
    g.who("botbox");
    for body in [b"{".to_vec(), vec![b'['; 3000], b"op=done".to_vec()] {
        assert_eq!(g.edit_bytes(false, &body), view_only(), "{:?}", &body[..body.len().min(8)]);
    }
    assert_eq!(g.writes(), Vec::<String>::new());
}

#[test]
fn test_phone_reads_the_form_on_tailnet() {
    let g = Gates::new();
    let (code, got) = g.form(false, &EDIT_ONLY);
    assert_eq!((code, got["task"]["id"].clone(), got["projects"].clone()), (200, json!(7), json!([])));
    assert!(g.log().contains("edit get id=7 200 phone.example.ts.net.\n"));
}

#[test]
fn test_review_buttons_reach_projects_only() {
    let g = Gates::new();
    let hub = json!({"name": "client-hub", "statuses": [{"value": "활성", "stage": "진행중"}, {"value": "일시중지", "stage": "보류"}]});
    g.get("/item?id=9", 200, json!({"id": 9, "kind": "project", "version": 4, "type": "client-hub"}));
    g.get("/types", 200, json!([hub]));
    g.set_put(200, Body::J(json!({"item": {"id": 9, "kind": "project", "version": 5, "status": "일시중지"}})));
    assert_eq!(g.edit(true, &json!({"op": "hold", "id": 9}), &EDIT).0, 200);
    assert_eq!(
        g.last_body(),
        json!({"actor": "user", "id": 9, "expected_version": 4, "changes": {"status": "일시중지"}, "whole_body": true})
    );
    assert_eq!(g.edit(true, &json!({"op": "finish", "id": 9}), &EDIT), (409, json!({"error": "no_stage"})));
    g.set_put(200, Body::J(json!({"items": [{"id": 30, "kind": "note"}], "replayed": false})));
    assert_eq!(g.edit(true, &json!({"op": "keep", "id": 9, "request_id": RID}), &EDIT).0, 200);
    assert_eq!(
        (g.writes().last().cloned(), g.last_body()["items"].clone()),
        (Some("/capture".to_owned()), json!([{"kind": "log", "title": "검토: 계속 진행", "project_id": 9, "tags": ["작업일지"]}]))
    );
    let before = g.writes().len();
    assert_eq!(g.edit(true, &json!({"op": "hold", "id": 7}), &EDIT), (400, json!({"error": "not_a_project"})));
    assert_eq!(g.edit(true, &json!({"op": "done", "id": 9, "version": 4}), &EDIT), (400, json!({"error": "not_a_task"})));
    g.who("botbox");
    assert_eq!(g.edit(false, &json!({"op": "hold", "id": 9}), &EDIT), view_only());
    assert_eq!(g.writes().len(), before);
}

#[test]
fn test_log_reaches_tasks_and_projects_only() {
    let g = Gates::new();
    g.get("/item?id=12", 200, json!({"id": 12, "kind": "project", "version": 3}));
    g.get("/item?id=30", 200, json!({"id": 30, "kind": "note"}));
    g.set_put(200, Body::J(json!({"items": [{"id": 40, "kind": "note"}], "replayed": false})));
    assert_eq!(g.edit(true, &json!({"op": "log", "id": 7, "request_id": RID, "log": "할 일 쪽 기록"}), &EDIT).0, 200);
    assert_eq!(
        (g.writes().last().cloned(), g.last_body()["items"].clone()),
        (
            Some("/capture".to_owned()),
            json!([{"kind": "log", "title": "할 일 쪽 기록", "body": "[[#7]]", "tags": ["작업일지"], "project_id": null}])
        )
    );
    assert_eq!(g.edit(true, &json!({"op": "log", "id": 12, "request_id": RID, "log": "프로젝트 쪽\n둘째 줄"}), &EDIT).0, 200);
    assert_eq!(
        g.last_body()["items"][0],
        json!({"kind": "log", "title": "프로젝트 쪽", "body": "둘째 줄", "tags": ["작업일지"], "project_id": 12})
    );
    let before = g.writes().len();
    assert_eq!(
        g.edit(true, &json!({"op": "log", "id": 30, "request_id": RID, "log": "노트에"}), &EDIT),
        (400, json!({"error": "not_loggable"}))
    );
    let long = json!({"op": "log", "id": 7, "request_id": RID, "log": "가".repeat(10000)});
    assert_eq!(g.edit(true, &long, &EDIT).0, 200);
    assert_eq!(g.writes().len(), before + 1);
}

#[test]
fn test_note_ops_reach_notes_and_events_only() {
    let g = Gates::new();
    g.get("/item?id=30", 200, json!({"id": 30, "kind": "note", "version": 2}));
    g.set_put(200, Body::J(json!({"item": {"id": 30, "kind": "note", "version": 3}})));
    assert_eq!(g.edit(true, &json!({"op": "iset", "id": 30, "version": 2, "title": "고친 노트"}), &EDIT).0, 200);
    assert_eq!(g.last_body()["changes"], json!({"title": "고친 노트"}));
    assert_eq!(g.edit(true, &json!({"op": "drop", "id": 30, "version": 2}), &EDIT).0, 200);
    assert_eq!(g.last_body()["changes"], json!({"status": "cancelled"}));
    let before = g.writes().len();
    assert_eq!(
        g.edit(true, &json!({"op": "iset", "id": 7, "version": 1, "title": "할 일에"}), &EDIT),
        (400, json!({"error": "not_a_note"}))
    );
    assert_eq!(g.edit(true, &json!({"op": "restore", "id": 7, "version": 1}), &EDIT), (400, json!({"error": "not_a_note"})));
    assert_eq!(g.writes().len(), before);
}

/// 노트 본문은 4만 자까지 받는다(쪽으로 나뉜 긴 노트를 화면에서 통째로 고친다). 일정·할 일 본문은 그대로 1만 자다.
#[test]
fn test_long_note_body_limits() {
    let g = Gates::new();
    g.get("/item?id=30", 200, json!({"id": 30, "kind": "note", "version": 2}));
    g.get("/item?id=31", 200, json!({"id": 31, "kind": "event", "version": 2, "day": "2026-11-22"}));
    g.set_put(200, Body::J(json!({"item": {"id": 30, "kind": "note", "version": 3}})));
    let iset = |id: i64, n: usize| json!({"op": "iset", "id": id, "version": 2, "body": "가".repeat(n)});
    let before = g.writes().len();
    // g.edit 은 한글을 \uXXXX 로 적어 보낸다. 가장 긴 모양도 고치기 본문 한도 안이다
    assert_eq!(g.edit(true, &iset(30, 40000), &EDIT).0, 200);
    assert_eq!(g.last_body()["changes"]["body"].as_str().map(|b| b.chars().count()), Some(40000));
    assert_eq!(g.edit(true, &iset(30, 40001), &EDIT), (400, json!({"error": "bad_request", "field": "body"})));
    assert_eq!(g.edit(true, &iset(31, 10001), &EDIT), (400, json!({"error": "bad_request", "field": "body"})));
    let set = json!({"op": "set", "id": 7, "version": 1, "body": "가".repeat(10001)});
    assert_eq!(g.edit(true, &set, &EDIT), (400, json!({"error": "bad_request", "field": "body"})));
    assert_eq!(g.writes().len(), before + 1);
}

#[test]
fn test_device_gate_comes_before_the_owner_gate() {
    let mut g = Gates::new();
    g.raw.remove("owner_actor");
    g.reload();
    g.who("botbox");
    assert_eq!(g.edit(false, &done(), &EDIT), view_only());
    assert_eq!(g.form(false, &EDIT_ONLY), view_only());
    g.who("phone");
    let state = g.screens.last().unwrap().work.join("state");
    std::fs::create_dir_all(&state).unwrap();
    assert_eq!(g.edit(false, &done(), &EDIT), (503, json!({"error": "edit_off"})));
    assert_eq!(g.form(false, &EDIT_ONLY), (503, json!({"error": "edit_off"})));
    assert_eq!(g.writes(), Vec::<String>::new());
    assert!(!state.join("save-fails.tsv").exists(), "고치기 꺼짐은 저장 실패로 세지 않는다");
}

/// 1×1 PNG 의 16진 글자.
const DOT: &str = "89504e470d0a1a0a0000000d49484452000000010000000108060000001f15c4890000000d49444154789c6360f8cfc0f01f00050001ff89993d1d0000000049454e44ae426082";

#[test]
fn test_image_upload_passes_the_edit_gates_then_reaches_the_api() {
    let g = Gates::new();
    g.set_put(200, Body::J(json!({"id": 5, "bytes": 70})));
    let image = |body: &Value, headers: &[(&str, &str)]| send(g.port(false), "POST", "/image", Some(ascii_json(body).as_bytes()), headers);
    let dot = json!({"mime": "image/png", "hex": DOT});
    // 문은 고치기와 같은 차례다: 머리글 → 본문 종류 → 기기
    assert_eq!(image(&dot, &[("Content-Type", "application/json")]), (403, json!({"error": "no_edit_header"})));
    assert_eq!(image(&dot, &[("X-Engram-Edit", "1"), ("Content-Type", "text/plain")]), (415, json!({"error": "bad_content_type"})));
    assert_eq!(g.whois_calls(), 0);
    g.who("botbox");
    assert_eq!(image(&dot, &EDIT), view_only());
    assert_eq!(g.writes(), Vec::<String>::new());
    g.who("phone");
    assert_eq!(image(&dot, &EDIT), (200, json!({"ok": true, "id": 5, "url": "/img/5"})));
    assert_eq!(g.writes(), ["/image"]);
    assert_eq!(g.last_body(), json!({"actor": "user", "mime": "image/png", "hex": DOT}));
    assert!(g.log().contains("image id=5 200 "), "{}", g.log());
    assert!(!g.log().contains(&DOT[..32]), "로그에 바이트를 남기지 않는다");
    // 종류와 글자 모양은 API 에 가기 전에 본다
    let bad = |field: &str| (400, json!({"error": "bad_request", "field": field}));
    assert_eq!(image(&json!({"mime": "image/svg+xml", "hex": DOT}), &EDIT), bad("mime"));
    assert_eq!(image(&json!({"mime": "image/png", "hex": DOT.to_uppercase()}), &EDIT), bad("hex"));
    assert_eq!(image(&json!({"mime": "image/png", "hex": &DOT[1..]}), &EDIT), bad("hex"));
    assert_eq!(image(&json!({"mime": "image/png", "hex": ""}), &EDIT), bad("hex"));
    assert_eq!(image(&json!({"mime": "image/png"}), &EDIT), bad("image"));
    assert_eq!(image(&json!([1]), &EDIT), bad("image"));
    assert_eq!(g.writes(), ["/image"]);
    // 2MB 까지 받고, 넘으면 size 다(읽기 한도를 넘는 본문은 고치기처럼 읽지 않고 끊는다. 글 칸은 보내기 전에 크기를 본다)
    let top = 2 * 2 * 1024 * 1024;
    assert_eq!(image(&json!({"mime": "image/png", "hex": "ab".repeat(top / 2)}), &EDIT).0, 200);
    assert_eq!(image(&json!({"mime": "image/png", "hex": "ab".repeat(top / 2 + 1)}), &EDIT), bad("size"));
    assert_eq!(g.writes(), ["/image", "/image"]);
    // API 의 거절은 그 코드로 돌려준다
    g.set_put(409, Body::J(json!({"error": "bad_image"})));
    assert_eq!(image(&dot, &EDIT), (409, json!({"error": "bad_image"})));
    // 고치기 본문 한도는 그대로다
    assert_eq!(g.edit_bytes(false, &vec![b' '; BODY_MAX + 1]).0, 400);
}

#[test]
fn test_img_serves_the_stored_bytes() {
    let g = Gates::new();
    g.get("/image?id=5", 200, json!({"id": 5, "mime": "image/png", "hex": DOT}));
    g.get("/image?id=6", 404, json!({"error": "not_found"}));
    g.get("/image?id=7", 200, json!({"id": 7, "mime": "image/svg+xml", "hex": DOT}));
    g.get("/image?id=8", 200, json!({"id": 8, "mime": "image/png", "hex": "zz"}));
    let fetch = |path: &str| {
        let mut s = connect(g.port(true), None);
        s.write_all(&head(g.port(true), "GET", path, &[], None)).unwrap();
        let raw = read_all(&mut s);
        let end = raw.windows(4).position(|w| w == b"\r\n\r\n").unwrap_or(raw.len());
        let top = String::from_utf8_lossy(&raw[..end]).to_lowercase();
        let code: u16 = top.split_whitespace().nth(1).and_then(|c| c.parse().ok()).unwrap_or(0);
        (code, top, raw.get(end + 4..).unwrap_or_default().to_vec())
    };
    let (code, top, body) = fetch("/img/5");
    let bytes: Vec<u8> = (0..DOT.len() / 2).map(|i| u8::from_str_radix(&DOT[2 * i..2 * i + 2], 16).unwrap()).collect();
    assert_eq!((code, body), (200, bytes));
    for line in [
        "content-type: image/png",
        "x-content-type-options: nosniff",
        "cross-origin-resource-policy: same-origin",
        "content-security-policy: default-src 'none'",
        "cache-control: private, max-age=31536000, immutable",
    ] {
        assert!(top.contains(line), "{line}: {top}");
    }
    assert_eq!(fetch("/img/6").0, 404);
    for path in ["/img/", "/img/x", "/img/5/", "/img/1234567890123456789", "/img/-1"] {
        assert_eq!(fetch(path).0, 404, "{path}");
    }
    // API 가 받지 않는 종류나 깨진 글자를 주면 내보내지 않는다
    assert_eq!(fetch("/img/7").0, 502);
    assert_eq!(fetch("/img/8").0, 502);
}

#[test]
fn test_file_upload_passes_the_edit_gates_then_reaches_the_api() {
    let g = Gates::new();
    g.set_put(200, Body::J(json!({"id": 3, "bytes": 5, "name": "보고서 1.pdf"})));
    let up = |body: &[u8], headers: &[(&str, &str)]| send(g.port(false), "POST", "/file", Some(body), headers);
    let name = ("X-Engram-Name", "%EB%B3%B4%EA%B3%A0%EC%84%9C%201.pdf");
    let doc = [("X-Engram-Edit", "1"), ("Content-Type", "application/octet-stream"), name, ("X-Engram-Type", "application/pdf")];
    // 문은 그림과 같은 차례다: 머리글 → 본문 종류 → 기기
    assert_eq!(up(b"%PDF-", &[("Content-Type", "application/octet-stream"), name]), (403, json!({"error": "no_edit_header"})));
    assert_eq!(up(b"%PDF-", &EDIT), (415, json!({"error": "bad_content_type"})));
    assert_eq!(g.whois_calls(), 0);
    g.who("botbox");
    assert_eq!(up(b"%PDF-", &doc), view_only());
    assert_eq!(g.writes(), Vec::<String>::new());
    g.who("phone");
    assert_eq!(up(b"%PDF-", &doc), (200, json!({"ok": true, "id": 3, "name": "보고서 1.pdf", "url": "/file/3"})));
    assert_eq!(g.writes(), ["/file"]);
    // 바이트는 16진 글자로, 이름은 풀어서 넘긴다
    assert_eq!(g.last_body(), json!({"actor": "user", "name": "보고서 1.pdf", "mime": "application/pdf", "hex": "255044462d"}));
    assert!(g.log().contains("file id=3 200 "), "{}", g.log());
    assert!(!g.log().contains("pdf"), "로그에 이름, 종류를 남기지 않는다");
    // 경로는 떼고 이름만 남긴다
    let path = [("X-Engram-Edit", "1"), ("Content-Type", "application/octet-stream"), ("X-Engram-Name", "a%2Fb%5Cc.txt")];
    assert_eq!(up(b"x", &path).0, 200);
    assert_eq!(g.last_body()["name"], "c.txt");
    let bad = |field: &str| (400, json!({"error": "bad_request", "field": field}));
    let no_name = [("X-Engram-Edit", "1"), ("Content-Type", "application/octet-stream")];
    assert_eq!(up(b"x", &no_name), bad("name"));
    let ctl = [("X-Engram-Edit", "1"), ("Content-Type", "application/octet-stream"), ("X-Engram-Name", "a%0Ab")];
    assert_eq!(up(b"x", &ctl), bad("name"));
    assert_eq!(up(b"", &doc), bad("file"));
    assert_eq!(g.writes(), ["/file", "/file"]);
    // 10MB 까지 받고, 넘으면 size 다
    let top = 10 * 1024 * 1024;
    assert_eq!(up(&vec![7u8; top], &doc).0, 200);
    assert_eq!(g.last_body()["hex"].as_str().map(str::len), Some(2 * top));
    assert_eq!(up(&vec![7u8; top + 1], &doc), bad("size"));
    assert_eq!(g.writes(), ["/file", "/file", "/file"]);
    // API 의 거절은 그 코드로 돌려준다
    g.set_put(409, Body::J(json!({"error": "bad_file"})));
    assert_eq!(up(b"x", &doc), (409, json!({"error": "bad_file"})));
    // 고치기 본문 한도는 그대로다
    assert_eq!(g.edit_bytes(false, &vec![b' '; BODY_MAX + 1]).0, 400);
}

#[test]
fn test_file_is_always_a_download() {
    let g = Gates::new();
    g.get("/file?id=3", 200, json!({"id": 3, "name": "보고서 \"1\".pdf", "mime": "application/pdf", "bytes": 5, "hex": "255044462d"}));
    g.get("/file?id=4", 404, json!({"error": "not_found"}));
    g.get("/file?id=5", 200, json!({"id": 5, "name": "a.html", "mime": "text/html", "bytes": 1, "hex": "3c"}));
    g.get("/file?id=6", 200, json!({"id": 6, "name": "a.bin", "mime": "application/octet-stream", "bytes": 1, "hex": "zz"}));
    let fetch = |path: &str| {
        let mut s = connect(g.port(true), None);
        s.write_all(&head(g.port(true), "GET", path, &[], None)).unwrap();
        let raw = read_all(&mut s);
        let end = raw.windows(4).position(|w| w == b"\r\n\r\n").unwrap_or(raw.len());
        let top = String::from_utf8_lossy(&raw[..end]).into_owned();
        let code: u16 = top.split_whitespace().nth(1).and_then(|c| c.parse().ok()).unwrap_or(0);
        (code, top, raw.get(end + 4..).unwrap_or_default().to_vec())
    };
    let (code, top, body) = fetch("/file/3");
    assert_eq!((code, body), (200, b"%PDF-".to_vec()));
    let low = top.to_lowercase();
    for line in [
        "content-type: application/pdf",
        "x-content-type-options: nosniff",
        "cross-origin-resource-policy: same-origin",
        "content-security-policy: default-src 'none'; sandbox",
        "cache-control: private, max-age=31536000, immutable",
    ] {
        assert!(low.contains(line), "{line}: {top}");
    }
    assert!(top.contains("attachment; filename=\"___ _1_.pdf\"; filename*=UTF-8''%EB%B3%B4%EA%B3%A0%EC%84%9C%20%221%22.pdf"), "{top}");
    // 페이지가 될 수 있는 종류는 이름표를 붙이지 않는다
    let (code, top, _) = fetch("/file/5");
    assert_eq!(code, 200);
    assert!(top.to_lowercase().contains("content-type: application/octet-stream"), "{top}");
    assert!(top.contains("attachment; filename=\"a.html\""), "{top}");
    assert_eq!(fetch("/file/4").0, 404);
    for path in ["/file/", "/file/x", "/file/3/", "/file/1234567890123456789", "/file/-1"] {
        assert_eq!(fetch(path).0, 404, "{path}");
    }
    assert_eq!(fetch("/file/6").0, 502);
}

#[test]
fn test_probe_says_only_whether_this_device_may_edit() {
    let g = Gates::new();
    let probe = || send(g.port(false), "GET", "/edit?probe=1", None, &EDIT_ONLY);
    assert_eq!(probe(), (200, json!({"ok": true})));
    g.who("botbox");
    assert_eq!(probe(), view_only());
    assert_eq!(g.writes(), Vec::<String>::new());
}

#[test]
fn test_view_only_logs_why() {
    let g = Gates::new();
    for (who, why) in [("botbox", "not_listed botbox.example.ts.net."), ("down", "whois_exit"), ("garbled", "whois_bad_json")] {
        g.who(who);
        assert_eq!(g.edit(false, &done(), &EDIT), view_only(), "{who}");
        assert!(g.log().contains(&format!("edit done id=7 403 - view_only {why}\n")), "{who}");
    }
}

#[test]
fn test_bad_edit_devices_say_so_once_and_stay_closed() {
    let mut g = Gates::new();
    g.raw["status"].as_table_mut().unwrap().insert("edit_devices".into(), toml::Value::String("nFAKEPHONE0CNTRL".into()));
    let before = g.log();
    let port = g.handler(false);
    assert_eq!(g.log()[before.len()..].lines().count(), 1, "{}", g.log());
    assert_eq!(send(port, "POST", "/edit", Some(ascii_json(&done()).as_bytes()), &EDIT), view_only());
    assert!(g.log().contains("edit done id=7 403 - view_only no_devices\n"));
    assert_eq!(g.whois_calls(), 0);
}

#[test]
fn test_restore_check_needs_the_exact_origin() {
    let g = Gates::new();
    let port = g.port(true);
    let form = ("Content-Type", "application/x-www-form-urlencoded");
    for origin in ["http://127.0.0.1:5173".to_owned(), format!("http://localhost:{port}"), "null".to_owned()] {
        assert_eq!(send(port, "POST", "/restore-check", Some(b""), &[form, ("Origin", &origin)]).0, 403, "{origin}");
    }
    assert_eq!(g.checks(), 0);
    let mine = format!("http://127.0.0.1:{port}");
    assert_eq!(send(port, "POST", "/restore-check", Some(b""), &[form, ("Origin", &mine)]).0, 303);
    assert_eq!(g.checks(), 1);
}

#[test]
fn test_refusals_read_the_body_so_the_answer_arrives() {
    let g = Gates::new();
    let (body, other) = (vec![b'x'; 60000], ("Origin", "http://127.0.0.1:5173"));
    let cases = [
        (true, "/restore-check", vec![other], 403),
        (true, "/edit", vec![EDIT[0], EDIT[1], other], 403),
        (true, "/edit", vec![("Content-Type", "application/json")], 403),
        (true, "/", vec![], 404),
        (false, "/", vec![], 403),
        (false, "/edit", vec![EDIT[0], ("Content-Type", "text/plain")], 415),
    ];
    for (local, path, headers, code) in cases {
        let port = g.port(local);
        let mut s = connect(port, None);
        s.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
        s.write_all(&[head(port, "POST", path, &headers, Some(body.len())), body.clone()].concat()).unwrap();
        assert_eq!(answer_of(&read_all(&mut s)).0, code, "{local} {path}");
    }
    assert_eq!(g.checks(), 0);
}

#[test]
fn test_silent_clients_are_dropped() {
    let mut g = Gates::new();
    // 실행 파일의 제한은 10초로 고정이다
    let wait = Some(Duration::from_secs(15));
    let port = g.handler(true);
    let mut s = connect(port, None);
    s.set_read_timeout(wait).unwrap();
    let mut one = [0u8; 1];
    assert_eq!(s.read(&mut one).unwrap(), 0);
    let mut s = connect(port, None);
    s.set_read_timeout(wait).unwrap();
    s.write_all(&head(port, "POST", "/edit", &EDIT, Some(100))).unwrap();
    assert_eq!(answer_of(&read_all(&mut s)), (400, json!({"error": "bad_request", "field": "body"})));
    assert_eq!(g.writes(), Vec::<String>::new());
}

#[test]
fn test_proxy_headers_make_the_local_handler_view_only() {
    let g = Gates::new();
    for name in ["X-Forwarded-For", "Forwarded", "Tailscale-User-Login"] {
        assert_eq!(g.edit(true, &done(), &[EDIT[0], EDIT[1], (name, "x")]), view_only(), "{name}");
        assert_eq!(g.form(true, &[EDIT_ONLY[0], (name, "x")]), view_only(), "{name}");
    }
    assert_eq!(g.writes(), Vec::<String>::new());
    assert_eq!(g.edit(true, &done(), &EDIT).0, 200);
}

#[test]
fn test_timeout_after_send_is_504_and_no_answer_is_502() {
    let mut g = Gates::new();
    // 실행 파일의 API 제한은 30초로 고정이다. 31초로 두면 바쁠 때 화면 쪽 시계가 1초 넘게 늦게 돌기 시작해
    // 답이 먼저 닿고 200 이 나왔다(2026-11-27). 넉넉히 늦게 답한다. 시험은 답을 기다리지 않아 걸리는 시간은 같다
    g.st.lock().unwrap().put.2 = 45;
    assert_eq!(g.edit(true, &done(), &EDIT), (504, json!({"error": "api_timeout"})));
    assert_eq!(g.writes(), ["/item"]);
    drop(g.api.take());
    assert_eq!(g.edit(true, &done(), &EDIT), (502, json!({"error": "api_down"})));
}

#[test]
fn test_save_failures_are_counted_a_day_but_refusals_are_not() {
    let mut g = Gates::new();
    let state = g.screens.last().unwrap().work.join("state");
    std::fs::create_dir_all(&state).unwrap();
    let count = || std::fs::read_to_string(state.join("save-fails.tsv")).unwrap_or_default();
    g.set_put(409, Body::J(json!({"error": "version_conflict"})));
    assert_eq!(g.edit(true, &done(), &EDIT).0, 409);
    assert_eq!(g.edit(true, &json!({"op": "nope"}), &EDIT).0, 400);
    assert_eq!(count(), "", "입력 거절은 세지 않는다");
    g.set_put(500, Body::J(json!({"error": "boom"})));
    assert_eq!(g.edit(true, &done(), &EDIT).0, 500);
    drop(g.api.take());
    assert_eq!(g.edit(true, &done(), &EDIT), (502, json!({"error": "api_down"})));
    let line = count();
    let f: Vec<&str> = line.trim_end().split('\t').collect();
    assert!(line.lines().count() == 1 && f.len() == 2 && f[1] == "2", "{line:?}");
}

#[test]
fn test_odd_api_answers_are_500_internal() {
    let mut g = Gates::new();
    g.set_put(200, Body::J(json!({"ok": true})));
    assert_eq!(g.edit(true, &done(), &EDIT), (500, json!({"error": "internal"})));
    assert!(g.log().contains("edit done id=7 500 local internal KeyError\n"), "{}", g.log());
    g.set_put(409, Body::J(json!([1])));
    assert_eq!(g.edit(true, &done(), &EDIT), (500, json!({"error": "internal"})));
    assert!(g.log().contains("edit done id=7 500 local internal\n"));
    g.set_put(200, Body::B(b"<html>ok</html>"));
    assert_eq!(g.edit(true, &done(), &EDIT), (500, json!({"error": "internal"})));
    g.raw.remove("engram_url");
    g.reload();
    assert_eq!(g.edit(true, &done(), &EDIT), (500, json!({"error": "internal"})));
    assert_eq!(g.log().matches("edit done id=7 500 local internal KeyError\n").count(), 2, "{}", g.log());
}

#[test]
fn test_refused_edit_logs_the_method_it_got() {
    let g = Gates::new();
    for method in ["PUT", "DELETE"] {
        let got = send(g.port(true), method, "/edit?id=7", None, &[EDIT[0], EDIT[1], ("Host", "evil.example")]);
        assert_eq!(got, (403, json!({"error": "bad_host"})), "{method}");
        assert!(g.log().contains(&format!("edit {} id=7 403 - bad_host\n", method.to_lowercase())), "{method}");
    }
}

#[test]
fn test_error_lines_carry_no_request_text() {
    let g = Gates::new();
    let port = g.port(true);
    for (line, code) in
        [(&b"PASSWORD=x1 /edit HTTP/1.0"[..], 501), (&b"GET /x?password=x1 HTTP/1.0 extra"[..], 400), (&b"OPTIONS /edit HTTP/1.0"[..], 501)]
    {
        let mut s = connect(port, None);
        s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        s.write_all(&[line, b"\r\n\r\n"].concat()).unwrap();
        let got = read_all(&mut s);
        assert_eq!(answer_of(&got).0, code, "{}", String::from_utf8_lossy(line));
    }
    let log = g.log();
    assert!(!log.to_lowercase().contains("password"));
    let tails: Vec<&str> = log.lines().map(|x| x.split_once(' ').map_or("", |p| p.1)).collect();
    assert_eq!(tails, ["http 501 -", "http 400 -", "http 501 OPTIONS"]);
}

/// `tailscale serve`(HTTPS) 뒤의 127.0.0.1 문(`[status] serve_port`). 사람 기기는 앞문이 적은 `X-Forwarded-For` 로만 보고,
/// 그 값이 하나의 tailnet 주소가 아니거나 HTTPS·이름이 맞지 않으면 화면도 열지 않는다. 127.0.0.1 특권(복원 점검)은 없다.
#[test]
fn test_serve_front_trusts_only_the_forwarded_tailnet_device() {
    let mut g = Gates::new();
    let sp = engram_testkit::proc::free_port();
    g.raw.insert("engram_allowed_hosts".into(), toml::Value::Array(vec![toml::Value::String("box.example.ts.net".into())]));
    g.raw["status"].as_table_mut().unwrap().insert("serve_port".into(), toml::Value::Integer(sp.into()));
    g.reload();
    let (ip, host) = (ip(), "box.example.ts.net");
    let front = |extra: &[(&'static str, String)]| {
        let mut h: Vec<(&str, String)> =
            vec![("Host", host.to_owned()), ("X-Forwarded-Proto", "https".to_owned()), ("X-Forwarded-For", ip.clone())];
        h.extend(extra.iter().cloned());
        h
    };
    let call = |method: &str, path: &str, h: &[(&str, String)], body: Option<&[u8]>| {
        let h: Vec<(&str, &str)> = h.iter().map(|(k, v)| (*k, v.as_str())).collect();
        send(sp, method, path, body, &h)
    };
    let probe = |h: &[(&str, String)]| call("GET", "/edit?probe=1", h, None);
    let edit = [("X-Engram-Edit", "1".to_owned())];

    // 앞문이 적은 기기가 edit_devices 에 있으면 고친다. whois 는 그 주소로 묻는다
    let before = g.whois_calls();
    assert_eq!(probe(&front(&edit)), (200, json!({"ok": true})));
    assert_eq!(g.whois_calls(), before + 1);
    let asked = std::fs::read_to_string(&g.calls).unwrap();
    assert_eq!(asked.lines().last(), Some(ip.as_str()));
    g.who("botbox");
    assert_eq!(probe(&front(&edit)), view_only());
    g.who("phone");
    // 보기도 이 문으로 열린다
    assert_eq!(call("GET", "/favicon.ico", &front(&[]), None).0, 200);
    // Origin 은 https 만
    assert_eq!(probe(&front(&[edit[0].clone(), ("Origin", format!("https://{host}"))])), (200, json!({"ok": true})));
    assert_eq!(probe(&front(&[edit[0].clone(), ("Origin", format!("http://{host}"))])).0, 403);

    // 앞문 표시가 틀리면 화면도 열지 않고 whois 도 부르지 않는다
    let calls = g.whois_calls();
    let base = |drop: &str| front(&edit).into_iter().filter(|(k, _)| *k != drop).collect::<Vec<_>>();
    let two = format!("{ip}, {ip}");
    for (why, h) in [
        ("XFF 없음", base("X-Forwarded-For")),
        ("https 아님", base("X-Forwarded-Proto")),
        ("주소 둘", base("X-Forwarded-For").into_iter().chain([("X-Forwarded-For", two.clone())]).collect()),
        ("tailnet 밖", base("X-Forwarded-For").into_iter().chain([("X-Forwarded-For", "127.0.0.1".to_owned())]).collect()),
        ("Funnel", front(&[("Tailscale-Funnel-Request", "?1".to_owned())])),
    ] {
        let (code, _) = probe(&h);
        assert_eq!(code, 403, "{why}");
        assert_eq!(call("GET", "/favicon.ico", &h, None).0, 403, "{why}");
    }
    assert_eq!(g.whois_calls(), calls);
    // 이름이 engram_allowed_hosts 에 없으면 403(127.0.0.1 이름도 이 문에서는 받지 않는다)
    for bad in ["other.example.ts.net".to_owned(), format!("127.0.0.1:{sp}")] {
        let h: Vec<(&str, String)> = front(&[]).into_iter().map(|(k, v)| if k == "Host" { (k, bad.clone()) } else { (k, v) }).collect();
        assert_eq!(call("GET", "/favicon.ico", &h, None).0, 403, "{bad}");
    }
    // 오프라인 읽기의 서비스 워커. 브라우저가 열 때마다 새 판인지 묻는다
    let sw = {
        let owned = front(&[]);
        let h: Vec<(&str, &str)> = owned.iter().map(|(k, v)| (*k, v.as_str())).collect();
        engram_testkit::http::raw(sp, &common::request(sp, "GET", "/sw.js", None, &h))
    };
    let of = |k: &str| sw.headers.iter().find(|(n, _)| n.eq_ignore_ascii_case(k)).map(|(_, v)| v.as_str());
    assert_eq!((sw.status, of("Content-Type"), of("Cache-Control")), (200, Some("text/javascript; charset=utf-8"), Some("no-cache")));
    assert!(String::from_utf8_lossy(&sw.body).contains(r#"const PAGES="engram-pages-v1""#));
    // 복원 점검 POST 는 이 문에서 안 된다
    assert_eq!(call("POST", "/restore-check", &front(&[]), Some(b"")).0, 403);
    assert_eq!(g.checks(), 0);
}

#[test]
fn test_bad_serve_port_says_so_and_stays_closed() {
    let mut g = Gates::new();
    let before = g.log();
    g.raw["status"].as_table_mut().unwrap().insert("serve_port".into(), toml::Value::String("8769".into()));
    g.reload();
    assert!(g.log()[before.len()..].contains("serve_port 설정이 틀려서 열지 않아요"), "{}", g.log());
}
