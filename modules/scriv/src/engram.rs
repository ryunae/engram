//! Engram 쪽. 원고를 읽고 쓰는 일은 모두 코어 HTTP API 로 한다(모듈은 코어 표에 직접 쓰지 않는다).
//!
//! 가져오기: `/ms/check` 로 미리 보고, `/ms/init` → `PUT /type` → `/project` → 글마다 `/ms/add` → `/link` → `/ms/spots`.
//! 글마다 `source_key` 가 패키지 안 id 라서, 중간에 멈춘 적용을 같은 이름표로 다시 돌리면 만든 글은 그대로 두고 이어 간다.
//! 내보내기: `/item`, `/types`, `/ms/children` 을 읽어 포함된 글만 바인더 차례로 모은다.

use std::time::Duration;

use engram_cli::{Status, Stop, http};
use engram_core::json::dumps;
use serde_json::{Map, Value, json};

use crate::pack::{Item, Kind, Project, Target};
use crate::plan::{BUILT_IN, Entry, Plan};

pub const FRAME: &str = "원고 글";
const PROJECT_FRAME: &str = "원고";

#[derive(Debug)]
pub enum Fail {
    /// API 가 거절했거나 닿지 않았다. 무엇을 하다가였는지와 함께.
    Api(String, Status, Value),
    Say(String),
}

pub struct Api {
    pub url: String,
    pub wait: Duration,
}

impl Api {
    fn call(&self, method: &str, path: &str, body: Option<&Value>, doing: &str) -> Result<Value, Fail> {
        let raw = body.map(|b| b.to_string().into_bytes());
        let back = |v: &engram_core::json::Value| serde_json::from_str(&dumps(v, false, false)).unwrap_or(Value::Null);
        match http::call(&self.url, method, path, raw.as_deref(), self.wait) {
            Ok(v) => Ok(back(&v)),
            Err(Stop::Api(status, v)) => Err(Fail::Api(doing.to_owned(), status, back(&v))),
            Err(Stop::Input(e) | Stop::Say(e) | Stop::Crash(e)) => Err(Fail::Say(e)),
        }
    }

    fn get(&self, path: &str, doing: &str) -> Result<Value, Fail> {
        self.call("GET", path, None, doing)
    }

    fn post(&self, path: &str, body: &Value, doing: &str) -> Result<Value, Fail> {
        self.call("POST", path, Some(body), doing)
    }
}

fn id_of(v: &Value, doing: &str) -> Result<i64, Fail> {
    v["id"].as_i64().ok_or_else(|| Fail::Say(format!("{doing}: 답에 id 가 없어요")))
}

/// 쓰기 문이 이 값을 받는가. 받지 않으면 걸린 규칙.
fn refused(api: &Api, body: &Value) -> Result<Option<String>, Fail> {
    match api.post("/ms/check", body, "쓰기 문 미리 보기") {
        Ok(_) => Ok(None),
        Err(Fail::Api(_, Status::Code(422), b)) => Ok(Some(b["rule"].as_str().unwrap_or("secret").to_owned())),
        Err(e) => Err(e),
    }
}

/// 비밀값으로 보여 API 가 422 로 거절할 칸을 적용 전에 찾아 `withheld` 에 적는다. 아무것도 남기지 않는다.
/// 그런 칸은 적용할 때 비워 두고 나머지는 넣는다. 원고 이름이나 틀에 올릴 이름이 걸리면 적용 자체를 막는다.
pub fn check(api: &Api, plan: &mut Plan) -> Result<(), Fail> {
    let names = json!({"title": plan.title, "labels": plan.labels.iter().map(|l| &l.0).collect::<Vec<_>>(),
                       "statuses": plan.statuses, "fields": plan.fields});
    if let Some(rule) = refused(api, &names)? {
        plan.blockers.push(format!("원고 이름이나 라벨·상태·칸 이름이 비밀값으로 보여요({rule}). 이름은 비워 둘 수 없어 가져오지 못해요"));
    }
    for e in &mut plan.entries {
        let whole = json!({"title": e.title, "body": e.body, "tags": e.tags, "props": e.props});
        if refused(api, &whole)?.is_none() {
            continue;
        }
        let mut parts = vec![("title".to_owned(), json!(e.title)), ("body".to_owned(), json!(e.body)), ("tags".to_owned(), json!(e.tags))];
        parts.extend(e.props.iter().map(|(k, v)| (k.clone(), json!({k: v}))));
        for (name, value) in parts {
            if let Some(rule) = refused(api, &json!({"v": value}))? {
                e.withheld.push((name, rule));
            }
        }
    }
    Ok(())
}

