//! 루틴 화면 시험의 가짜 API: 루틴 목록(`GET /routines`, 오늘 하루 칸), 루틴 쓰기(`POST /routine`, API 처럼 판을 견주고 올린다),
//! 그날 노트의 칸(`POST /daily`, 틀 루틴). 루틴은 지어낸 것이다. 읽기는 주인과 봇 토큰 모두 받고, 쓰기는 주인 토큰과 주인 이름표만 받는다.

use std::sync::{Arc, Mutex};

use engram_testkit::fake::{Fake, Reply};
use serde_json::{Value, json};

use super::{BOT_TOKEN, Calls, OWNER_TOKEN, Seen};

pub const TODAY: &str = "2026-12-29";
/// 매일(오늘 했음), 주말만(오늘은 쉬는 날), 쉬는 중, 끝난 루틴.
pub const WATER: &str = "물 마시기";
pub const WALK: &str = "산책";
pub const PIANO: &str = "피아노";
pub const OLD: &str = "옛 루틴";

/// 루틴 한 줄: (키, 이름, 요일, 상태, 시작한 날, 쉬기 전 요일).
type Row = (String, String, Vec<i64>, String, String, Vec<i64>);

struct Store {
    version: i64,
    rows: Vec<Row>,
    checked: Vec<String>,
}

fn start() -> Store {
    let row = |k: &str, l: &str, d: &[i64], st: &str, since: &str| {
        (k.to_owned(), l.to_owned(), d.to_vec(), st.to_owned(), since.to_owned(), d.to_vec())
    };
    let mut rows = vec![
        row("r1", WATER, &[1, 2, 3, 4, 5, 6, 7], "active", "2026-12-01"),
        row("r2", WALK, &[6, 7], "active", "2026-12-01"),
        row("r3", PIANO, &[], "paused", "2026-12-20"),
        row("r4", OLD, &[], "ended", "2026-12-10"),
    ];
    rows[2].5 = vec![2, 4];
    Store { version: 4, rows, checked: vec!["r1".to_owned()] }
}

fn refuse(status: u16, error: &str) -> Reply {
    Reply::json(status, &json!({ "error": error }))
}

fn listing(st: &Store) -> Value {
    let rows: Vec<Value> = st
        .rows
        .iter()
        .map(|(k, l, d, state, since, _)| {
            // 오늘(2026-12-29)은 화요일(2)이다
            let cell = if st.checked.contains(k) {
                "done"
            } else if state != "active" {
                "none"
            } else if d.contains(&2) {
                "due"
            } else {
                "free"
            };
            json!({"key": k, "label": l, "days": d, "state": state, "since": since, "cells": [cell]})
        })
        .collect();
    json!({"today": TODAY, "from": TODAY, "to": TODAY, "version": st.version, "routines": rows})
}

fn routine(st: &mut Store, b: &Value) -> Reply {
    if !b["expected_version"].is_null() && b["expected_version"] != json!(st.version) {
        return refuse(409, "version_conflict");
    }
    let op = b["op"].as_str().unwrap_or("");
    let taken = |st: &Store, name: &str, skip: &str| st.rows.iter().any(|r| r.1 == name && r.3 != "ended" && r.0 != skip);
    match op {
        "add" => {
            let name = b["name"].as_str().unwrap_or("").to_owned();
            if taken(st, &name, "") {
                return refuse(409, "routine_exists");
            }
            let days: Vec<i64> = b["days"].as_array().unwrap().iter().filter_map(Value::as_i64).collect();
            let key = format!("r{}", st.rows.len() + 1);
            st.rows.push((key, name, days.clone(), "active".to_owned(), TODAY.to_owned(), days));
        }
        "set" | "pause" | "resume" | "remove" => {
            let key = b["key"].as_str().unwrap_or("").to_owned();
            let Some(i) = st.rows.iter().position(|r| r.0 == key && r.3 != "ended") else { return refuse(409, "unknown_routine") };
            if let Some(n) = b["new_name"].as_str() {
                if taken(st, n, &key) {
                    return refuse(409, "routine_exists");
                }
                st.rows[i].1 = n.to_owned();
            }
            let r = &mut st.rows[i];
            match op {
                "set" => {
                    if let Some(d) = b["days"].as_array() {
                        r.2 = d.iter().filter_map(Value::as_i64).collect();
                        r.5 = r.2.clone();
                        r.3 = "active".to_owned();
                    }
                }
                "pause" => {
                    r.3 = "paused".to_owned();
                    r.2 = Vec::new();
                }
                "resume" => {
                    r.3 = "active".to_owned();
                    r.2 = r.5.clone();
                }
                _ => r.3 = "ended".to_owned(),
            }
        }
        _ => return refuse(400, "bad_request"),
    }
    st.version += 1;
    Reply::json(200, &json!({"version": st.version, "noop": false}))
}

fn daily(st: &mut Store, b: &Value) -> Reply {
    if b["type"] != "루틴" || !b["source_key"].as_str().unwrap_or("").starts_with("web:") || b["text"].as_str().unwrap_or("").is_empty() {
        return refuse(400, "bad_request");
    }
    let Some(set) = b["set"].as_object() else { return refuse(400, "bad_request") };
    for (k, v) in set {
        if !st.rows.iter().any(|r| &r.0 == k) {
            return refuse(422, "invalid_props");
        }
        st.checked.retain(|c| c != k);
        if v == "했음" {
            st.checked.push(k.clone());
        }
    }
    Reply::json(200, &json!({"item": {"id": 900, "status": "active", "version": 1}}))
}

/// 루틴 가짜 API. 돌려주는 것: 서버, 읽은 경로와 토큰, 받은 쓰기.
pub fn routines_api() -> (Fake, Seen, Calls) {
    let seen: Seen = Arc::new(Mutex::new(Vec::new()));
    let calls: Calls = Arc::new(Mutex::new(Vec::new()));
    let store = Arc::new(Mutex::new(start()));
    let (log, record) = (seen.clone(), calls.clone());
    let fake = Fake::start(move |r| {
        let auth = r.header("Authorization").map(str::to_owned);
        log.lock().unwrap().push((r.path.clone(), auth.clone()));
        let owner = auth.as_deref() == Some(&format!("Bearer {OWNER_TOKEN}")[..]);
        let bot = auth.as_deref() == Some(&format!("Bearer {BOT_TOKEN}")[..]);
        if !owner && !bot {
            return Some(refuse(401, "bad_token"));
        }
        let path = r.path.split('?').next().unwrap_or("");
        let mut st = store.lock().unwrap();
        if r.method != "GET" {
            if !owner {
                return Some(refuse(403, "token_scope"));
            }
            let body = r.json();
            record.lock().unwrap().push((r.method.clone(), r.path.clone(), auth.clone(), body.clone()));
            if body["actor"] != "user" {
                return Some(refuse(403, "actor_mismatch"));
            }
            return Some(match path {
                "/routine" => routine(&mut st, &body),
                "/daily" => daily(&mut st, &body),
                _ => refuse(404, "no_route"),
            });
        }
        match path {
            "/routines" => Some(Reply::json(200, &listing(&st))),
            _ => Some(refuse(404, "no_route")),
        }
    });
    (fake, seen, calls)
}
