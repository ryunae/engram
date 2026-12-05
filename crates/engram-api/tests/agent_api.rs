//! AI 담당(마이그레이션 078, 모듈 `agent`). 자리마다 맡을 AI·모델·effort 를 소유자만 고르고, 모델은 공식 목록에 있는 것만 받는다.

mod common;

use common::{s, start_api, strs};
use engram_testkit::db::{TestDb, base};
use engram_testkit::{Tmp, json};

#[test]
fn owner_assigns_from_the_official_list() {
    let db = TestDb::migrated("agent_api");
    let tmp = Tmp::new("agent_api");
    let actors = strs(&["mybot", "grokbot(원고봇)", "user"]);
    // [agent]: 키 폴더(gemini 키만 둔다)와 단가 하나
    let keys = tmp.join("agent-keys");
    std::fs::create_dir_all(&keys).unwrap();
    std::fs::write(keys.join("gemini"), "g-key\n").unwrap();
    let agent: toml::Table = format!("key_dir = {:?}\n[price]\n\"claude-opus-5-5\" = [4, 20]\n", keys.to_string_lossy()).parse().unwrap();
    let conf =
        common::conf(&tmp, "engram.toml", &[("engram_actors", actors), ("owner_actor", s("user")), ("agent", toml::Value::Table(agent))]);
    let host = base().primary_host().to_owned();
    let api = start_api(&conf, &db.name, &[("ENGRAM_SELF_HOST", host.as_str())], None);

    // 처음에는 자리마다 끔
    let (st, rows) = api.get("/agent/assign");
    assert_eq!(st, 200, "{rows}");
    let seats: Vec<&str> = rows.as_array().unwrap().iter().map(|r| r["module"].as_str().unwrap()).collect();
    assert_eq!(seats, ["manuscript", "report", "work", "notes", "calendar"]);
    assert!(rows.as_array().unwrap().iter().all(|r| r["engine"] == "off" && r["fallback"] == false));

    // 소유자만 바꾼다
    let (st, body) = api.post("/agent/assign", &json!({"actor": "mybot", "module": "report", "engine": "claude"}));
    assert_eq!((st, body["error"].as_str()), (403, Some("not_owner")));
    // 모르는 자리
    let (st, body) = api.post("/agent/assign", &json!({"actor": "user", "module": "nope", "engine": "claude"}));
    assert_eq!((st, body["error"].as_str()), (400, Some("unknown_module")));
    // 목록에 없는 모델
    let (st, body) = api.post("/agent/assign", &json!({"actor": "user", "module": "report", "engine": "claude", "model": "claude-x"}));
    assert_eq!((st, body["error"].as_str()), (400, Some("unknown_model")));

    db.scalar("with x as (insert into agent.models (engine, slug, title, efforts) values ('claude', 'claude-opus-5-5', 'Opus 5.5', array['low','medium','high','max']), ('gemini', 'gemini-3-pro', 'Gemini 3 Pro', array['low','high']) returning 1) select count(*) from x").unwrap();
    let (st, models) = api.get("/agent/models?engine=gemini");
    assert_eq!(st, 200);
    assert_eq!(models.as_array().unwrap().len(), 1);
    assert_eq!(models[0]["slug"], "gemini-3-pro");

    // 고른 모델이 받지 않는 effort
    let (st, body) = api
        .post("/agent/assign", &json!({"actor": "user", "module": "report", "engine": "gemini", "model": "gemini-3-pro", "effort": "max"}));
    assert_eq!((st, body["error"].as_str()), (400, Some("invalid_change")), "{body}");
    // 폴백은 한도가 있어야
    let (st, body) = api.post("/agent/assign", &json!({"actor": "user", "module": "report", "engine": "claude", "fallback": true}));
    assert_eq!((st, body["error"].as_str()), (400, Some("invalid_change")), "{body}");
    // 그록에는 모델·폴백이 없다
    let (st, body) =
        api.post("/agent/assign", &json!({"actor": "user", "module": "manuscript", "engine": "grok", "model": "claude-opus-5-5"}));
    assert_eq!((st, body["error"].as_str()), (400, Some("invalid_change")), "{body}");
    // 설정에 없는 이름표
    let (st, _) =
        api.post("/agent/assign", &json!({"actor": "user", "module": "manuscript", "engine": "grok", "labels": ["grokbot(없는봇)"]}));
    assert_eq!(st, 400);

    let (st, row) = api.post(
        "/agent/assign",
        &json!({"actor": "user", "module": "report", "engine": "claude", "model": "claude-opus-5-5", "effort": "medium", "fallback": true, "month_cap_usd": 5}),
    );
    assert_eq!(st, 200, "{row}");
    assert_eq!(
        (row["engine"].as_str(), row["model"].as_str(), row["effort"].as_str()),
        (Some("claude"), Some("claude-opus-5-5"), Some("medium"))
    );
    assert_eq!((row["fallback"].as_bool(), row["month_cap_usd"].as_i64(), row["updated_by"].as_str()), (Some(true), Some(5), Some("user")));
    let (st, row) =
        api.post("/agent/assign", &json!({"actor": "user", "module": "manuscript", "engine": "grok", "labels": ["grokbot(원고봇)"]}));
    assert_eq!(st, 200, "{row}");
    assert_eq!(row["labels"], json!(["grokbot(원고봇)"]));

    // 「맡기기」: 실행기가 맡을 담당(claude·gemini)이 있어야 받고, 같은 일을 두 번 맡기면 하나다
    let (st, cap) = api.post(
        "/capture",
        &json!({"actor": "mybot", "source_key": "mybot:agent:job1", "said_by": "user", "text": "장면", "items": [{"kind": "note", "title": "장면 하나"}]}),
    );
    assert_eq!(st, 201, "{cap}");
    let scene = cap["items"][0]["id"].as_i64().unwrap();
    let job = |actor: &str, kind: &str, target: i64| {
        api.post("/agent/job", &json!({"actor": actor, "module": "manuscript", "kind": kind, "target": target}))
    };
    let (st, body) = job("user", "check", scene);
    assert_eq!((st, body["error"].as_str()), (409, Some("no_worker")), "박스 봇 자리는 실행기가 맡지 않는다");
    let (st, _) = api.post("/agent/assign", &json!({"actor": "user", "module": "manuscript", "engine": "claude"}));
    assert_eq!(st, 200);
    assert_eq!(job("mybot", "check", scene).1["error"], "not_owner");
    assert_eq!(job("user", "write", scene).0, 400, "원고 자리가 받는 일은 check·polish·continue·synopsis");
    assert_eq!(job("user", "check", 999_999).0, 404);
    let (st, one) = job("user", "check", scene);
    assert_eq!(
        (st, one["state"].as_str(), one["again"].as_bool(), one["asked_by"].as_str()),
        (200, Some("queued"), Some(false), Some("user")),
        "{one}"
    );
    let (_, two) = job("user", "check", scene);
    assert_eq!((two["id"].clone(), two["again"].as_bool()), (one["id"].clone(), Some(true)), "기다리는 일이 있으면 그것을 돌려준다");
    let (st, list) = api.get(&format!("/agent/jobs?module=manuscript&target={scene}"));
    assert_eq!((st, list.as_array().map(Vec::len), list[0]["state"].as_str()), (200, Some(1), Some("queued")), "{list}");
    assert_eq!(api.get("/agent/jobs?target=x").0, 400);
    // 다른 일(다듬기)은 따로 줄이 생긴다
    let (st, pol) = job("user", "polish", scene);
    assert_eq!((st, pol["kind"].as_str(), pol["again"].as_bool()), (200, Some("polish"), Some(false)), "{pol}");
    db.scalar(&format!("with x as (delete from agent.jobs where id = {} returning 1) select count(*) from x", pol["id"])).unwrap();
    // 실행기 쪽: 집으면 running, 닫으면 done. 다시 맡기면 새 일이다
    let took = db.scalar("select agent.job_take(20)").unwrap();
    assert!(took.contains("\"running\"") && took.contains(&format!("\"id\": {}", one["id"])), "{took}");
    assert_eq!(db.scalar("select agent.job_take(20)").unwrap(), "", "기다리는 일이 없으면 null");
    db.scalar(&format!("select agent.job_finish({}, false)", one["id"])).unwrap();
    let (_, list) = api.get(&format!("/agent/jobs?module=manuscript&target={scene}"));
    assert_eq!(list[0]["state"], "failed");
    let (_, three) = job("user", "check", scene);
    assert_eq!(three["again"].as_bool(), Some(false));
    // 멈춘 채 오래 도는 일은 다음에 집을 때 실패로 닫힌다
    db.scalar(&format!("with x as (update agent.jobs set state = 'running', started_at = now() - interval '1 hour' where id = {} returning 1) select count(*) from x", three["id"])).unwrap();
    db.scalar("select agent.job_take(20)").unwrap();
    assert_eq!(db.scalar(&format!("select state from agent.jobs where id = {}", three["id"])).unwrap(), "failed");
    // 통째로 바꾼다: 빠진 칸은 비운다
    let (st, row) = api.post("/agent/assign", &json!({"actor": "user", "module": "report", "engine": "off"}));
    assert_eq!(st, 200);
    assert!(row["model"].is_null() && row["fallback"] == false && row["month_cap_usd"].is_null());

    // 실행 기록
    db.scalar("with x as (insert into agent.runs (module, engine, model, auth, ok, ms, cost_usd) values ('report', 'claude', 'claude-opus-5-5', 'local', true, 1200, null), ('report', 'claude', 'claude-opus-5-5', 'api', false, 300, 0.0123) returning 1) select count(*) from x").unwrap();
    let (st, runs) = api.get("/agent/runs?module=report&limit=1");
    assert_eq!(st, 200);
    assert_eq!(runs.as_array().unwrap().len(), 1);
    assert_eq!(runs[0]["auth"], "api");
    assert_eq!(api.get("/agent/runs?module=nope").0, 400);

    // 이달 API 로 쓴 돈(자리별), 키 파일이 있는 엔진, 단가가 있는 모델. 지난달 것과 로컬 실행은 세지 않는다
    db.scalar("with x as (insert into agent.runs (module, engine, model, auth, ok, ms, cost_usd, at) values ('report', 'claude', 'claude-opus-5-5', 'api', true, 300, 0.5, now() - interval '40 days'), ('report', 'claude', 'claude-opus-5-5', 'api', true, 300, 0.2000, now()) returning 1) select count(*) from x").unwrap();
    let (st, spend) = api.get("/agent/spend");
    assert_eq!(st, 200, "{spend}");
    let month = db.scalar("select to_char(now() at time zone core.tz(), 'YYYY-MM')").unwrap();
    assert_eq!(spend["month"].as_str(), Some(month.as_str()));
    let report = spend["seats"].as_array().unwrap().iter().find(|r| r["module"] == "report").cloned().unwrap();
    assert_eq!((report["usd"].as_f64(), report["runs"].as_i64()), (Some(0.2123), Some(2)), "{spend}");
    assert_eq!(spend["seats"][0]["usd"].as_f64(), Some(0.0), "{spend}");
    assert_eq!(spend["keys"], json!({"claude": false, "gemini": true}));
    assert_eq!(spend["priced"], json!(["claude-opus-5-5"]));

    // 리포트: 실행기가 함수로 남기고, 소유자만 읽음으로 바꾼다
    let (st, rep) = api.get("/agent/reports");
    assert_eq!((st, rep["unread"].as_i64(), rep["items"].as_array().map(Vec::len)), (200, Some(0), Some(0)), "{rep}");
    let put = |day: &str, body: &str| {
        db.scalar(&format!("select agent.report_put('daily', '{day}', '{body}', 'claude', 'claude-opus-5-5', null) ->> 'id'")).unwrap()
    };
    let first = put("2026-11-27", "어제 리포트");
    put("2026-11-28", "오늘 리포트");
    assert_eq!(db.scalar("select agent.report_unread('daily', '2026-11-28')").unwrap(), "1", "앞날만 센다");
    let (st, rep) = api.get("/agent/reports?limit=1");
    assert_eq!((st, rep["unread"].as_i64()), (200, Some(2)));
    assert_eq!((rep["items"][0]["day"].as_str(), rep["items"][0]["body"].as_str()), (Some("2026-11-28"), Some("오늘 리포트")));
    let (st, body) = api.post("/agent/report/read", &json!({"actor": "mybot", "id": first.parse::<i64>().unwrap()}));
    assert_eq!((st, body["error"].as_str()), (403, Some("not_owner")));
    let (st, body) = api.post("/agent/report/read", &json!({"actor": "user", "id": 999_999}));
    assert_eq!((st, body["error"].as_str()), (404, Some("not_found")));
    let (st, body) = api.post("/agent/report/read", &json!({"actor": "user", "id": first.parse::<i64>().unwrap()}));
    assert_eq!((st, body["read_by"].as_str(), body["unread"].as_i64()), (200, Some("user"), Some(1)), "{body}");
    assert_eq!(db.scalar("select agent.report_unread('daily', '2026-11-29')").unwrap(), "1");
    // 같은 날을 다시 만들면 바꿔 쓰고 안 읽음으로 돌린다
    assert_eq!(put("2026-11-27", "다시 만든 리포트"), first);
    assert_eq!(api.get("/agent/reports").1["unread"].as_i64(), Some(2));
    // 새 것을 읽으면 앞의 안 읽은 것도 읽음이다
    let newest = api.get("/agent/reports?limit=1").1["items"][0]["id"].as_i64().unwrap();
    let (st, body) = api.post("/agent/report/read", &json!({"actor": "user", "id": newest}));
    assert_eq!((st, body["unread"].as_i64()), (200, Some(0)), "{body}");
    drop(api);

    // 원고 모듈을 끄면 원고 자리가 빠진다. agent 를 끄면 /agent 가 없다
    let mut modules = toml::Table::new();
    modules.insert("enabled".into(), strs(&["work", "agent"]));
    let conf = common::conf(&tmp, "nos.toml", &[("owner_actor", s("user")), ("modules", toml::Value::Table(modules))]);
    let api = start_api(&conf, &db.name, &[("ENGRAM_SELF_HOST", host.as_str())], None);
    let (_, rows) = api.get("/agent/assign");
    assert!(rows.as_array().unwrap().iter().all(|r| r["module"] != "manuscript"));
    let (st, body) = api.post("/agent/assign", &json!({"actor": "user", "module": "manuscript", "engine": "off"}));
    assert_eq!((st, body["error"].as_str()), (400, Some("unknown_module")));
    drop(api);
    let mut modules = toml::Table::new();
    modules.insert("enabled".into(), strs(&["work"]));
    let conf = common::conf(&tmp, "noagent.toml", &[("modules", toml::Value::Table(modules))]);
    let api = start_api(&conf, &db.name, &[("ENGRAM_SELF_HOST", host.as_str())], None);
    assert_eq!(api.get("/agent/assign").0, 404);
}