/// 틀 「원고 글」의 칸 정의에 이 가져오기가 더할 것. 돌려주는 것은 (새 칸 정의, 더한 것 설명). 더할 것이 없으면 설명이 비어 있다.
/// 라벨 색은 그 칸 정의의 `colors`(이름 → `#rrggbb`)에 둔다. 이미 있는 선택지와 색은 건드리지 않는다.
pub fn frame_plan(current: &[Value], plan: &Plan) -> (Vec<Value>, Vec<String>) {
    let (mut props, mut added) = (current.to_vec(), Vec::new());
    let mut option = |props: &mut Vec<Value>, field: &str, name: &str, what: &str| {
        let Some(def) = props.iter_mut().find(|p| p["name"] == field) else { return };
        let options = def["options"].as_array().cloned().unwrap_or_default();
        if !options.iter().any(|o| o == name) {
            def["options"] = Value::Array(options.into_iter().chain([json!(name)]).collect());
            added.push(format!("{what} {name}"));
        }
    };
    for (label, _) in &plan.labels {
        option(&mut props, "label", label, "라벨");
    }
    for status in &plan.statuses {
        option(&mut props, "scene_status", status, "상태");
    }
    if plan.collection_role {
        option(&mut props, "role", "collection", "역할");
    }
    if let Some(def) = props.iter_mut().find(|p| p["name"] == "label") {
        let mut colors = def["colors"].as_object().cloned().unwrap_or_default();
        for (label, color) in &plan.labels {
            if let Some(c) = color.as_ref().filter(|_| !colors.contains_key(label)) {
                colors.insert(label.clone(), json!(c));
                added.push(format!("라벨 색 {label} {c}"));
            }
        }
        if !colors.is_empty() {
            def["colors"] = Value::Object(colors);
        }
    }
    for field in &plan.fields {
        if !props.iter().any(|p| p["name"] == field.as_str()) {
            props.push(json!({"name": field, "format": "text"}));
            added.push(format!("칸 {field}"));
        }
    }
    (props, added)
}

/// 지금 틀의 (칸 정의, 버전). 틀이 아직 없으면 (빈 목록, 없음).
pub fn frame(api: &Api) -> Result<(Vec<Value>, Option<i64>), Fail> {
    let types = api.get("/types", "틀 읽기")?;
    let found = types.as_array().and_then(|a| a.iter().find(|t| t["name"] == FRAME));
    Ok(found.map_or((Vec::new(), None), |t| (t["props"].as_array().cloned().unwrap_or_default(), t["version"].as_i64())))
}

#[derive(Debug, Default)]
pub struct Applied {
    pub project: i64,
    pub made: usize,
    /// 앞선 적용이 이미 만들어 둔 글.
    pub replayed: usize,
    pub frame: Vec<String>,
}

fn body_of(e: &Entry, actor: &str, source: &str, parent: i64) -> Value {
    let held = |k: &str| e.withheld.iter().any(|(name, _)| name == k);
    let props: Map<String, Value> = e.props.iter().filter(|(k, _)| !held(k)).map(|(k, v)| (k.clone(), v.clone())).collect();
    let mut m = json!({
        "actor": actor, "parent": parent, "said_by": "user", "role": e.role, "props": props, "index": false,
        "title": if held("title") { "가져오지 않은 제목" } else { e.title.as_str() },
        "source_key": format!("scriv:{source}:{}", e.key),
    });
    if !e.body.is_empty() && !held("body") {
        m["body"] = json!(e.body);
    }
    if !e.tags.is_empty() && !held("tags") {
        m["tags"] = json!(e.tags);
    }
    m
}

