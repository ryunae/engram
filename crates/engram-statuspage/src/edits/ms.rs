//! 원고 화면(/write) 동작(`ms-…`)의 칸 검사와 API 요청.

use super::*;

/// 원고·자료집 만들기(`pnew` + 틀 「원고」나 「자료집」)인데 `/types` 에 그 틀이 없으면 먼저 보낼 요청 `/ms/init`.
/// 첫 이용자가 CLI 없이 화면에서 원고를 만들게 한다. `ms init` 은 없는 틀만 만들어 운영 DB(틀이 있음)에서는 부르지 않는다.
pub fn ms_frames_first(e: &Edit, types: &dyn Fn() -> R<Value>, owner: &str) -> R<Option<Api>> {
    let want = match (e.op.as_str(), e.changes.get("type")) {
        ("pnew", Some(Value::Str(t))) if t == MS_BOOK || t == MS_SHELF => t.clone(),
        _ => return Ok(None),
    };
    let have = items(&types()?)?.iter().any(|t| get(t, "name").is_ok_and(|n| is(n, &want)));
    Ok((!have).then(|| ("POST", "/ms/init", Value::dict([("actor", Value::str(owner))]))))
}

/// 원고 화면에서 고치는 틀 칸. ms-set 이 props 로 옮긴다.
pub const MS_PROPS: [&str; 12] = [
    "synopsis",
    "label",
    "scene_status",
    "include",
    "notes",
    "target_words",
    "pov",
    "place",
    "story_date",
    "episode_no",
    "target_chars",
    "published_at",
];
/// 숫자로 두는 틀 칸. 화면은 글자로 보내고 `for_ms`·`ms_add` 가 숫자로 바꾼다.
const MS_NUMBERS: [&str; 3] = ["target_words", "episode_no", "target_chars"];
/// 회차(`episode`)는 본문을 직접 가진 연재 한 화다(062). 폴더(`folder`)는 뺐다. 그릇은 장 하나다.
/// 틀의 선택지에는 `folder` 가 남아 있어 옛 글은 그대로 읽히지만(화면은 장으로 본다), 화면에서 새로 만들거나 고를 수는 없다.
pub const MS_ROLES: [&str; 7] = ["scene", "chapter", "character", "place", "episode", "item", "lore"];
/// 자료 서랍이 거는 연결. 인물은 `cast`, 장소는 `setting`, 아이템·설정과 원고 → 자료집은 `bookmark` 다(065).
pub const MS_LINKS: [&str; 3] = ["cast", "setting", "bookmark"];
/// 한 번에 고르는 조각 수. 본문 4만 자의 줄 수보다 넉넉하다.
const PIECES_MAX: usize = 20_000;
/// `ms-move` 가 한 번에 받는 글 수(`/ms/move` 의 `ids` 와 같다).
const MOVE_MAX: usize = 200;
/// `ms-replace` 가 한 번에 받는 글 수(`/ms/replace` 의 `rows` 와 같다)와 찾을 말·바꿀 말의 길이(글자).
const REPLACE_MAX: usize = 500;
pub const REPLACE_CHARS: usize = 100;

/// 한 줄 글. 비우면 그 칸을 지운다.
fn short_text(v: &Value) -> F<Value> {
    let t = clean(v)?;
    if chars(&t) > 200 || hides(&t, "") {
        return Err(Bad);
    }
    Ok(Value::Str(t))
}

