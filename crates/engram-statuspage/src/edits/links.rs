//! 연결, 캔버스 자리, 지우기, 화면 순서, 태그 동작의 API 요청.

use super::*;

pub(super) fn link_body(e: &Edit, owner: &str, kind: &str) -> R<Api> {
    Ok((
        "POST",
        "/link",
        Value::dict([
            ("actor", Value::str(owner)),
            ("from", entry(&e.changes, "from")?.clone()),
            ("to", entry(&e.changes, "to")?.clone()),
            ("kind", Value::str(kind)),
        ]),
    ))
}

/// 판에서 그은 선. 「캔버스에서 그음」(props.via=canvas)을 붙여 이관 묶음의 related 와 가른다. 화이트보드는 이 선만 그린다.
pub(super) fn link(e: &Edit, owner: &str) -> R<Api> {
    let (m, p, mut body) = link_body(e, owner, LINK_KIND)?;
    if let Value::Dict(d) = &mut body {
        d.insert("props".into(), Value::dict([("via", Value::str("canvas"))]));
    }
    Ok((m, p, body))
}

/// 달력의 「할 일 더하기」. from 이 새 할 일, to 가 일정이다.
pub(super) fn attach(e: &Edit, owner: &str) -> R<Api> {
    link_body(e, owner, LINK_KIND)
}

/// 단계 보기의 선후 잇기. from 이 뒤의 일, to 가 앞 일이다.
pub(super) fn dep_link(e: &Edit, owner: &str) -> R<Api> {
    link_body(e, owner, "depends_on")
}

/// 「잠금 풀기」. 소유자가 남의 잡기를 내려놓는다.
pub(super) fn unlock(e: &Edit, owner: &str) -> R<Api> {
    Ok(("POST", "/work/release", merged(vec![("actor", Value::str(owner)), ("id", e.id.clone())], &e.changes)))
}

/// 봇 묶음 되돌리기. 본문의 actor 는 주인 이름표다(주인은 아무 묶음이나, 봇은 제 묶음만 되돌린다).
pub(super) fn set_revert(e: &Edit, owner: &str) -> R<Api> {
    Ok(("POST", "/sets/revert", Value::dict([("actor", Value::str(owner)), ("id", entry(&e.changes, "set_id")?.clone())])))
}

/// 론도 연결 스위치. 본문의 actor 는 주인 이름표다(API 가 주인만 받는다).
pub(super) fn door(e: &Edit, owner: &str) -> R<Api> {
    Ok(("POST", "/rondo/switch", merged(vec![("actor", Value::str(owner))], &e.changes)))
}

/// PM 연결 스위치. [`door`] 와 같다.
pub(super) fn pm_door(e: &Edit, owner: &str) -> R<Api> {
    Ok(("POST", "/pm/switch", merged(vec![("actor", Value::str(owner))], &e.changes)))
}

pub(super) fn area_link(e: &Edit, owner: &str) -> R<Api> {
    link_body(e, owner, "area")
}

pub(super) fn supersede(e: &Edit, owner: &str) -> R<Api> {
    link_body(e, owner, "supersedes")
}

pub(super) fn with_link(e: &Edit, owner: &str) -> R<Api> {
    link_body(e, owner, "with")
}

pub(super) fn unlink(e: &Edit, owner: &str) -> R<Api> {
    Ok(("POST", "/link/remove", Value::dict([("actor", Value::str(owner)), ("id", entry(&e.changes, "link")?.clone())])))
}

pub(super) fn adopt(e: &Edit, owner: &str) -> R<Api> {
    Ok((
        "POST",
        "/parent",
        Value::dict([("actor", Value::str(owner)), ("id", e.id.clone()), ("parent", entry(&e.changes, "parent")?.clone())]),
    ))
}

/// 열쇠 몇 개만 바꾸거나 지운다. 카드 하나를 놓을 때 쓴다.
pub(super) fn save_spot(e: &Edit, owner: &str) -> R<Api> {
    Ok((
        "POST",
        "/board/spots/patch",
        Value::dict([
            ("actor", Value::str(owner)),
            ("id", e.id.clone()),
            ("set", entry(&e.changes, "spots")?.clone()),
            ("drop", entry(&e.changes, "drop")?.clone()),
        ]),
    ))
}

pub(super) fn purge_item(e: &Edit, owner: &str) -> R<Api> {
    let c = &e.changes;
    let mut out = vec![
        ("actor", Value::str(owner)),
        ("id", e.id.clone()),
        ("reason", entry(c, "reason")?.clone()),
        ("contents", c.get("contents").cloned().unwrap_or(Value::Bool(false))),
    ];
    if let Some(n) = c.get("inside") {
        out.push(("inside", n.clone()));
    }
    out.push(("apply", c.get("apply").cloned().unwrap_or(Value::Bool(false))));
    Ok(("POST", "/purge-item", merged(out, &Changes::new())))
}

pub(super) fn clear_history(e: &Edit, owner: &str) -> R<Api> {
    let c = &e.changes;
    Ok((
        "POST",
        "/clear-history",
        Value::dict([
            ("actor", Value::str(owner)),
            ("id", e.id.clone()),
            ("reason", entry(c, "reason")?.clone()),
            ("apply", c.get("apply").cloned().unwrap_or(Value::Bool(false))),
        ]),
    ))
}

pub(super) fn save_order(e: &Edit, owner: &str) -> R<Api> {
    Ok((
        "POST",
        "/prefs",
        Value::dict([
            ("actor", Value::str(owner)),
            ("name", entry(&e.changes, "name")?.clone()),
            ("value", entry(&e.changes, "keys")?.clone()),
        ]),
    ))
}

pub(super) fn tag_work(e: &Edit, owner: &str) -> R<Api> {
    let c = &e.changes;
    let none = || Value::List(Vec::new());
    let mut out =
        vec![("actor", Value::str(owner)), ("op", entry(c, "tag_op")?.clone()), ("tags", c.get("names").cloned().unwrap_or_else(none))];
    if let Some(t) = c.get("target") {
        out.push(("target", t.clone()));
    }
    out.push(("scope", c.get("scope").cloned().unwrap_or_else(none)));
    out.push(("apply", c.get("apply").cloned().unwrap_or(Value::Bool(false))));
    Ok(("POST", "/tags", merged(out, &Changes::new())))
}

pub(super) fn tag_undo(e: &Edit, owner: &str) -> R<Api> {
    Ok(("POST", "/tags/undo", Value::dict([("actor", Value::str(owner)), ("op_id", entry(&e.changes, "op_id")?.clone())])))
}