pub fn apply(api: &Api, actor: &str, plan: &Plan) -> Result<Applied, Fail> {
    if let Some(why) = plan.blockers.first() {
        return Err(Fail::Say(why.clone()));
    }
    api.post("/ms/init", &json!({"actor": actor}), "원고 틀 올리기")?;
    let (current, version) = frame(api)?;
    let (props, added) = frame_plan(&current, plan);
    if !added.is_empty() {
        let put = json!({"actor": actor, "name": FRAME, "kind": "note", "props": props, "expected_version": version});
        api.call("PUT", "/type", Some(&put), "틀에 선택지와 칸 더하기")?;
    }
    let mut out = Applied { frame: added, ..Applied::default() };
    let props: Map<String, Value> = plan.draft_target.map(|t| ("draft_target".to_owned(), json!(t))).into_iter().collect();
    let made = api.post(
        "/project",
        &json!({"actor": actor, "name": plan.title, "subkind": "project", "type": PROJECT_FRAME, "props": props,
                "source_key": format!("scriv:{}", plan.source)}),
        &format!("원고 「{}」 만들기", plan.title),
    )?;
    out.project = id_of(&made["project"], "원고 만들기")?;
    let mut ids: Vec<i64> = Vec::with_capacity(plan.entries.len());
    let project = out.project;
    let at = |ids: &[i64], i: Option<usize>| i.map_or(project, |i| ids[i]);
    for e in &plan.entries {
        let doing = format!("글 「{}」 만들기", e.title);
        let made = api.post("/ms/add", &body_of(e, actor, &plan.source, at(&ids, e.parent)), &doing)?;
        if made["replayed"] == true {
            out.replayed += 1;
        } else {
            out.made += 1;
        }
        ids.push(id_of(&made["item"], &doing)?);
    }
    for &(from, to, kind) in &plan.links {
        api.post("/link", &json!({"actor": actor, "from": ids[from], "to": ids[to], "kind": kind}), "연결 잇기")?;
    }
    let mut holders: Vec<Option<usize>> = plan.spots.iter().map(|s| s.0).collect();
    holders.dedup();
    for holder in holders {
        let spots: Map<String, Value> =
            plan.spots.iter().filter(|s| s.0 == holder).map(|s| (ids[s.1].to_string(), json!([s.2, s.3]))).collect();
        api.post("/ms/spots", &json!({"actor": actor, "id": at(&ids, holder), "spots": spots}), "자유 배치 자리 두기")?;
    }
    Ok(out)
}

/// 본문 전체. `/item` 은 긴 본문을 쪽으로 나눠 준다.
fn item(api: &Api, id: i64) -> Result<Value, Fail> {
    let doing = format!("글 #{id} 읽기");
    let mut it = api.get(&format!("/item?id={id}"), &doing)?;
    let mut body = it["body"].as_str().unwrap_or_default().to_owned();
    for part in 2..=it["body_parts"].as_i64().unwrap_or(1) {
        body.push_str(api.get(&format!("/item?id={id}&part={part}"), &doing)?["body"].as_str().unwrap_or_default());
    }
    it["body"] = json!(body);
    Ok(it)
}

/// 패키지 안에서 쓸 id. 항목 id 에서 늘 같은 값이 나온다.
fn uuid(id: i64) -> String {
    format!("E0000000-0000-4000-8000-{id:012X}")
}

struct Puller<'a> {
    api: &'a Api,
    /// 제외했거나 취소해서 내보내지 않은 글(그 아래는 세지 않는다).
    left_out: usize,
    texts: usize,
}