/// 원고 화면(/write) 동작(`ms-…`)의 칸. 여기 없는 칸은 `field` 가 본다.
/// 장면 본문과 제안 글은 노트 본문과 같은 길이(NOTE_MAX)까지 받는다. 틀 칸은 글자로 받고 빈 글자면 지운다(`for_ms`).
pub(super) fn ms_field(k: &str, v: &Value) -> Option<F<Value>> {
    Some(match k {
        "body" | "text" => long_text(v, NOTE_MAX),
        "synopsis" => long_text(v, SUMMARY_MAX),
        "notes" => long_text(v, LOG_MAX),
        "label" | "scene_status" | "include" | "pov" | "place" | "note" => short_text(v),
        "story_date" | "published_at" => text(v).and_then(|t| if t.is_empty() || is_day(t) { Ok(v.clone()) } else { Err(Bad) }),
        "target_words" | "episode_no" | "target_chars" | "daily_target" => {
            text(v).and_then(|t| if t.len() <= 7 && t.bytes().all(|b| b.is_ascii_digit()) { Ok(v.clone()) } else { Err(Bad) })
        }
        "field" => one_of(v, &["body", "synopsis"]),
        "role" => one_of(v, &MS_ROLES),
        "kind" => one_of(v, &MS_LINKS),
        "proposal" | "snapshot" | "finding" => item_id(v),
        "mark" => one_of(v, &["open", "fixed", "skipped"]),
        // 찾아 바꾸기의 말. 글자 그대로 찾으므로 앞뒤 빈칸을 자르지 않는다. 찾을 말은 빈칸만이면 안 된다
        "find" | "with" => text(v).map(nfc).and_then(|t| {
            let fits = (1..=REPLACE_CHARS).contains(&chars(&t)) && !t.contains(['\n', '\r']) && (k == "with" || !t.trim().is_empty());
            if fits { Ok(Value::Str(t)) } else { Err(Bad) }
        }),
        "case" => flag(v),
        // 바꿀 글과 화면이 본 버전(되돌릴 때는 스냅샷과 바꾼 뒤 버전)의 쌍들. 나무와 버전은 API 가 본다
        "rows" => list(v).and_then(|rs| {
            let pair = |r: &Value| matches!(r, Value::List(p) if p.len() == 2 && is_id(&p[0]) && int_in(&p[1], 1, VERSION_TOP));
            if !rs.is_empty() && rs.len() <= REPLACE_MAX && rs.iter().all(pair) { Ok(v.clone()) } else { Err(Bad) }
        }),
        // 한 번에 옮길 글(목록 보기의 여러 개 고르기). 틀과 그릇은 API 가 본다
        "ids" => {
            list(v).and_then(|ns| if !ns.is_empty() && ns.len() <= MOVE_MAX && ns.iter().all(is_id) { Ok(v.clone()) } else { Err(Bad) })
        }
        // 넣을 조각 번호(1부터). 고르지 않은 넣기는 없다. 있는 번호인지는 API 가 본다
        "pieces" => {
            list(v).and_then(|ns| if !ns.is_empty() && ns.len() <= PIECES_MAX && ns.iter().all(is_id) { Ok(v.clone()) } else { Err(Bad) })
        }
        _ => return None,
    })
}

/// 줄거리 제안은 줄거리 칸의 길이까지다.
pub(super) fn propose_fits(c: &Changes) -> Result<(), Refused> {
    let long = matches!(c.get("text"), Some(Value::Str(t)) if chars(t) > SUMMARY_MAX);
    if long && c.get("field").is_some_and(|f| is(f, "synopsis")) { Err(Refused::bad("text")) } else { Ok(()) }
}

/// 원고 화면의 쓰기(ms-set, ms-move, ms-propose)는 틀 「원고 글」의 노트만 받는다.
/// ms-set 의 틀 칸은 props 로 옮긴다. PUT /item 의 props 는 갈아 끼우므로 읽은 props 에 바뀐 칸만 얹어 통째로 보낸다(for_work_kind 와 같다).
/// 읽은 판과 보낸 판이 다르면 서버가 version_conflict 로 막으므로 남의 칸을 덮지 않는다. 빈 값은 그 칸을 지운다.
pub fn for_ms(mut e: Edit, item: &Value, _types: &Value) -> E<Edit> {
    if !is(get(item, "type")?, MS_TYPE) {
        return Err(Refused::new("not_a_note").into());
    }
    let mut props = match get(item, "props")? {
        Value::Dict(m) => m.clone(),
        _ => IndexMap::new(),
    };
    let mut touched = false;
    for k in MS_PROPS {
        let Some(v) = e.changes.shift_remove(k) else { continue };
        touched = true;
        match v {
            Value::Str(t) if t.is_empty() => drop(props.shift_remove(k)),
            Value::Str(t) if MS_NUMBERS.contains(&k) => drop(props.insert(k.to_owned(), Value::Int(py::normal_int(&t)))),
            v => drop(props.insert(k.to_owned(), v)),
        }
    }
    if touched {
        e.changes.insert("props".to_owned(), Value::Dict(props));
    }
    Ok(e)
}