impl Puller<'_> {
    /// 그릇 바로 아래의 포함된 글, 바인더 차례대로.
    fn under(&mut self, parent: i64) -> Result<Vec<Item>, Fail> {
        let rows = self.api.get(&format!("/ms/children?id={parent}"), &format!("그릇 #{parent} 아래 읽기"))?;
        let mut out = Vec::new();
        for row in rows["items"].as_array().cloned().unwrap_or_default() {
            if row["include"] == "제외" || row["status"] == "cancelled" {
                self.left_out += 1;
                continue;
            }
            let id = id_of(&row, "아래 글 읽기")?;
            let it = item(self.api, id)?;
            let props = it["props"].as_object().cloned().unwrap_or_default();
            let text = |k: &str| props.get(k).and_then(Value::as_str).unwrap_or_default().to_owned();
            // 시점·장소·이야기 날짜는 스크리브너에 제 칸이 없어 사용자 칸으로 싣는다
            let mut custom: Vec<(String, String)> = [("pov", "시점"), ("place", "장소"), ("story_date", "이야기 날짜")]
                .iter()
                .filter(|(k, _)| props.contains_key(*k))
                .map(|(k, title)| ((*title).to_owned(), text(k)))
                .collect();
            custom
                .extend(props.iter().filter(|(k, v)| !BUILT_IN.contains(&k.as_str()) && v.is_string()).map(|(k, _)| (k.clone(), text(k))));
            let children = if row["kids"].as_i64().unwrap_or(0) > 0 { self.under(id)? } else { Vec::new() };
            let role = text("role");
            self.texts += 1;
            out.push(Item {
                id: uuid(id),
                kind: if role == "chapter" || role == "folder" { Kind::Folder } else { Kind::Text },
                title: it["title"].as_str().unwrap_or_default().to_owned(),
                synopsis: text("synopsis"),
                notes: text("notes"),
                body: it["body"].as_str().unwrap_or_default().to_owned(),
                label: props.get("label").and_then(Value::as_str).map(str::to_owned),
                status: props.get("scene_status").and_then(Value::as_str).map(str::to_owned),
                keywords: it["tags"]
                    .as_array()
                    .map(|t| t.iter().filter_map(Value::as_str).map(str::to_owned).collect())
                    .unwrap_or_default(),
                custom,
                include: Some(true),
                target: props.get("target_words").and_then(Value::as_u64).map(|n| Target { n, words: true }),
                children,
                ..Item::default()
            });
        }
        Ok(out)
    }
}

#[derive(Debug)]
pub struct Pulled {
    pub project: Project,
    pub texts: usize,
    pub left_out: usize,
}

/// 원고 하나의 포함된 글을 바인더 차례로 읽는다. 제외한 글과 취소한 글, 그 아래는 싣지 않는다(글자 수 세기와 같은 규칙).
/// 포함된 뿌리 그릇이 하나면 그것이 초고 그릇이 되고, 여럿이면 원고 이름의 초고 그릇이 그것들을 담는다.
pub fn pull(api: &Api, project: i64) -> Result<Pulled, Fail> {
    let head = api.get(&format!("/item?id={project}"), &format!("원고 #{project} 읽기"))?;
    if head["kind"] != "project" || head["type"] != PROJECT_FRAME {
        return Err(Fail::Say(format!("#{project} 는 틀 「{PROJECT_FRAME}」의 프로젝트가 아니에요. 원고 id 를 주세요")));
    }
    let name = head["title"].as_str().unwrap_or_default().to_owned();
    let (frame, _) = frame(api)?;
    let colors = frame.iter().find(|p| p["name"] == "label").and_then(|p| p["colors"].as_object().cloned()).unwrap_or_default();
    let mut puller = Puller { api, left_out: 0, texts: 0 };
    let mut tops = puller.under(project)?;
    let draft = if tops.len() == 1 && tops[0].kind == Kind::Folder {
        Item { kind: Kind::Draft, ..tops.remove(0) }
    } else {
        Item { id: uuid(project), kind: Kind::Draft, title: name.clone(), children: tops, ..Item::default() }
    };
    let side = |n: i64, kind: Kind, title: &str| Item {
        id: format!("E0000000-0000-4000-9000-{n:012X}"),
        kind,
        title: title.to_owned(),
        ..Item::default()
    };
    Ok(Pulled {
        project: Project {
            id: uuid(project),
            name,
            format: 3,
            colors: colors.into_iter().filter_map(|(k, v)| Some((k, v.as_str()?.to_owned()))).collect(),
            draft_target: head["props"]["draft_target"].as_u64().map(|n| Target { n, words: true }),
            roots: vec![draft, side(1, Kind::Research, "Research"), side(2, Kind::Trash, "Trash")],
            ..Project::default()
        },
        texts: puller.texts,
        left_out: puller.left_out,
    })
}