/// 원고의 하루 목표(072). 틀 「원고」의 칸 `daily_target`(공백 포함 글자 수)이라 `props` 로 옮긴다. 빈 글자나 0 이면 칸을 지운다.
pub fn for_goal(mut e: Edit, item: &Value, _types: &Value) -> E<Edit> {
    if !is(get(item, "type")?, MS_BOOK) {
        return Err(Refused::new("not_a_project").into());
    }
    let mut props = match get(item, "props")? {
        Value::Dict(m) => m.clone(),
        _ => IndexMap::new(),
    };
    match e.changes.shift_remove("daily_target") {
        Some(Value::Str(t)) if t.bytes().any(|b| b != b'0') => {
            drop(props.insert("daily_target".to_owned(), Value::Int(py::normal_int(&t))))
        }
        _ => drop(props.shift_remove("daily_target")),
    }
    e.changes.insert("props".to_owned(), Value::Dict(props));
    Ok(e)
}

/// 카드의 「새 글」. 그릇 맨 뒤에 만든다. 역할이 없으면 API 가 장면으로 둔다.
/// 회차 번호(`episode_no`)는 틀 칸이라 `props` 로 옮긴다. 빈 글자면 보내지 않는다.
pub(super) fn ms_add(e: &Edit, owner: &str) -> R<Api> {
    let start = vec![("actor", Value::str(owner)), ("source_key", source(e)), ("said_by", Value::str("user"))];
    let mut changes = e.changes.clone();
    if let Some(Value::Str(n)) = changes.shift_remove("episode_no")
        && !n.is_empty()
    {
        changes.insert("props".to_owned(), Value::dict([("episode_no", Value::Int(py::normal_int(&n)))]));
    }
    Ok(("POST", "/ms/add", merged(start, &changes)))
}

/// 카드 끌기와 그릇 바꾸기. before 가 없으면 그 그릇의 맨 뒤다.
/// 글 하나는 `id`, 여러 개는 `ids`(목록 보기)다. 여러 개는 API 가 한 번에 옮기고 하나라도 안 되면 모두 그대로 둔다.
pub(super) fn ms_move(e: &Edit, owner: &str) -> R<Api> {
    let mut start = vec![("actor", Value::str(owner))];
    if !matches!(e.id, Value::Null) {
        start.push(("id", e.id.clone()));
    }
    Ok(("POST", "/ms/move", merged(start, &e.changes)))
}

/// 자료 서랍의 「잇기」. 글 → 시트, 원고 → 자료집. 종류는 화면이 시트의 역할을 보고 고른다. 끊기는 `unlink` 다.
pub(super) fn ms_link(e: &Edit, owner: &str) -> R<Api> {
    link_body(e, owner, &str_of(entry(&e.changes, "kind")?))
}

/// AI 칸의 「제안으로 올리기」. 본문은 그대로이고 제안 행만 생긴다.
pub(super) fn ms_propose(e: &Edit, owner: &str) -> R<Api> {
    let start = vec![("actor", Value::str(owner)), ("id", e.id.clone()), ("expected_version", e.version.clone())];
    Ok(("POST", "/ms/proposal", merged(start, &e.changes)))
}

/// 비교 화면의 「넣기」. 제안이 본문에 들어가는 길은 이것뿐이다. API 가 스냅샷을 먼저 남기고 고른 조각만 넣는다.
/// 화면이 보여 준 판을 같이 보내, 제안이 읽은 판과 다르면 아무것도 넣지 않는다.
pub(super) fn ms_accept(e: &Edit, owner: &str) -> R<Api> {
    let body = vec![
        ("actor", Value::str(owner)),
        ("id", entry(&e.changes, "proposal")?.clone()),
        ("expected_version", e.version.clone()),
        ("pieces", entry(&e.changes, "pieces")?.clone()),
    ];
    Ok(("POST", "/ms/proposal/accept", merged(body, &Changes::new())))
}

/// 비교 화면의 「거절」. 본문은 그대로이고 제안만 닫힌다.
pub(super) fn ms_reject(e: &Edit, owner: &str) -> R<Api> {
    let body = vec![("actor", Value::str(owner)), ("id", entry(&e.changes, "proposal")?.clone())];
    Ok(("POST", "/ms/proposal/reject", merged(body, &Changes::new())))
}

/// 지적의 「고침」「넘김」「다시 열기」. `finding` 이 지적, `mark` 가 새 상태다. 본문은 보지도 바꾸지도 않는다.
pub(super) fn ms_finding(e: &Edit, owner: &str) -> R<Api> {
    let body =
        vec![("actor", Value::str(owner)), ("id", entry(&e.changes, "finding")?.clone()), ("status", entry(&e.changes, "mark")?.clone())];
    Ok(("POST", "/ms/finding/set", merged(body, &Changes::new())))
}

/// 스냅샷 칸의 「지금 글 저장」. 본문은 그대로이고 스냅샷만 생긴다. 이름(`note`)은 없어도 된다.
pub(super) fn ms_snap(e: &Edit, owner: &str) -> R<Api> {
    let mut body = vec![("actor", Value::str(owner)), ("id", e.id.clone())];
    if let Some(name) = e.changes.get("note") {
        body.push(("label", name.clone()));
    }
    Ok(("POST", "/ms/snapshot", merged(body, &Changes::new())))
}

/// 스냅샷 이름 바꾸기. `snapshot` 이 스냅샷, `note` 가 새 이름이다(비우면 이름 없는 스냅샷). 본문과 글은 그대로다.
pub(super) fn ms_snap_name(e: &Edit, owner: &str) -> R<Api> {
    let body = vec![
        ("actor", Value::str(owner)),
        ("id", entry(&e.changes, "snapshot")?.clone()),
        ("label", e.changes.get("note").cloned().unwrap_or_else(|| Value::str(""))),
    ];
    Ok(("POST", "/ms/snapshot/rename", merged(body, &Changes::new())))
}

/// 목록 보기의 「바꾸기」. id 는 원고다. API 가 글마다 스냅샷을 먼저 남기고 본문의 그 말을 모두 바꾼다.
/// 화면이 본 버전과 다른 글은 API 가 건너뛰고 답의 `skipped` 에 싣는다.
pub(super) fn ms_replace(e: &Edit, owner: &str) -> R<Api> {
    Ok(("POST", "/ms/replace", merged(vec![("actor", Value::str(owner)), ("id", e.id.clone())], &e.changes)))
}

/// 「방금 바꾼 것 되돌리기」. rows 는 바꾸기의 답에서 온 스냅샷과 바꾼 뒤 버전이다. 그 사이 고친 글은 API 가 건너뛴다.
pub(super) fn ms_unreplace(e: &Edit, owner: &str) -> R<Api> {
    Ok(("POST", "/ms/replace/undo", merged(vec![("actor", Value::str(owner)), ("id", e.id.clone())], &e.changes)))
}

/// 스냅샷 비교의 「되돌리기」. API 가 지금 글을 스냅샷으로 먼저 남기고 본문을 그 스냅샷의 것으로 바꾼다.
/// 화면이 보여 준 버전과 다르면 아무것도 바꾸지 않는다.
pub(super) fn ms_restore(e: &Edit, owner: &str) -> R<Api> {
    let body = vec![("actor", Value::str(owner)), ("id", entry(&e.changes, "snapshot")?.clone()), ("expected_version", e.version.clone())];
    Ok(("POST", "/ms/snapshot/restore", merged(body, &Changes::new())))
}

/// 원고와 그 안의 글 지우기. apply 가 없으면 미리 보기다.
pub(super) fn purge_book(e: &Edit, owner: &str) -> R<Api> {
    let c = &e.changes;
    let mut out = vec![("actor", Value::str(owner)), ("id", e.id.clone()), ("reason", entry(c, "reason")?.clone())];
    if let Some(n) = c.get("inside") {
        out.push(("inside", n.clone()));
    }
    out.push(("apply", c.get("apply").cloned().unwrap_or(Value::Bool(false))));
    Ok(("POST", "/ms/purge", merged(out, &Changes::new())))
}

/// 휴지통 비우기(원고·자료집)와 아래에 글이 있는 휴지통 글 지우기. apply 가 없으면 미리 보기다.
pub(super) fn purge_trash(e: &Edit, owner: &str) -> R<Api> {
    let c = &e.changes;
    let mut out = vec![("actor", Value::str(owner)), ("id", e.id.clone()), ("reason", entry(c, "reason")?.clone())];
    if let Some(n) = c.get("inside") {
        out.push(("inside", n.clone()));
    }
    out.push(("apply", c.get("apply").cloned().unwrap_or(Value::Bool(false))));
    Ok(("POST", "/ms/purge-trash", merged(out, &Changes::new())))
}

// 원고 동작의 답.

pub(super) fn ms_add_answer(out: &Value) -> R<Value> {
    Ok(with_replayed(at(out, "item")?.clone(), truthy(at(out, "replayed")?)))
}

pub(super) fn proposal_answer(out: &Value) -> R<Value> {
    Ok(Value::dict([("proposal", out.clone())]))
}

/// 넣은 뒤의 글과, 닫힌 제안과, 넣기 전 글을 담은 스냅샷.
pub(super) fn accept_answer(out: &Value) -> R<Value> {
    Ok(Value::dict([
        ("item", at(out, "item")?.clone()),
        ("proposal", at(out, "proposal")?.clone()),
        ("snapshot", at(out, "snapshot")?.clone()),
    ]))
}

pub(super) fn finding_answer(out: &Value) -> R<Value> {
    Ok(Value::dict([("finding", out.clone())]))
}

pub(super) fn snap_answer(out: &Value) -> R<Value> {
    Ok(Value::dict([("snapshot", out.clone())]))
}

/// 되돌린 뒤의 글과, 되돌리기 전 글을 담은 스냅샷(본문이 이미 같았으면 null).
pub(super) fn restore_answer(out: &Value) -> R<Value> {
    Ok(Value::dict([("item", at(out, "item")?.clone()), ("snapshot", get(out, "snapshot")?.clone())]))
}

pub(super) static OPS: &[Op] = &[
    // 원고 고르기(/write)의 「보관한 원고」 줄의 「완전 삭제」와 원고 화면 차례의 「원고 삭제」. apply 가 없으면 미리 보기다
    Op {
        name: "ms-purge",
        needs: &["id"],
        may: &["inside", "apply"],
        fixed: &[("reason", Lit::S(WIPE_REASON))],
        call: purge_book,
        answer: purge_answer,
        kinds: &["project"],
        ..BASE
    },
    // 원고 화면 차례의 「휴지통 비우기」와 아래에 글이 있는 휴지통 글의 「완전 삭제」. apply 가 없으면 미리 보기다
    Op {
        name: "ms-empty",
        needs: &["id"],
        may: &["inside", "apply"],
        fixed: &[("reason", Lit::S(WIPE_REASON))],
        call: purge_trash,
        answer: purge_answer,
        kinds: &["project", "note"],
        ..BASE
    },
    // 원고 화면(/write). 장면의 제목·본문·틀 칸 고치기, 카드의 새 글, 카드 끌기·그릇 바꾸기, AI 칸의 제안 올리기
    Op {
        name: "ms-set",
        needs: &["id", "version"],
        may: &[
            "title",
            "body",
            "tag_list",
            "synopsis",
            "label",
            "scene_status",
            "include",
            "notes",
            "target_words",
            "pov",
            "place",
            "story_date",
            "episode_no",
            "target_chars",
            "published_at",
        ],
        kinds: &["note"],
        prep: Some(for_ms),
        ..BASE
    },
    Op {
        name: "ms-add",
        needs: &["request_id", "parent", "title"],
        may: &["role", "synopsis", "episode_no"],
        call: ms_add,
        answer: ms_add_answer,
        ..BASE
    },
    Op { name: "ms-link", needs: &["from", "to", "kind"], call: ms_link, answer: link_answer, ..BASE },
    Op {
        name: "ms-move",
        needs: &["parent"],
        may: &["id", "ids", "before"],
        call: ms_move,
        answer: purge_answer,
        kinds: &["note"],
        prep: Some(for_ms),
        ..BASE
    },
    Op {
        name: "ms-propose",
        needs: &["id", "version", "text"],
        may: &["field", "note"],
        call: ms_propose,
        answer: proposal_answer,
        fits: Some(propose_fits),
        kinds: &["note"],
        prep: Some(for_ms),
        ..BASE
    },
    // 비교 화면. id 는 장면, proposal 은 제안이다
    Op {
        name: "ms-accept",
        needs: &["id", "version", "proposal", "pieces"],
        call: ms_accept,
        answer: accept_answer,
        kinds: &["note"],
        prep: Some(for_ms),
        ..BASE
    },
    Op {
        name: "ms-reject",
        needs: &["id", "proposal"],
        call: ms_reject,
        answer: proposal_answer,
        kinds: &["note"],
        prep: Some(for_ms),
        ..BASE
    },
    // 스냅샷 칸. id 는 글, snapshot 은 되돌릴 스냅샷이다. fixed 는 이름 없이 저장할 때도 바꿀 것이 있게 한다
    Op {
        name: "ms-snap",
        needs: &["id"],
        may: &["note", "request_id"],
        fixed: &[("snap", Lit::True)],
        call: ms_snap,
        answer: snap_answer,
        kinds: &["note"],
        prep: Some(for_ms),
        once: true,
        ..BASE
    },
    Op {
        name: "ms-snap-name",
        needs: &["id", "snapshot"],
        may: &["note"],
        call: ms_snap_name,
        answer: snap_answer,
        kinds: &["note"],
        prep: Some(for_ms),
        ..BASE
    },
    // 목록 보기의 찾아 바꾸기. id 는 원고(자료집)다
    Op {
        name: "ms-replace",
        needs: &["id", "find", "with", "rows"],
        may: &["case"],
        call: ms_replace,
        answer: purge_answer,
        kinds: &["project"],
        ..BASE
    },
    Op { name: "ms-unreplace", needs: &["id", "rows"], call: ms_unreplace, answer: purge_answer, kinds: &["project"], ..BASE },
    // AI 칸의 지적. id 는 글, finding 은 지적이다
    Op {
        name: "ms-finding",
        needs: &["id", "finding", "mark"],
        call: ms_finding,
        answer: finding_answer,
        kinds: &["note"],
        prep: Some(for_ms),
        ..BASE
    },
    // 원고의 하루 목표. id 는 원고다
    Op { name: "ms-goal", needs: &["id", "version", "daily_target"], kinds: &["project"], prep: Some(for_goal), ..BASE },
    Op {
        name: "ms-restore",
        needs: &["id", "version", "snapshot"],
        call: ms_restore,
        answer: restore_answer,
        kinds: &["note"],
        prep: Some(for_ms),
        ..BASE
    },
];

#[cfg(test)]
mod frames_tests {
    use super::*;

    fn pnew(kind: Option<&str>) -> Edit {
        let mut changes = Changes::new();
        changes.insert("pname".to_owned(), Value::str("첫 원고"));
        if let Some(k) = kind {
            changes.insert("type".to_owned(), Value::str(k));
        }
        Edit { op: "pnew".to_owned(), id: Value::Null, version: Value::Null, changes, request_id: Value::Null }
    }

    #[test]
    fn frames_come_first_only_when_missing() {
        let none = || Ok(json::loads("[]").unwrap());
        let both = || Ok(json::loads(r#"[{"name": "원고"}, {"name": "자료집"}]"#).unwrap());
        let got = ms_frames_first(&pnew(Some(MS_BOOK)), &none, "user").unwrap();
        assert_eq!(
            got.map(|(m, p, b)| (m, p, json::dumps(&b, false, false))),
            Some(("POST", "/ms/init", r#"{"actor": "user"}"#.to_owned()))
        );
        assert!(ms_frames_first(&pnew(Some(MS_SHELF)), &none, "user").unwrap().is_some());
        assert!(ms_frames_first(&pnew(Some(MS_BOOK)), &both, "user").unwrap().is_none(), "틀이 있으면 쓰지 않는다");
        // 보통 프로젝트와 다른 틀은 /types 를 읽지도 않는다
        let never = || -> R<Value> { panic!("읽으면 안 된다") };
        assert!(ms_frames_first(&pnew(None), &never, "user").unwrap().is_none());
        assert!(ms_frames_first(&pnew(Some("루틴")), &never, "user").unwrap().is_none());
    }
}
