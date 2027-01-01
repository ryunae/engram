//! 캔버스를 Chrome 으로 끌어 본다. 서버는 흉내만 내고(가로채기), 화면이 어떤 요청을 보내는지 본다.
//! 핵심: 화이트보드(설계 #4113). 위 생각 공간, 아래 프로젝트 줄. 사람이 놓은 카드는 그 자리에 남고, 끌기는 다른 줄에 놓을 때만 프로젝트를 옮긴다.
//!
//! 페이지는 Rust 화면이 그린다(`canvas_fixture`). 단계 하나가 확인 하나이고, 단계 사이의 「페이지 오류 없음」 셋도
//! 이름 붙은 확인이다. 한 단계가 깨져도 뒤 단계를 본다.

mod common;

use std::cell::RefCell;
use std::rc::Rc;

use common::pages::canvas_fixture;
use engram_testkit::browser::{Answer, Asserts, Browser, Page, Rect, Req, View};
use engram_testkit::{Checks, Value, json};

/// 가짜 서버의 상태.
struct S {
    board: Value,
    inbox: Vec<Value>,
    logs: Vec<Value>,
    places: Vec<Value>,
    posts: Vec<Value>,
    refuse: Option<&'static str>,
    next: i64,
    next_link: i64,
    freed: Option<Value>,
    dropped: Value,
    /// 문서 요청의 경로(`page.on('request')` 의 `isNavigationRequest`).
    went: Option<String>,
}

type St = Rc<RefCell<S>>;

fn server(fx: &Value, root: &str) -> S {
    S {
        board: fx["boards"][root].clone(),
        inbox: vec![
            json!({"id": 50, "kind": "task", "title": "인박스 할 일", "day": "2026-11-09", "version": 2}),
            json!({"id": 51, "kind": "task", "title": "두 번째 할 일", "day": null, "version": 1}),
        ],
        logs: vec![json!({"id": 60, "kind": "note", "title": "안 붙은 작업일지", "day": "2026-11-02", "version": null})],
        places: vec![
            json!({"id": 70, "name": "지난 강의", "subkind": "project", "stage": "보관"}),
            json!({"id": 10, "name": "시험 스튜디오", "subkind": "project", "stage": "진행중"}),
            json!({"id": 20, "name": "큰 영역", "subkind": "area", "stage": "진행중"}),
        ],
        posts: Vec::new(),
        refuse: None,
        next: 100,
        next_link: 50,
        freed: None,
        dropped: Value::Null,
        went: None,
    }
}

fn arr(v: &mut Value) -> &mut Vec<Value> {
    v.as_array_mut().unwrap()
}

impl S {
    fn home(&self, id: &Value) -> bool {
        *id == self.board["root"]["id"] || self.board["children"].as_array().unwrap().iter().any(|k| k["id"] == *id)
    }

    /// `/edit` 에 온 몸을 받아 `(상태, JSON)`.
    fn apply(&mut self, b: Value) -> (u16, Value) {
        if let Some(e) = self.refuse.take() {
            return (403, json!({"error": e}));
        }
        self.posts.push(b.clone());
        let id = b["id"].clone();
        match b["op"].as_str().unwrap_or("") {
            "set" | "iset" => {
                let i = match self.board["cards"].as_array().unwrap().iter().position(|c| c["id"] == id) {
                    Some(i) => i,
                    None => {
                        let row = self
                            .inbox
                            .iter()
                            .chain(&self.logs)
                            .find(|r| r["id"] == id)
                            .cloned()
                            .unwrap_or_else(|| json!({"id": id, "kind": "task", "title": "찾은 일", "version": 1}));
                        let mut c = row.clone();
                        c["status"] = json!(if row["kind"] == "note" { "active" } else { "todo" });
                        c["tags"] = json!([]);
                        c["project_id"] = Value::Null;
                        c["version"] = if row["version"].as_i64().unwrap_or(0) != 0 { row["version"].clone() } else { json!(5) };
                        arr(&mut self.board["cards"]).push(c);
                        self.inbox.retain(|r| r["id"] != id);
                        self.logs.retain(|r| r["id"] != id);
                        self.board["cards"].as_array().unwrap().len() - 1
                    }
                };
                let c = &mut arr(&mut self.board["cards"])[i];
                if b["version"] != c["version"] {
                    return (409, json!({"error": "version_conflict"}));
                }
                let version = c["version"].as_i64().unwrap() + 1;
                for (k, v) in b.as_object().unwrap() {
                    c[k] = v.clone();
                }
                c["version"] = json!(version);
                c.as_object_mut().unwrap().shift_remove("op");
                let item = c.clone();
                if let Some(to) = b.get("project_id").filter(|to| !self.home(to)) {
                    arr(&mut self.board["cards"]).retain(|x| x["id"] != id);
                    if to.is_null() {
                        self.inbox.push(json!({"id": item["id"], "kind": item["kind"], "title": item["title"], "day": item["day"], "version": item["version"]}));
                    }
                }
                (200, json!({"ok": true, "item": item}))
            }
            "area" => {
                self.next_link += 1;
                (200, json!({"ok": true, "link": self.next_link - 1}))
            }
            "spot" => {
                // 열쇠 몇 개만 바꾸고 지운다. 나머지는 그대로다
                let mut spots = self.board["spots"].as_object().cloned().unwrap_or_default();
                for (k, v) in b["spots"].as_object().unwrap() {
                    spots.insert(k.clone(), v.clone());
                }
                for k in b["drop"].as_array().unwrap() {
                    spots.shift_remove(k.as_str().unwrap());
                }
                self.board["spots"] = Value::Object(spots);
                (200, json!({"ok": true}))
            }
            "link" => {
                arr(&mut self.board["links"])
                    .push(json!({"id": self.next_link, "from": b["from"], "to": b["to"], "kind": "related", "label": "관련", "props": {"via": "canvas"}})); // 상태 화면이 API 로 보낼 때 붙이는 표시(edits.rs 시험)
                self.next_link += 1;
                (200, json!({"ok": true, "link": self.next_link - 1}))
            }
            "unlink" => {
                arr(&mut self.board["links"]).retain(|l| l["id"] != b["link"]);
                let kids = arr(&mut self.board["children"]);
                if let Some(k) = kids.iter().position(|k| k["parent_link"] == b["link"]) {
                    self.freed = Some(kids[k].clone());
                }
                kids.retain(|k| k["parent_link"] != b["link"]);
                (200, json!({"ok": true}))
            }
            "adopt" => {
                let kid = match &self.freed {
                    Some(f) if f["id"] == id => f.clone(),
                    _ => {
                        let name = self.places.iter().find(|p| p["id"] == id).map_or(json!("묶인 곳"), |p| p["name"].clone());
                        json!({"id": id, "name": name, "subkind": "project", "stage": "진행중", "due": null, "open": 0, "notes": 0, "done": 0, "more": 0,
                               "parent_link": self.next_link})
                    }
                };
                arr(&mut self.board["children"]).push(kid);
                self.next_link += 1;
                (200, json!({"ok": true, "link": self.next_link - 1}))
            }
            "note" => {
                let id = self.next;
                self.next += 1;
                arr(&mut self.board["cards"])
                    .push(json!({"id": id, "kind": "note", "title": b["log"], "status": "active", "tags": ["메모"], "version": 1,
                                                         "project_id": b.get("project_id").cloned().unwrap_or(Value::Null)}));
                (200, json!({"ok": true, "item": {"id": id}}))
            }
            "add" => {
                let id = self.next;
                self.next += 1;
                arr(&mut self.board["cards"]).push(json!({"id": id, "kind": "task", "title": b["title"], "status": "todo", "day": b.get("day").cloned().unwrap_or(Value::Null),
                                                          "tags": [], "version": 1, "project_id": b.get("project_id").cloned().unwrap_or(Value::Null)}));
                (200, json!({"ok": true, "item": {"id": id}}))
            }
            "done" => {
                if let Some(c) = arr(&mut self.board["cards"]).iter_mut().find(|c| c["id"] == id) {
                    c["status"] = json!("done");
                    c["version"] = json!(c["version"].as_i64().unwrap_or(1) + 1);
                }
                (200, json!({"ok": true}))
            }
            "reopen" if self.board["cards"].as_array().unwrap().iter().any(|c| c["id"] == id) => {
                if let Some(c) = arr(&mut self.board["cards"]).iter_mut().find(|c| c["id"] == id) {
                    c["status"] = json!("todo");
                    c["version"] = json!(c["version"].as_i64().unwrap_or(1) + 1);
                }
                (200, json!({"ok": true}))
            }
            "drop" => {
                let cards = arr(&mut self.board["cards"]);
                self.dropped = cards.iter().find(|c| c["id"] == id).cloned().unwrap_or(Value::Null);
                cards.retain(|c| c["id"] != id);
                (200, json!({"ok": true, "item": self.dropped}))
            }
            "reopen" => {
                arr(&mut self.board["cards"]).push(self.dropped.clone());
                (200, json!({"ok": true, "item": self.dropped}))
            }
            _ => (200, json!({"ok": true})),
        }
    }
}

fn route(fx: &Value, s: &mut S, r: &Req) -> Answer {
    if r.navigation {
        s.went = Some(r.pathname().to_owned());
    }
    if let Some(page) = fx["pages"].get(r.pathname()) {
        return Answer::html(page["html"].as_str().unwrap(), page["policy"].as_str().unwrap());
    }
    match r.pathname() {
        "/canvas.json" => {
            if let Some(item) = r.param("item") {
                return Answer::json(
                    200,
                    &json!({"id": item.parse::<i64>().unwrap(), "kind": "note", "version": 5, "body": "본문 첫 줄", "cut": false}),
                );
            }
            if r.param("q").is_some() {
                return Answer::json(200, &json!({"found": [{"id": 80, "kind": "task", "title": "찾은 일", "day": null}]}));
            }
            Answer::json(200, &json!({"board": s.board, "inbox": s.inbox, "logs": s.logs, "places": s.places}))
        }
        "/edit" => {
            let (status, v) = s.apply(r.json());
            Answer::json(status, &v)
        }
        "/seen" => Answer::Reply(engram_testkit::browser::Reply::bytes(204, "text/plain", "")),
        _ => Answer::Abort,
    }
}

const SKIP: &[&str] = &["ERR_FAILED", "status of 403", "status of 409"];

fn open<'b>(b: &'b mut Browser, fx: &'b Value, root: i64, view: View) -> (Page<'b>, St) {
    let s: St = Rc::new(RefCell::new(server(fx, &root.to_string())));
    let st = s.clone();
    let mut p = b.page(view, move |r: &Req| route(fx, &mut st.borrow_mut(), r));
    p.watch_busy();
    p.goto(&format!("http://engram.test/canvas/{root}"));
    p.wait_shown("#cvworld .sec");
    p.quiet();
    (p, s)
}

/// 손가락 하나로 누르고(오래 누를 만큼 `hold` ms 기다린 뒤) `to` 까지 끌어 뗀다. `from == to` 이면 누르기다.
fn finger(p: &mut Page, from: (f64, f64), to: (f64, f64), hold: u64) {
    touch(p, "touchStart", &[from]);
    if hold > 0 {
        p.idle(hold);
    }
    if from != to {
        for k in 1..=6 {
            let t = k as f64 / 6.0;
            touch(p, "touchMove", &[(from.0 + (to.0 - from.0) * t, from.1 + (to.1 - from.1) * t)]);
        }
    }
    touch(p, "touchEnd", &[]);
    p.quiet();
}

fn touch(p: &mut Page, kind: &str, at: &[(f64, f64)]) {
    let points: Vec<Value> = at.iter().enumerate().map(|(k, (x, y))| json!({"x": x, "y": y, "id": k})).collect();
    p.call("Input.dispatchTouchEvent", json!({"type": kind, "touchPoints": points}));
}

/// 틀(생각 공간이나 줄) 안에서 카드도 제목도 아닌 빈 자리(화면 좌표). 아래 칸에 가리지 않는 판 위쪽 절반에서 찾는다.
const EMPTY_SPOT: &str = r#"(() => {
  const b = document.querySelector('#cvboard').getBoundingClientRect();
  for (const n of document.querySelectorAll('#cvworld .sec')) {
    const s = n.getBoundingClientRect();
    // 손가락은 가까운 카드로 끌려가므로(크롬 누름 보정) 둘레 24px 안에도 카드가 없는 곳을 고른다
    const empty = (x, y) => [[0, 0], [24, 0], [-24, 0], [0, 24], [0, -24]].every(([dx, dy]) => document.elementFromPoint(x + dx, y + dy) === n);
    for (let y = s.top + 40; y < Math.min(s.bottom, b.top + b.height / 2) - 12; y += 8)
      for (let x = Math.max(s.left, b.left) + 12; x < Math.min(s.right, b.right) - 12; x += 8) if (empty(x, y)) return [x, y];
  }
  return null;
})()"#;

fn mid(p: &mut Page, sel: &str) -> (f64, f64) {
    p.rect(sel).center()
}

fn drag_with<T>(p: &mut Page, from: (f64, f64), to: (f64, f64), during: impl FnOnce(&mut Page) -> T) -> T {
    p.mouse_move(from.0, from.1, 1);
    p.mouse_down();
    p.mouse_move(from.0 + 8.0, from.1 + 8.0, 1);
    p.mouse_move(to.0, to.1, 6);
    let seen = during(p);
    p.mouse_up();
    p.quiet();
    seen
}

fn drag(p: &mut Page, from: (f64, f64), to: (f64, f64)) {
    drag_with(p, from, to, |_| ());
}

fn ops(s: &St) -> Value {
    s.borrow().posts.iter().map(|p| p["op"].clone()).collect()
}

fn post(s: &St, key: &str) -> Value {
    s.borrow().posts.first().map_or(Value::Null, |p| p[key].clone())
}

fn clear(s: &St) {
    s.borrow_mut().posts.clear();
}

/// 판 10 의 줄에서 왼쪽부터 n 번째 자리. 놓은 적 없는 카드는 놓아 둔 카드 오른쪽(줄 끝)으로 비켜 선다.
fn spot_at(p: &mut Page, n: f64) -> (f64, f64) {
    let l = p.rect(r#".sec[data-lane="10"]"#);
    (l.x + 130.0 + 200.0 * n, l.y + l.h / 2.0)
}

fn blank(p: &mut Page) -> (f64, f64) {
    let b = p.rect("#cvboard");
    (b.x + b.w - 100.0, b.y + b.h - 90.0)
}

/// 구역 안 카드가 겹치지 않고 구역 안에 있는지, 구역끼리 겹치지 않는지 잰다.
const TIDY: &str = r#"(() => {
  const r = n => n.getBoundingClientRect(), cut = (a, b) => a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom;
  const secs = [...document.querySelectorAll('#cvworld .sec')], cards = [...document.querySelectorAll('#cvworld .card')];
  const inside = cards.every(c => secs.some(s => { const a = r(c), b = r(s); return a.left >= b.left && a.right <= b.right && a.top >= b.top && a.bottom <= b.bottom; }));
  const apart = list => list.every((a, k) => list.slice(k + 1).every(b => !cut(r(a), r(b))));
  return { inside, cardsApart: apart(cards), secsApart: apart(secs), zoom: parseInt(document.querySelector('#cvzv').textContent), over: document.documentElement.scrollWidth - innerWidth };
})()"#;

fn tidy3(p: &mut Page) -> Value {
    let t = p.eval(TIDY);
    json!([t["inside"], t["cardsApart"], t["secsApart"]])
}

fn titles(p: &mut Page) -> Vec<String> {
    let v = p.eval("[...document.querySelectorAll('#cvworld .sec .head b')].map(e => e.innerText)");
    v.as_array().unwrap().iter().map(|t| t.as_str().unwrap().to_owned()).collect()
}

/// 선을 2px 마다 재서 카드나 구역 제목을 지나는지, 다른 선과 겹쳐 달리는지 본다. 직각으로 엇갈리는 것은 잠깐 닿을 뿐이라 짧게 잡힌다.
const WIRES: &str = r#"(all => {
  const num = parseFloat, inside = (r, p) => p.x > r.x && p.x < r.x + r.w && p.y > r.y && p.y < r.y + r.h;
  const cards = [...document.querySelectorAll('#cvworld .card')].map(n => ({ x: num(n.style.left), y: num(n.style.top), w: 190, h: 84 }));
  const heads = [...document.querySelectorAll('#cvworld .sec')].map(n => ({ x: num(n.style.left), y: num(n.style.top), w: num(n.style.width), h: 34 }));
  const lines = [...document.querySelectorAll('#cvpaths .hit')].map(n => { const pts = []; for (let t = 0, len = n.getTotalLength(); t <= len; t += 2) pts.push(n.getPointAtLength(t)); return pts; });
  let shared = 0;
  lines.forEach((a, k) => lines.slice(k + 1).forEach(b => {
    let run = 0;
    for (const p of a) { run = b.some(q => Math.abs(p.x - q.x) < 1.2 && Math.abs(p.y - q.y) < 1.2) ? run + 2 : 0; shared = Math.max(shared, run); }
  }));
  return { lines: lines.length, want: all.length, cards: lines.filter(l => cards.some(c => l.some(p => inside(c, p)))).length, heads: lines.filter(l => heads.some(h => l.some(p => inside(h, p)))).length, shared };
})"#;

/// Playwright `evaluate` 는 한도가 없다. 판 200 은 선 60개를 2px 마다 서로 견줘 30초를 넘기도 해서 한도를 넉넉히 둔다.
fn wires(p: &mut Page, s: &St) -> Value {
    // 판에 그리는 선은 판에서 그은 것(via=canvas)뿐이다
    let links: Vec<Value> =
        s.borrow().board["links"].as_array().cloned().unwrap_or_default().into_iter().filter(|l| l["props"]["via"] == "canvas").collect();
    let links = Value::Array(links);
    let t = std::time::Instant::now();
    let id = p.eval_start(&format!("{WIRES}({links})"));
    let w = p.eval_end_within(id, std::time::Duration::from_secs(300));
    println!("선 재기 {:?}", t.elapsed());
    w
}

fn errors_check(c: &mut Checks, name: &str, p: &Page) {
    let e = p.errors(SKIP);
    c.check_d(name, e.is_empty(), format!("{e:?}"));
}

fn card(id: i64) -> String {
    format!(r#"[data-card="{id}"]"#)
}

fn row(id: i64) -> String {
    format!(r#"[data-row="{id}"]"#)
}

fn sec(k: &str) -> String {
    format!(r#"[data-sec="{k}"]"#)
}

const HOME_TRANSFORM: &str = "translate(24px, 24px) scale(1)";
const TRANSFORM: &str = "document.querySelector('#cvworld').style.transform";

#[test]
fn canvas_browser_test_real_browser() {
    let fx = canvas_fixture();
    let fx = &fx;
    let mut b = common::browser();
    let b = &mut b;
    let mut c = Checks::new("browser_canvas_page.rs");
    let c = &mut c;

    {
        let (mut p, s) = open(b, fx, 10, View::new(1440, 900));
        let p = &mut p;

        let mut a = Asserts::default();
        a.eq(titles(p), vec!["생각 공간".to_owned(), "시험 스튜디오".into()], "틀 제목");
        a.eq(p.count("#cvworld .card"), 4, "카드 수");
        a.eq(p.count("#cvpaths .a"), 0, "선 수"); // 고정 자료의 연결(본문 언급·관련·출처)은 판에서 그은 것이 아니라 안 그린다
        a.eq(tidy3(p), json!([true, true, true]), "tidy");
        a.check(c, "프로젝트 판은 위 생각 공간과 그 프로젝트 줄 하나로 선다");

        let mut a = Asserts::default();
        const IN: &str = r#"((id, frame) => { const r = n => n.getBoundingClientRect(), f = r(document.querySelector(frame)), c = r(document.querySelector(`[data-card="${id}"]`)); return c.left >= f.left && c.right <= f.right && c.top >= f.top && c.bottom <= f.bottom; })"#;
        for (id, frame) in [
            (22, r#".sec[data-sec="think"]"#),
            (21, r#".sec[data-lane="10"]"#),
            (25, r#".sec[data-lane="10"]"#),
            (20, r#".sec[data-lane="10"]"#),
        ] {
            a.eq(p.eval(&format!("{IN}({id}, '{frame}')")), json!(true), format!("카드 {id} 는 {frame}"));
        }
        a.eq(p.count(&format!("{}.done", card(20))), 1, "끝낸 일은 흐리게");
        a.check(c, "메모는 생각 공간에, 할 일은 프로젝트 줄에 서고 끝낸 일은 흐리게 제자리에 남는다");

        let mut a = Asserts::default();
        let before = p.rect(&card(21));
        // 판 위의 자리(style.left/top). 화면 좌표는 판 크기·배율이 바뀌면 반올림으로 1px 흔들린다(#4049)
        const SPOT_21: &str = r#"(() => { const n = document.querySelector('[data-card="21"]'); return [n.style.left, n.style.top]; })()"#;
        let home = p.eval(SPOT_21);
        let to = spot_at(p, 0.0);
        drag(p, before.center(), to);
        a.eq(ops(&s), json!(["spot"]), "ops");
        a.eq(post(&s, "id"), json!(10), "id");
        a.eq(post(&s, "drop"), json!([]), "drop");
        let spot = post(&s, "spots")["c21"].clone();
        a.ok(spot.as_array().is_some_and(|x| x.len() == 2), &spot);
        let after = p.rect(&card(21)).center();
        a.ok((after.0 - to.0).abs() <= 30.0 && (after.1 - to.1).abs() <= 30.0, format!("{:?}", [after, to]));
        a.eq(tidy3(p), json!([true, true, true]), "tidy");
        clear(&s);
        p.press("Meta+z");
        p.quiet();
        a.eq(s.borrow().posts.clone(), vec![json!({"op": "spot", "id": 10, "spots": {}, "drop": ["c21"]})], "되돌린 posts");
        a.eq(p.eval(SPOT_21), home, "되돌린 자리");
        clear(&s);
        a.check(c, "카드를 빈 곳에 놓으면 그 자리만 저장되고 다른 것은 안 바뀌며, Cmd+Z 로 돌아간다");

        let mut a = Asserts::default();
        let (from, to) = (mid(p, &row(50)), spot_at(p, 0.0));
        drag(p, from, to);
        a.eq(ops(&s), json!(["set", "spot"]), "ops");
        a.eq(post(&s, "project_id"), json!(10), "project_id");
        a.eq(p.count(&card(50)), 1, "카드 50");
        a.eq(p.count(&row(50)), 0, "줄 50");
        a.eq(tidy3(p), json!([true, true, true]), "tidy");
        clear(&s);
        let at = p.rect(&card(50)).center();
        a.ok((at.0 - to.0).abs() <= 30.0 && (at.1 - to.1).abs() <= 30.0, format!("{:?}", [at, to]));
        a.check(c, "왼쪽 목록의 항목을 판에 놓으면 프로젝트로 들어가고 놓은 자리에 선다");

        let mut a = Asserts::default();
        let lane = p.rect(r#".sec[data-lane="10"]"#);
        for k in 0..7 {
            arr(&mut s.borrow_mut().board["cards"])
                .push(json!({"id": 200 + k, "kind": "task", "title": format!("늘어난 일 {k}"), "status": "todo", "day": null,
                                                               "tags": [], "version": 1, "project_id": 10}));
        }
        let (from, to) = (mid(p, &row(51)), spot_at(p, 1.0));
        drag(p, from, to);
        let grown = p.rect(r#".sec[data-lane="10"]"#);
        a.ok(grown.w * grown.h > lane.w * lane.h, format!("{:?}", [lane, grown]));
        a.eq(tidy3(p), json!([true, true, true]), "tidy");
        arr(&mut s.borrow_mut().board["cards"]).retain(|c| c["id"].as_i64().unwrap() < 200);
        clear(&s);
        a.check(c, "카드를 많이 넣어도 틀이 저절로 커지고, 새 카드는 놓아 둔 카드와 겹치지 않는다");

        let mut a = Asserts::default();
        let (from, to) = (mid(p, &row(60)), spot_at(p, 2.0));
        drag(p, from, to);
        a.eq(ops(&s), json!(["iset", "spot"]), "ops");
        a.eq(post(&s, "version"), json!(5), "version");
        if let Some(x) = arr(&mut s.borrow_mut().board["cards"]).iter_mut().find(|c| c["id"] == 60) {
            x["version"] = json!(6);
        }
        clear(&s);
        a.check(c, "작업일지 줄은 번호를 읽어 와서 옮긴다");

        let mut a = Asserts::default();
        let (from, to) = (mid(p, &card(50)), mid(p, "#cvrows")); // 놓아 둔 카드가 있으면 판 밖의 25 는 줄 끝(화면 밖)에 선다
        drag(p, from, to);
        a.eq(ops(&s), json!([]), "묻기 전 ops");
        let asked = p.text("#cvtoast");
        a.ok(asked.contains("인박스로 옮길까요"), &asked);
        p.click("#cvyes");
        p.quiet();
        a.eq(ops(&s), json!(["set", "spot"]), "ops"); // 놓아 둔 카드가 판을 떠나면 자리 열쇠도 지운다
        a.eq(s.borrow().posts.first().and_then(|x| x.get("project_id").cloned()), Some(Value::Null), "project_id");
        a.eq(p.count(&card(50)), 0, "카드 50");
        clear(&s);
        a.check(c, "카드를 왼쪽 인박스에 놓으면 먼저 묻고, 옮기기를 누르면 인박스로 빠진다");

        let mut a = Asserts::default();
        p.press("Meta+z");
        p.quiet();
        a.eq(ops(&s), json!(["set", "spot"]), "ops");
        a.eq(post(&s, "project_id"), json!(10), "project_id");
        clear(&s);
        a.check(c, "Cmd+Z 는 인박스로 뺀 것을 되돌린다");

        let shown = p.count("#cvpaths .a");
        c.check_d("판에서 긋지 않은 연결(본문 언급, 관련, 출처)은 판에 그리지 않는다", shown == 0, shown);

        let mut a = Asserts::default();
        p.hover(&card(21));
        let (from, to) = (mid(p, &format!("{} .h.b", card(21))), mid(p, &card(20)));
        let draft = drag_with(p, from, to, |p| {
            p.eval("(() => { const d = document.querySelector('#cvpaths .draft'); return { there: !!d, head: !!d && d.hasAttribute('marker-end') }; })()")
        });
        a.eq(draft, json!({"there": true, "head": false}), "draft");
        a.eq(ops(&s), json!(["link"]), "ops");
        a.eq(p.count("#cvpaths .a"), 1, "판에서 그은 선 수");
        a.eq([post(&s, "from"), post(&s, "to")], [json!(21), json!(20)], "from, to");
        clear(&s);
        a.check(c, "가장자리 점을 끌면 연결만 생기고 프로젝트는 그대로다");

        p.hover(&card(21));
        let (from, to) = (mid(p, &format!("{} .h.b", card(21))), mid(p, &card(20)));
        drag(p, from, to);
        let o = ops(&s);
        c.check_d("같은 연결을 또 이으면 아무것도 보내지 않는다", o == json!([]), &o);

        let mut a = Asserts::default();
        let at = p.eval(
            "(() => {
            // 카드에 가리지 않은 화살표 위의 점을 고른다
            for (const p of [...document.querySelectorAll('#cvpaths .hit')].reverse().filter(n => n.dataset.link !== '1')) {
              const m = p.getScreenCTM();
              for (let t = .1; t < 1; t += .1) {
                const o = p.getPointAtLength(p.getTotalLength() * t), x = m.a * o.x + m.e, y = m.d * o.y + m.f;
                if (document.elementFromPoint(x, y)?.closest('.hit')) return [x, y];
              }
            }
            return null;
          })()",
        );
        p.click_at(at[0].as_f64().expect("가리지 않은 화살표가 없다"), at[1].as_f64().unwrap());
        p.wait_shown(r#"[data-do="cutsel"]"#);
        p.click(r#"[data-do="cutsel"]"#);
        p.quiet();
        a.eq(ops(&s), json!(["unlink"]), "ops");
        p.click("#cvundo");
        p.quiet();
        a.eq(ops(&s), json!(["unlink", "link"]), "되돌린 ops");
        clear(&s);
        a.check(c, "화살표를 누르면 오른쪽에서 끊고, 되돌리면 다시 이어진다");

        let mut a = Asserts::default();
        s.borrow_mut().refuse = Some("view_only");
        let (from, to) = (mid(p, &card(21)), mid(p, "#cvrows"));
        drag(p, from, to);
        p.click("#cvyes");
        p.quiet();
        let toast = p.text("#cvtoast");
        a.ok(toast.contains("이 기기에서는 수정할 수 없어요"), &toast);
        a.eq(p.count(&card(21)), 1, "카드 21");
        a.eq(ops(&s), json!([]), "ops");
        a.check(c, "저장이 거절되면 이유를 말하고 판은 그대로다");

        let mut a = Asserts::default();
        p.click(&card(21));
        p.wait_for("document.querySelector('#cvbody')?.textContent === '본문 첫 줄'");
        p.fill("#cvTitle", "고친 제목");
        p.blur("#cvTitle");
        p.quiet();
        a.eq(ops(&s), json!(["set"]), "ops");
        a.eq(post(&s, "title"), json!("고친 제목"), "title");
        let t = p.text(&card(21));
        a.ok(t.contains("고친 제목"), &t);
        clear(&s);
        a.check(c, "카드를 누르면 오른쪽에서 본문을 보고 제목을 고친다");

        // 서버의 카드 21 을 다른 곳(봇)이 먼저 바꾼 것으로 만든다
        let bot = |s: &St, k: &str, v: Value| {
            let mut st = s.borrow_mut();
            let c = arr(&mut st.board["cards"]).iter_mut().find(|c| c["id"] == 21).unwrap();
            c[k] = v;
            c["version"] = json!(c["version"].as_i64().unwrap() + 1);
        };
        let on_server = |s: &St, k: &str| s.borrow().board["cards"].as_array().unwrap().iter().find(|c| c["id"] == 21).unwrap()[k].clone();

        let mut a = Asserts::default();
        bot(&s, "day", json!("2026-12-01"));
        p.fill("#cvTitle", "다시 고친 제목");
        p.blur("#cvTitle");
        p.quiet();
        a.eq(ops(&s), json!(["set", "set"]), "거절된 것과 다시 보낸 것");
        a.eq(on_server(&s, "title"), json!("다시 고친 제목"), "title");
        a.eq(on_server(&s, "day"), json!("2026-12-01"), "봇이 바꾼 날짜는 그대로");
        let t = p.text(&card(21));
        a.ok(t.contains("다시 고친 제목"), &t);
        clear(&s);
        a.check(c, "다른 곳에서 다른 칸을 먼저 바꿨으면 새로 받아 친 제목을 다시 보낸다");

        let mut a = Asserts::default();
        bot(&s, "title", json!("봇 제목"));
        p.fill("#cvTitle", "내 제목");
        p.blur("#cvTitle");
        p.quiet();
        a.eq(ops(&s), json!(["set"]), "같은 칸이면 다시 보내지 않는다");
        a.eq(on_server(&s, "title"), json!("봇 제목"), "title");
        let toast = p.text("#cvtoast");
        a.ok(toast.contains("다른 곳에서 바뀌어"), &toast);
        clear(&s);
        a.check(c, "다른 곳에서 같은 칸을 먼저 바꿨으면 덮어쓰지 않고 알린다");

        let mut a = Asserts::default();
        p.eval(
            r##"(() => { const set = (id, v) => { const x = document.querySelector(id); x.value = v; x.dispatchEvent(new Event("change", {bubbles: true})); };
                        set("#cvTitle", "연달아 고친 제목"); set("#cvDay", "2026-12-05"); })()"##,
        );
        p.quiet();
        a.eq(ops(&s), json!(["set", "set"]), "ops");
        a.eq(on_server(&s, "title"), json!("연달아 고친 제목"), "title");
        a.eq(on_server(&s, "day"), json!("2026-12-05"), "day");
        clear(&s);
        a.check(c, "한 카드를 연달아 두 번 고쳐도 스스로 충돌하지 않는다");

        let mut a = Asserts::default();
        p.click(r#"[data-do="noday"]"#);
        p.quiet();
        a.eq(ops(&s), json!(["set"]), "ops");
        a.eq(on_server(&s, "day"), json!(null), "day");
        a.eq(p.eval(r##"document.querySelector('[data-do="noday"]') === null"##), json!(true), "지운 뒤에는 버튼이 없다");
        clear(&s);
        a.check(c, "옆 칸의 지우기 버튼으로 날짜를 비운다");

        let mut a = Asserts::default();
        p.fill("#cvLog", "쓰던 글");
        p.eval("document.dispatchEvent(new Event('visibilitychange'))");
        p.quiet();
        a.eq(p.value("#cvLog").as_str(), "쓰던 글", "창으로 돌아온 뒤");
        p.eval(r##"(() => { const x = document.querySelector("#cvTitle"); x.value = "글 쓰다 고친 제목"; x.dispatchEvent(new Event("change", {bubbles: true})); })()"##);
        p.quiet();
        a.eq(p.value("#cvLog").as_str(), "쓰던 글", "다른 칸을 저장한 뒤");
        a.eq(p.eval("document.activeElement?.id"), json!("cvLog"), "포커스");
        p.click(r#"[data-do="log"]"#);
        p.quiet();
        a.eq(ops(&s), json!(["set", "log"]), "ops");
        a.eq(p.value("#cvLog").as_str(), "", "남긴 뒤에는 비운다");
        clear(&s);
        a.check(c, "작업일지 칸에 쓰던 글은 판을 다시 그려도 남고, 남긴 뒤에 비운다");

        // 다른 카드로 갔다 와도 카드마다 쓰던 글이 남고, 서로 섞이지 않는다
        let mut a = Asserts::default();
        let here = p.eval("document.querySelector('#cvpane').dataset.shown").as_str().unwrap_or("").to_owned();
        let other = if here == "21" { 20 } else { 21 };
        p.fill("#cvLog", "아직 안 남긴 글");
        p.click(&card(other));
        p.quiet();
        a.eq(p.eval("document.querySelector('#cvpane').dataset.shown").as_str(), Some(other.to_string().as_str()), "다른 카드가 열림");
        a.eq(p.value("#cvLog").as_str(), "", "다른 카드의 작업일지 칸은 비어 있다");
        p.fill("#cvLog", "다른 카드 글");
        p.click(&card(here.parse().unwrap()));
        p.quiet();
        a.eq(p.value("#cvLog").as_str(), "아직 안 남긴 글", "처음 카드로 돌아오면 글이 남아 있다");
        p.click(&card(other));
        p.quiet();
        a.eq(p.value("#cvLog").as_str(), "다른 카드 글", "다른 카드 글도 남아 있다");
        a.eq(ops(&s), json!([]), "ops");
        p.fill("#cvLog", "");
        p.click(&card(here.parse().unwrap()));
        p.quiet();
        p.click(r#"[data-do="log"]"#);
        p.quiet();
        p.click(&card(other));
        p.click(&card(here.parse().unwrap()));
        p.quiet();
        a.eq(p.value("#cvLog").as_str(), "", "남긴 글은 갔다 와도 되살아나지 않는다");
        clear(&s);
        a.check(c, "작업일지에 쓰던 글은 다른 카드로 갔다 와도 카드마다 남는다");

        let mut a = Asserts::default();
        p.click(&card(20));
        p.click(r#"[data-do="drop"]"#);
        p.quiet();
        a.eq(ops(&s), json!(["drop"]), "ops");
        p.click("#cvundo");
        p.quiet();
        a.eq(ops(&s), json!(["drop", "reopen"]), "되돌린 ops");
        a.eq(p.count(&card(20)), 1, "카드 20");
        clear(&s);
        a.check(c, "취소은 되돌릴 수 있다");

        let mut a = Asserts::default();
        // 생각 공간의 빈 곳을 누른다(판 크기에 따라 구역 높이가 달라져 판 모서리로 잡으면 구역 밖일 수 있다)
        let bd = p.rect("#cvworld .sec.think");
        p.dblclick_at(bd.x + bd.w - 80.0, bd.y + bd.h - 60.0);
        a.eq(p.text("#cvnewto"), "'시험 스튜디오'에 메모로 저장돼요".to_owned(), "#cvnewto");
        p.type_text("판에서 쓴 노트");
        p.press("Enter");
        p.quiet();
        a.eq(ops(&s), json!(["note", "spot"]), "ops");
        a.eq(post(&s, "project_id"), json!(10), "project_id");
        let placed = s.borrow().posts.get(1).map_or(Value::Null, |x| x["spots"].clone());
        a.ok(placed.as_object().is_some_and(|o| o.len() == 1 && o.keys().all(|k| k.starts_with('c'))), &placed);
        let rid = post(&s, "request_id");
        a.ok(rid.as_str().is_some_and(|r| r.len() == 32 && r.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))), &rid);
        a.eq(
            p.eval("[...document.querySelectorAll('#cvworld .card')].filter(e => e.textContent.includes('판에서 쓴 노트')).length"),
            json!(1),
            "새 노트 카드",
        );
        clear(&s);
        a.check(c, "빈 곳을 두 번 누르면 어디에 저장되는지 알려 주고 이 프로젝트에 메모를 쓴다");

        errors_check(c, "판 10(1440×900): 페이지 오류가 없다", p);
    }

    {
        let (mut p, s) = open(b, fx, 20, View::new(1440, 900));
        let p = &mut p;

        let t = titles(p);
        c.check_d(
            "영역 판은 생각 공간과 하위 프로젝트마다 줄이 나온다",
            t.first().is_some_and(|x| x == "생각 공간") && t.iter().any(|x| x == "첫째 프로젝트") && t.len() == 3,
            format!("{t:?}"),
        );

        let heads = p.eval("[...document.querySelectorAll('#cvworld .sec .head')].map(h => { const b = h.querySelector('b'), small = h.querySelector('small') || b; \
            return { h: h.offsetHeight, title: b.offsetHeight, gap: Math.abs(b.getBoundingClientRect().bottom - small.getBoundingClientRect().bottom), meta: h.classList.contains('meta') }; })");
        let ok = heads.as_array().unwrap().iter().all(|h| {
            h["title"].as_f64().unwrap() <= 20.0
                && if h["meta"] == true {
                    h["h"].as_f64().unwrap() <= 34.0
                } else {
                    h["h"].as_f64().unwrap() <= 46.0 && h["gap"].as_f64().unwrap() < 8.0
                }
        });
        c.check_d("구역 이름이 길어도 제목과 수가 한 줄에 있다", ok, &heads);

        p.eval(r#"(() => { const a = document.querySelector('[data-sec="k30"] a.more'); a.addEventListener('click', e => { e.preventDefault(); window.__went = a.getAttribute('href'); }, {capture:true}); })()"#);
        p.click(&format!("{} a.more", sec("k30")));
        let meta = p.eval(r#"(() => {
          const h = document.querySelector('[data-sec="k30"] .head');
          const clip = ['b', '.lead', 'small', 'a.more'].every(sel => { const n = h.querySelector(sel); return !n || n.scrollWidth <= n.clientWidth + 1; });
          const b = document.querySelector('[data-card="41"]'), l = document.querySelector('[data-card="42"]');
          return { text: h.innerText, href: window.__went, clip,
            blocked: b.innerText, blockedOn: b.classList.contains('st-blocked'), blockedLate: b.classList.contains('late'),
            late: l.innerText, lateOn: l.classList.contains('late'), lateBlocked: l.classList.contains('st-blocked'),
            same: getComputedStyle(b.querySelector('.state')).color === getComputedStyle(l.querySelector('.state')).color };
        })()"#);
        c.check_d(
            "하위 구역 머리에 단계, 마감, 남은 일 수가 있고 외 N개는 프로젝트로 간다",
            meta["text"].as_str().unwrap_or("").contains("진행중")
                && meta["text"].as_str().unwrap_or("").contains("마감 12/31")
                && meta["text"].as_str().unwrap_or("").contains("할 일 2")
                && meta["href"] == "/project/30"
                && meta["clip"] == true,
            &meta,
        );
        c.check_d(
            "막힌 카드와 기한이 지난 카드가 구분된다",
            meta["blocked"].as_str().unwrap_or("").contains("막힘")
                && meta["blockedOn"] == true
                && meta["blockedLate"] == false
                && meta["late"].as_str().unwrap_or("").contains("기한 지남")
                && meta["lateOn"] == true
                && meta["lateBlocked"] == false
                && meta["same"] == false,
            &meta,
        );

        let mut a = Asserts::default();
        let (from, to) = (mid(p, &card(41)), mid(p, &sec("k31")));
        let (ghost, over) = drag_with(p, from, to, |p| (p.text("#cvghost"), p.count(r#"[data-sec="k31"].over"#)));
        a.ok(ghost.contains("이동 -> 이름이 아주 길어서"), &ghost);
        a.eq(over, 1, "over");
        a.eq(ops(&s), json!([]), "묻기 전 ops");
        let asked = p.text("#cvtoast");
        a.ok(asked.contains("옮길까요"), &asked);
        p.click("#cvyes");
        p.quiet();
        a.eq(ops(&s), json!(["set", "spot"]), "ops");
        a.eq(post(&s, "project_id"), json!(31), "project_id");
        clear(&s);
        a.check(c, "카드를 다른 프로젝트 틀에 끌면 놓기 전에 알려 주고, 놓으면 묻고, 옮기기를 누르면 옮겨져 놓은 자리에 선다");

        let mut a = Asserts::default();
        let (from, to) = (mid(p, &card(43)), mid(p, &sec("k30")));
        drag(p, from, to);
        p.click("#cvno");
        p.quiet();
        a.eq(ops(&s), json!([]), "ops");
        a.eq(p.visible("#cvtoast"), false, "#cvtoast 보임");
        a.check(c, "취소를 누르면 아무것도 보내지 않고 카드가 돌아간다");

        let mut a = Asserts::default();
        // 카드를 누르면 오른쪽 칸이 열려 판이 밀린다. 그래서 화면 자리가 아니라 판 위의 자리를 견준다
        const SPOT_43: &str = r#"(() => { const n = document.querySelector('[data-card="43"]'); return [n.style.left, n.style.top]; })()"#;
        let home = p.eval(SPOT_43);
        let (from, to) = (mid(p, &card(43)), mid(p, &sec("k30")));
        drag(p, from, to);
        a.ok(p.visible("#cvyes"), "#cvyes 가 안 보인다");
        a.ok(p.eval(SPOT_43) != home, "놓은 카드가 그 자리에 머물지 않는다");
        let empty = blank(p);
        p.click_at(empty.0, empty.1);
        p.quiet();
        a.eq(p.visible("#cvyes"), false, "빈 곳을 누른 뒤 #cvyes 보임");
        a.eq(p.eval(SPOT_43), home, "판 위의 자리");
        a.eq(ops(&s), json!([]), "ops");
        p.press("Escape");
        p.quiet();
        a.check(c, "묻는 중에 다른 것을 누르면 물음이 사라지고 카드가 돌아가며 아무것도 보내지 않는다");

        let mut a = Asserts::default();
        let (from, to) = (mid(p, &card(42)), mid(p, &card(43)));
        drag(p, from, to);
        p.click("#cvyes");
        p.quiet();
        a.eq(ops(&s), json!(["set", "spot"]), "ops");
        a.eq(s.borrow().board["links"].as_array().unwrap().len(), 0, "links");
        clear(&s);
        a.check(c, "다른 프로젝트의 카드 위에 놓아도 연결이 아니라 이동이다");

        let mut a = Asserts::default();
        let (from, to) = (mid(p, &row(50)), mid(p, &sec("think")));
        drag(p, from, to);
        a.eq(ops(&s), json!(["area", "spot"]), "ops");
        a.eq([post(&s, "from"), post(&s, "to")], [json!(50), json!(20)], "from, to");
        clear(&s);
        a.check(c, "영역 판의 생각 공간에 인박스 일을 놓으면 영역이 붙는다");

        let mut a = Asserts::default();
        let (from, to) = (mid(p, &card(40)), mid(p, &row(51)));
        drag(p, from, to);
        p.click("#cvyes");
        p.quiet();
        a.eq(ops(&s), json!(["unlink"]), "ops");
        a.eq(post(&s, "link"), json!(9), "link");
        clear(&s);
        a.check(c, "영역 판에서 붙은 일을 인박스로 끌면 영역이 떨어진다");

        let n = p.count(r#"#cvnames option[value="큰 영역"]"#);
        c.check("프로젝트 칸과 찾기에는 영역이 나오지 않는다", n == 0);

        let mut a = Asserts::default();
        p.fill("#cvq", "지난");
        p.wait_shown(r#"[data-pull="70"]"#);
        let (from, to) = (mid(p, r#"[data-pull="70"]"#), blank(p));
        drag(p, from, to);
        a.eq(ops(&s), json!(["adopt"]), "ops");
        a.eq([post(&s, "id"), post(&s, "parent")], [json!(70), json!(20)], "id, parent");
        a.ok(titles(p).iter().any(|t| t == "지난 강의"), "지난 강의 구역");
        p.fill("#cvq", "");
        clear(&s);
        a.check(c, "찾은 프로젝트를 판에 끌면 여기 하위로 넣이고 구역이 생긴다");

        let mut a = Asserts::default();
        let head = p.rect(&format!("{} .head", sec("k30")));
        p.click_at(head.x + 20.0, head.y + 10.0);
        p.click(r#"[data-do="free"]"#);
        p.quiet();
        a.eq(ops(&s), json!(["unlink"]), "ops");
        a.ok(!titles(p).iter().any(|t| t == "첫째 프로젝트"), "풀린 뒤에도 첫째 프로젝트 구역");
        p.click("#cvundo");
        p.quiet();
        a.eq(ops(&s), json!(["unlink", "adopt"]), "되돌린 ops");
        a.ok(titles(p).iter().any(|t| t == "첫째 프로젝트"), "되돌린 뒤 첫째 프로젝트 구역이 없다");
        clear(&s);
        a.check(c, "구역을 누르면 오른쪽에서 묶음을 풀고, 되돌리면 다시 묶인다");

        let mut a = Asserts::default();
        p.press("Escape");
        p.quiet();
        let k = p.rect(&sec("k30")); // 칸을 닫으면 판이 제자리로 돌아오므로 닫은 뒤에 잰다
        let bd = p.rect("#cvboard");
        // 줄 아래쪽 여백(카드 밑), 판에 보이는 오른쪽 끝 가까이
        p.dblclick_at((k.x + k.w).min(bd.x + bd.w) - 30.0, k.y + k.h - 6.0);
        a.eq(p.text("#cvnewto"), "'첫째 프로젝트'에 메모로 저장돼요".to_owned(), "#cvnewto");
        p.press("Escape");
        a.eq(p.visible("#cvnewbox"), false, "#cvnewbox 보임");
        a.check(c, "묶인 프로젝트 구역을 두 번 누르면 그 프로젝트에 저장된다고 알려 주고 Esc 로 닫힌다");

        arr(&mut s.borrow_mut().board["children"]).retain(|k| k["id"] != 30);
        p.click("#cvzf"); // 앞 단계에서 판이 옆으로 밀려 있을 수 있어 판 전체를 다시 맞춘다
        p.quiet();
        let (from, to) = (mid(p, &card(40)), mid(p, "#cvrows"));
        drag(p, from, to);
        p.click("#cvyes");
        p.quiet();
        let t = titles(p);
        c.check_d("프로젝트가 완료되어 서버에서 빠지면 판에서도 저절로 빠진다", !t.iter().any(|x| x == "첫째 프로젝트"), format!("{t:?}"));
        clear(&s);

        errors_check(c, "판 20(1440×900): 페이지 오류가 없다", p);
    }

    // 오른쪽 칸은 고를 때만 판 위에 뜨고, 사용법은 ? 안에 접혀 있다. 데스크톱 구간에서 가장 좁은 폭(1200px)에서 봐야 칸이 카드를 덮는다.
    {
        let (mut p, s) = open(b, fx, 10, View::new(1200, 800));
        let p = &mut p;

        let mut a = Asserts::default();
        let bd = p.rect("#cvboard");
        a.eq(bd.x + bd.w, 1200.0, "판 오른쪽 끝");
        a.eq(p.visible("#cvside"), false, "#cvside 보임");
        a.eq(p.visible("#cvhelp"), false, "#cvhelp 보임");
        a.check(c, "처음에는 오른쪽 칸과 사용법이 없어 판이 화면 끝까지 넓다");

        let mut a = Asserts::default();
        let before = p.rect("#cvboard");
        p.click("#cvhelpbtn");
        let help = p.text("#cvhelp");
        a.ok(help.contains("파란 점"), &help);
        let h = p.rect("#cvhelp");
        a.ok(h.x >= 0.0 && h.y >= 0.0 && h.x + h.w <= 1200.0 && h.y + h.h <= 800.0, format!("{h:?}"));
        a.eq(p.rect("#cvboard"), before, "판 상자");
        p.click("#cvhelpbtn");
        a.eq(p.visible("#cvhelp"), false, "다시 눌러도 보임");
        p.click("#cvhelpbtn");
        p.press("Escape");
        a.eq(p.visible("#cvhelp"), false, "Esc 뒤에도 보임");
        p.click("#cvhelpbtn");
        let bd = p.rect("#cvboard");
        p.click_at(bd.x + 60.0, bd.y + bd.h - 140.0); // 줄 아래 빈 곳. 줄이 판 너비만큼 넓어 사용법 옆은 카드다
        a.eq(p.visible("#cvhelp"), false, "빈 곳을 눌러도 보임");
        a.eq(s.borrow().posts.clone(), vec![], "posts");
        a.check(c, "? 를 누르면 사용법이 화면 안에 열리고, 다시 누르거나 Esc 나 빈 곳을 누르면 접힌다");

        let at = p.eval(TRANSFORM);
        let mut a = Asserts::default();
        let before = p.rect("#cvboard");
        p.click(&card(20));
        p.quiet();
        a.ok(p.visible("#cvTitle"), "#cvTitle 이 안 보인다");
        a.eq(p.rect("#cvboard"), before, "판 상자");
        let (cr, pr): (Rect, Rect) = (p.rect(&card(20)), p.rect("#cvside"));
        a.ok(cr.x + cr.w <= pr.x, format!("{:?}", [cr, pr]));
        a.check(c, "카드를 눌러도 판 크기가 그대로이고 오른쪽 끝 카드가 칸에 가리지 않는다");

        let mut a = Asserts::default();
        p.click(r#"[data-do="close"]"#);
        a.eq(p.visible("#cvside"), false, "#cvside 보임");
        a.eq(p.eval(TRANSFORM), at, "transform");
        a.check(c, "× 로 닫으면 칸이 사라지고 판이 제자리로 돌아온다");

        p.click(&card(21));
        let pane = p.rect("#cvside");
        let from = mid(p, &row(50));
        drag(p, from, (pane.x + 40.0, pane.y + pane.h / 2.0));
        let o = ops(&s);
        c.check_d("칸 위에 놓은 줄은 칸 아래 판으로 옮기지 않는다", o == json!([]) && !p.visible("#cvyes"), &o);

        errors_check(c, "판 10(1200×800): 페이지 오류가 없다", p);
    }

    {
        let (mut p, s) = open(b, fx, 20, View::new(1200, 800));
        p.click(&card(40));
        let pane = p.rect("#cvside");
        let from = mid(&mut p, &card(41));
        drag(&mut p, from, (pane.x + 40.0, pane.y + pane.h / 2.0));
        let o = ops(&s);
        c.check_d("칸 위에 놓은 카드는 칸 아래 틀로 옮기지 않고 묻지도 않는다", o == json!([]) && !p.visible("#cvyes"), &o);
    }

    {
        let (mut p, s) = open(b, fx, 10, View::new(1920, 1080));
        let p = &mut p;
        let mut a = Asserts::default();
        let bd = p.rect("#cvboard");
        drag(p, (bd.x + 900.0, bd.y + 700.0), (bd.x + 960.0, bd.y + 740.0));
        a.eq(ops(&s), json!([]), "ops");
        a.ok(p.eval(TRANSFORM) != HOME_TRANSFORM, "판이 안 움직였다");
        a.check(c, "빈 곳을 끌면 판이 움직이고 구역 자리는 저장하지 않는다");
    }

    for id in [10, 20, 12, 120] {
        let (mut p, s) = open(b, fx, id, View::new(1920, 1080));
        let mut a = Asserts::default();
        let w = wires(&mut p, &s);
        a.ok(w["lines"] == w["want"] && w["cards"] == 0 && w["heads"] == 0 && w["shared"].as_f64().unwrap() <= 12.0, &w);
        a.eq(p.errors(SKIP), vec![], "errors");
        a.check(c, format!("판 {id}: 선이 카드와 구역 제목을 지나지 않고 다른 선과 겹쳐 달리지 않는다"));
    }

    // 카드 126개에 연결 60개인 판은 선이 다닐 길이 모자라 겹쳐 달릴 수 있다. 실제로 없는 규모라 카드와 제목을 지나지 않는 것까지만 본다.
    {
        let (mut p, s) = open(b, fx, 200, View::new(1920, 1080));
        let mut a = Asserts::default();
        let w = wires(&mut p, &s);
        a.ok(w["lines"] == w["want"] && w["cards"] == 0 && w["heads"] == 0, &w);
        a.eq(p.errors(SKIP), vec![], "errors");
        a.check(c, "가장 빽빽한 판도 선이 카드와 구역 제목을 지나지 않는다");
    }

    for (width, height, least) in [(1920, 1080, 90), (1080, 1920, 60), (1280, 800, 60)] {
        let (mut p, _) = open(b, fx, 20, View::new(width, height));
        let t = p.eval(TIDY);
        let ok =
            t["zoom"].as_i64().unwrap_or(0) >= least && t["over"].as_f64().unwrap() <= 0.0 && t["inside"] == true && t["secsApart"] == true;
        c.check_d(format!("{width}×{height}: 글이 읽히는 크기이고 페이지가 넘치지 않는다"), ok, &t);
    }

    {
        let (mut p, _) = open(b, fx, 10, View::new(1000, 800));
        let p = &mut p;
        let view = p.eval("document.querySelector('#cv').classList.contains('view')");
        p.click(&card(22));
        p.wait_for("document.querySelector('#cvbody')?.textContent === '본문 첫 줄'");
        c.check_d(
            "1000px 창에서 카드를 눌러도 본문 칸이 남는다",
            view == false && p.visible("#cvside") && p.text("#cvbody") == "본문 첫 줄",
            &view,
        );
    }

    for (width, height) in [(390, 844), (820, 1180)] {
        let name = format!("{width} 폭 터치");
        let (mut p, s) = open(b, fx, 10, View::new(width, height).phone());
        let p = &mut p;
        p.call("Emulation.setTouchEmulationEnabled", json!({"enabled": true, "maxTouchPoints": 5})); // 두 손가락 집기
        let mut a = Asserts::default();
        let m = p.eval("({ side: getComputedStyle(document.querySelector('#cvside')).display, q: getComputedStyle(document.querySelector('#cvq')).display, \
            help: getComputedStyle(document.querySelector('.cvask')).display, chk: document.querySelectorAll('[data-check]').length > 0, \
            over: document.documentElement.scrollWidth - innerWidth })");
        a.eq(m, json!({"side": "none", "q": "none", "help": "flex", "chk": true, "over": 0}), "처음");
        a.check(c, format!("{name}: 좁은 화면은 왼쪽 목록을 접고, 할 일 체크 칸과 사용법이 보인다"));

        // 배율 막대와 사용법 단추는 44px 이상이고, 사용법은 글자가 아니라 선 아이콘이다. 폰은 처음 배율이 60% 아래로 내려가지 않는다
        let mut a = Asserts::default();
        let m = p.eval("({ small: [...document.querySelectorAll('.cvzoom button')].map(x => x.getBoundingClientRect()).filter(r => r.width < 44 || r.height < 44).length, \
            icon: document.querySelectorAll('#cvhelpbtn svg use').length, text: document.querySelector('#cvhelpbtn').textContent.trim(), \
            zoom: parseInt(document.querySelector('#cvzv').textContent, 10) })");
        let n = |k: &str| m[k].as_f64().unwrap_or(-1.0);
        a.ok(n("small") == 0.0, format!("44px 보다 작은 단추 {}", m["small"]));
        a.ok(n("icon") == 1.0 && m["text"].as_str() == Some(""), format!("사용법은 아이콘 하나 {m}"));
        let least = if width < 768 { 60.0 } else { 30.0 };
        a.ok(n("zoom") >= least, format!("처음 배율 {} (최소 {least})", m["zoom"]));
        a.check(c, format!("{name}: 배율 막대는 손가락 크기이고 폰은 60% 이상으로 열린다"));

        // 체크 칸은 그림(16px × 배율)은 그대로고, 눌리는 자리만 카드 오른쪽 위 귀퉁이에서 화면 44px 다. 카드 밖으로는 나가지 않는다
        let mut a = Asserts::default();
        let m = p.eval("(() => { const k = document.querySelector('[data-check]'), c = k.closest('[data-card]'), r = k.getBoundingClientRect(), cr = c.getBoundingClientRect(), \
            z = parseInt(document.querySelector('#cvzv').textContent, 10) / 100, at = (x, y) => document.elementFromPoint(x, y); \
            return { box: Math.round(r.width / z), in: at(cr.right - 4, cr.top + 4) === k && at(cr.right - 41, cr.top + 41) === k, \
            out: at(cr.right - 48, cr.top + 20) !== k && at(cr.right - 20, cr.top + 48) !== k && at(cr.right + 3, cr.top + 20) !== k && at(cr.right - 20, cr.top - 3) !== k }; })()");
        a.eq(m, json!({"box": 16, "in": true, "out": true}), "체크 칸");
        a.check(c, format!("{name}: 카드 체크 칸은 그림 그대로, 눌리는 자리만 44px"));

        let mut a = Asserts::default();
        s.borrow_mut().went = None;
        p.tap(&card(21));
        p.wait_for("!document.querySelector('#cvside').hidden");
        p.quiet();
        let (sd, bd) = (p.rect("#cvside"), p.rect("#cvboard"));
        a.eq(s.borrow().went.clone(), None, "went");
        a.eq(s.borrow().posts.clone(), vec![], "posts");
        a.ok(sd.y > bd.y + bd.h / 3.0 && sd.w >= width as f64 - 1.0, format!("아래 칸 {sd:?} {bd:?}"));
        a.ok(p.count(&format!("{}.on", card(21))) == 1, "고른 카드");
        a.check(c, format!("{name}: 카드를 누르면 페이지를 떠나지 않고 아래 칸에서 고친다"));

        // 고른 카드는 바로 끌린다: 같은 줄 안에서 조금 옮기면 자리만 남는다
        let mut a = Asserts::default();
        clear(&s);
        let from = mid(p, &card(21));
        finger(p, from, (from.0 + 24.0, from.1 + 6.0), 0);
        a.eq(ops(&s), json!(["spot"]), "고른 카드 끌기");
        a.check(c, format!("{name}: 고른 카드는 손가락으로 바로 끌어 옮긴다"));

        // 빈 곳을 누르면 칸이 닫힌다. 고르지 않은 카드를 그냥 밀면 판이 움직이고 아무것도 저장하지 않는다
        let mut a = Asserts::default();
        let spot = p.eval(EMPTY_SPOT);
        let (ex, ey) = (spot[0].as_f64().unwrap(), spot[1].as_f64().unwrap());
        finger(p, (ex, ey), (ex, ey), 0);
        a.ok(!p.visible("#cvside"), "빈 곳을 누르면 칸이 닫힌다");
        clear(&s);
        let before = p.rect(&card(25));
        let from = before.center();
        finger(p, from, (from.0 - 40.0, from.1 + 30.0), 0);
        let after = p.rect(&card(25));
        a.eq(s.borrow().posts.clone(), vec![], "판 밀기는 저장 없음");
        a.ok(
            (after.x - before.x + 40.0).abs() < 3.0 && (after.y - before.y - 30.0).abs() < 3.0,
            format!("판이 따라 움직임 {before:?} {after:?}"),
        );
        a.check(c, format!("{name}: 고르지 않은 카드 위에서 밀면 판이 움직인다"));

        // 길게 누른 뒤 끌면 고르지 않은 카드도 든다
        let mut a = Asserts::default();
        clear(&s);
        let from = mid(p, &card(25));
        finger(p, from, (from.0 + 20.0, from.1 + 6.0), 600);
        a.eq(ops(&s), json!(["spot"]), "길게 눌러 끌기");
        a.check(c, format!("{name}: 길게 누르면 카드를 들어 옮긴다"));

        // 두 손가락으로 벌리면 커지고 판은 그대로다
        let mut a = Asserts::default();
        clear(&s);
        let zoom = |p: &mut Page| p.eval("parseInt(document.querySelector('#cvzv').textContent)").as_i64().unwrap();
        let z0 = zoom(p);
        let bd = p.rect("#cvboard");
        let (cx, cy) = (bd.x + bd.w / 2.0, bd.y + bd.h / 2.0);
        touch(p, "touchStart", &[(cx - 30.0, cy), (cx + 30.0, cy)]);
        for k in 1..=6 {
            let d = 30.0 + 15.0 * k as f64;
            touch(p, "touchMove", &[(cx - d, cy), (cx + d, cy)]);
        }
        touch(p, "touchEnd", &[]);
        p.quiet();
        let z1 = zoom(p);
        a.ok(z1 > z0 + 30, format!("{z0}% -> {z1}%"));
        a.eq(s.borrow().posts.clone(), vec![], "posts");
        a.ok(!p.visible("#cvside") && !p.visible("#cvnewbox"), "집기는 누르기로 세지 않는다");
        a.check(c, format!("{name}: 두 손가락으로 벌리면 판이 커진다"));

        // 빈 곳을 두 번 누르면 새 메모 칸이 열리고 판 밖으로 나가지 않는다
        let mut a = Asserts::default();
        p.click("#cvzf");
        p.quiet();
        let spot = p.eval(EMPTY_SPOT);
        let (ex, ey) = (spot[0].as_f64().unwrap(), spot[1].as_f64().unwrap());
        finger(p, (ex, ey), (ex, ey), 0);
        finger(p, (ex, ey), (ex, ey), 0);
        a.ok(p.visible("#cvnewbox"), "새 칸");
        let (nb, bd) = (p.rect("#cvnewbox"), p.rect("#cvboard"));
        a.ok(nb.x >= bd.x && nb.x + nb.w <= bd.x + bd.w + 0.5, format!("{nb:?} {bd:?}"));
        a.eq(p.eval("document.activeElement.id"), json!("cvnew"), "글 칸에 커서");
        p.eval("document.querySelector('#cvnewbox').hidden = true");
        a.check(c, format!("{name}: 빈 곳을 두 번 누르면 그 자리에 새 메모를 쓴다"));

        // 고른 카드의 가장자리 점을 끌어 다른 카드에 놓으면 연결된다
        let mut a = Asserts::default();
        p.tap(&card(21));
        p.wait_for("!document.querySelector('#cvside').hidden");
        p.quiet();
        clear(&s);
        let dot = mid(p, &format!("{} .h.b", card(21))); // 오른쪽 점은 작게 보일 때 체크 칸과 붙어 손가락이 체크 칸으로 간다
        let to = mid(p, &card(22));
        finger(p, dot, to, 0);
        a.eq(ops(&s), json!(["link"]), "ops");
        a.eq(post(&s, "from"), json!(21), "from");
        a.eq(post(&s, "to"), json!(22), "to");
        a.check(c, format!("{name}: 고른 카드의 점을 손가락으로 끌어 연결한다"));
        a = Asserts::default();
        a.eq(p.errors(SKIP), vec![], "errors");
        a.check(c, format!("{name}: 페이지 오류 없음"));
    }
    {
        // 화이트보드: 위 생각 공간, 아래 움직이는 줄. 놓은 카드는 그 자리, 새 할 일은 프로젝트 줄 끝, 오래 끝낸 일은 접힘, 조용한 줄은 「나머지」
        let (mut p, s) = open(b, fx, 30, View::new(1440, 900));
        let mut a = Asserts::default();
        let (think, lane) = (p.rect(r#".sec[data-sec="think"]"#), p.rect(r#".sec[data-lane="31"]"#));
        a.ok(think.y + think.h <= lane.y, format!("생각 공간이 줄 위 {think:?} {lane:?}"));
        let inside = p.eval(r#"(() => { const r = n => n.getBoundingClientRect(), t = r(document.querySelector('.sec[data-sec="think"]')), c = r(document.querySelector('[data-card="301"]')); return c.left >= t.left && c.right <= t.right && c.top >= t.top && c.bottom <= t.bottom; })()"#);
        a.eq(inside, json!(true), "판 자체의 메모는 생각 공간에");
        a.check(c, "화이트보드: 위는 생각 공간, 아래는 프로젝트 줄");
        let mut a = Asserts::default();
        let left = |p: &mut Page, sel: &str| p.eval(&format!("parseFloat(document.querySelector('{sel}').style.left)")).as_f64().unwrap();
        let (lx, put, fresh) = (left(&mut p, r#".sec[data-lane="31"]"#), left(&mut p, &card(302)), left(&mut p, &card(303)));
        a.eq(put - lx, 300.0, "놓은 할 일은 프로젝트 줄 왼쪽에서 300");
        a.ok(fresh > put, format!("판 밖 새 할 일은 프로젝트 줄 끝(놓은 카드 오른쪽) {fresh} > {put}"));
        // 줄 끝 카드는 판 너비에서 줄 안으로 내려가므로 (위, 왼쪽) 읽는 차례로 견준다
        let at = |p: &mut Page, id: i64| {
            p.eval(&format!("(n => [parseFloat(n.style.top), parseFloat(n.style.left)])(document.querySelector('[data-card=\"{id}\"]'))"))
        };
        let key = |v: Value| (v[0].as_f64().unwrap(), v[1].as_f64().unwrap());
        let newest = key(at(&mut p, 308));
        let older: Vec<(f64, f64)> = [303, 305, 306].iter().map(|&id| key(at(&mut p, id))).collect();
        a.ok(older.iter().all(|o| newest > *o), format!("가장 새 일이 줄 맨 끝 {newest:?} > {older:?}"));
        a.check(c, "놓은 카드는 그 자리, 판 밖 새 할 일은 프로젝트 줄 끝에 붙는다");

        let mut a = Asserts::default();
        let d = p.eval("document.querySelector('#cvpaths').innerHTML");
        a.ok(!d.as_str().unwrap_or("").contains("NaN"), "선 경로에 NaN");
        a.eq(p.errors(SKIP), vec![], "errors");
        a.check(c, "접힌 카드로 그은 선은 그리지 않고 다른 선을 망가뜨리지 않는다");

        let mut a = Asserts::default();
        let bd = p.rect("#cvboard");
        let spot = |p: &mut Page| {
            p.eval(r#"(() => { const n = document.querySelector('[data-card="302"]'); return [n.style.left, n.style.top]; })()"#)
        };
        let home = spot(&mut p);
        let from = mid(&mut p, &card(302));
        drag(&mut p, from, (bd.x + bd.w / 2.0, bd.y + bd.h - 60.0));
        a.eq(ops(&s), json!([]), "틀 밖에 놓은 ops");
        a.eq(spot(&mut p), home, "틀 밖에 놓으면 제자리");
        p.dblclick_at(bd.x + bd.w / 2.0, bd.y + bd.h - 60.0);
        a.eq(p.visible("#cvnewbox"), false, "틀 밖 두 번 누르기");
        a.check(c, "생각 공간과 줄 밖에 놓거나 두 번 누르면 아무것도 바꾸지 않는다");

        let mut a = Asserts::default();
        arr(&mut s.borrow_mut().board["cards"]).push(json!({"id": 309, "kind": "task", "title": "봇이 만든 일", "status": "todo", "day": null, "tags": [], "version": 1, "project_id": 31}));
        p.eval("document.dispatchEvent(new Event('visibilitychange'))");
        p.wait_shown(&card(309));
        a.eq(ops(&s), json!([]), "다시 받기 ops");
        a.check(c, "창으로 돌아오면 판을 다시 받아 판 밖 새 일이 보인다");
        let mut a = Asserts::default();
        a.eq(p.count(&card(304)), 0, "8일 전 끝낸 일은 접힘");
        a.ok(p.text(r#"[data-done-of="k31"]"#).contains("완료한 것 1"), "접힌 수");
        a.eq(p.count(&format!("{}.done", card(305))), 1, "어제 끝낸 일은 흐리게 제자리");
        p.click(r#"[data-done-of="k31"]"#);
        p.wait_shown(&card(304));
        a.check(c, "끝낸 지 7일 넘은 일은 줄 왼쪽 '끝낸 것 N'으로 접히고 누르면 펴진다");
        let mut a = Asserts::default();
        a.eq(p.count(r#".sec[data-lane="32"]"#), 0, "조용한 줄은 접힘");
        a.eq(p.count(&card(307)), 0, "조용한 줄의 카드도 안 보인다");
        a.ok(p.text("#cvrest").contains("나머지 1"), "나머지 수");
        p.click("#cvrest");
        p.wait_shown(r#".sec[data-lane="32"]"#);
        a.check(c, "움직이지 않는 줄은 '나머지 N'으로 접히고 누르면 줄 머리가 펴진다");
        let mut a = Asserts::default();
        a.ok(p.text(&card(306)).contains("손주 거래처"), p.text(&card(306)));
        a.eq(p.errors(SKIP), vec![], "errors");
        a.check(c, "손주의 일은 부모 줄 카드에 이름표가 붙는다");
        clear(&s);

        // 줄 아래쪽 여백에서 두 번 누르면 그 줄 프로젝트에 쓴다. 「할 일」을 고르면 날짜를 같이 정한다
        let mut a = Asserts::default();
        let (bd, l) = (p.rect("#cvboard"), p.rect(r#".sec[data-lane="31"]"#));
        p.dblclick_at((l.x + l.w).min(bd.x + bd.w) - 30.0, l.y + l.h - 6.0);
        p.click(r#"[data-newkind="task"]"#);
        a.eq(p.text("#cvnewto"), "'바쁜 거래처'에 할 일로 저장돼요".to_owned(), "#cvnewto");
        p.eval("(() => { const d = document.querySelector('#cvnewday'); d.value = '2026-11-20'; d.dispatchEvent(new Event('input', { bubbles: true })); })()"); // 날짜 고르개는 글자 입력이 아니라 값으로 넣는다
        p.click("#cvnew");
        p.type_text("판에서 쓴 할 일");
        p.press("Enter");
        p.quiet();
        a.eq(ops(&s), json!(["add", "spot"]), "ops");
        a.eq(
            [post(&s, "project_id"), post(&s, "day"), post(&s, "title")],
            [json!(31), json!("2026-11-20"), json!("판에서 쓴 할 일")],
            "add",
        );
        let spots = s.borrow().posts.get(1).map_or(Value::Null, |x| x["spots"].clone());
        a.ok(spots.as_object().is_some_and(|o| o.len() == 1), &spots);
        clear(&s);
        a.check(c, "줄 안에서 두 번 눌러 할 일을 고르면 날짜와 함께 그 줄 프로젝트에 쓰고 그 자리에 선다");

        let mut a = Asserts::default();
        p.click(&format!("{} [data-check]", card(302)));
        p.quiet();
        a.eq(ops(&s), json!(["done"]), "ops");
        a.eq(post(&s, "id"), json!(302), "id");
        a.eq(p.count(&format!("{}.done", card(302))), 1, "체크한 카드는 흐리게");
        p.press("Meta+z");
        p.quiet();
        a.eq(ops(&s), json!(["done", "reopen"]), "되돌린 ops");
        clear(&s);
        a.check(c, "할 일 카드의 체크 칸을 누르면 끝내고 Cmd+Z 로 되돌린다");

        let mut a = Asserts::default();
        p.press("Escape"); // 새 카드를 고르며 열린 칸을 닫고 판 전체를 다시 맞춘다
        p.click("#cvzf");
        p.quiet();
        let (from, to) = (mid(&mut p, &card(301)), {
            let l = p.rect(r#".sec[data-lane="31"]"#);
            (l.x + 60.0, l.y + l.h - 20.0)
        });
        drag(&mut p, from, to);
        a.eq(ops(&s), json!([]), "묻기 전 ops");
        a.ok(p.text("#cvtoast").contains("바쁜 거래처"), p.text("#cvtoast"));
        p.click("#cvyes");
        p.quiet();
        a.eq(post(&s, "project_id"), json!(31), "project_id"); // 메모는 버전을 읽어 와 옮긴다(iset)
        clear(&s);
        a.check(c, "생각 공간의 메모를 줄로 끌면 묻고, 옮기기를 누르면 그 줄 프로젝트가 된다");

        // 「나머지」를 펴서 조용한 줄에 쓰면 그 줄은 접어도 남는다
        let mut a = Asserts::default();
        p.press("Escape");
        for _ in 0..3 {
            p.click("#cvzo"); // 앞에서 쓴 카드로 줄이 길어져 접힌 줄이 화면 아래에 있다
        }
        p.quiet();
        let bd = p.rect("#cvboard");
        let q = p.rect(r#".sec[data-lane="32"]"#);
        p.dblclick_at(q.x + q.w.min(bd.w) / 2.0, q.y + q.h - 8.0);
        a.eq(p.text("#cvnewto"), "'조용한 거래처'에 메모로 저장돼요".to_owned(), "#cvnewto");
        p.type_text("조용한 곳 메모");
        p.press("Enter");
        p.quiet();
        a.eq(post(&s, "project_id"), json!(32), "project_id");
        a.eq(p.count(r#".sec[data-lane="32"]:not(.quiet)"#), 1, "깨어난 줄");
        a.eq(p.visible("#cvrest"), false, "접힌 줄이 없으면 '나머지'도 없다");
        a.eq(p.errors(SKIP), vec![], "errors");
        a.check(c, "접힌 프로젝트 줄에 쓰면 그 줄이 펼쳐진 줄이 된다");
    }
    {
        // 화이트보드 다듬기(#4122): 「끝낸 것」은 줄 머리 안, 두 번 눌러도 새 카드 칸이 안 열림, 펴도 수가 보임, 「나머지」는 펴도 제자리
        let (mut p, s) = open(b, fx, 30, View::new(1440, 900));
        let mut a = Asserts::default();
        let inside = p.eval(r#"(() => { const r = n => n.getBoundingClientRect(), f = r(document.querySelector('[data-done-of="k31"]')), h = r(document.querySelector('.sec[data-lane="31"] .head')); return f.top >= h.top && f.bottom <= h.bottom && f.left >= h.left && f.right <= h.right; })()"#);
        a.eq(inside, json!(true), "'끝낸 것'이 줄 머리 안");
        let f = mid(&mut p, r#"[data-done-of="k31"]"#);
        p.dblclick_at(f.0, f.1);
        p.quiet();
        a.eq(p.visible("#cvnewbox"), false, "두 번 눌러도 새 카드 칸이 안 열림");
        if p.attr(r#"[data-done-of="k31"]"#, "aria-expanded").as_deref() != Some("true") {
            p.click(r#"[data-done-of="k31"]"#);
            p.quiet();
        }
        let t = p.text(r#"[data-done-of="k31"]"#);
        a.ok(t.contains("완료한 것 1"), format!("편 뒤에도 수 {t}"));
        a.check(c, "'끝낸 것'은 줄 머리에 있고, 펴도 수가 보이며, 두 번 눌러도 새 카드 칸이 안 열린다");

        let mut a = Asserts::default();
        let before = p.rect("#cvrest");
        p.click("#cvrest");
        p.wait_shown(r#".sec[data-lane="32"]"#);
        let (after, lane) = (p.rect("#cvrest"), p.rect(r#".sec[data-lane="32"]"#));
        a.ok((after.y - before.y).abs() <= 2.0, format!("'나머지' 단추가 제자리 {before:?} {after:?}"));
        a.ok(lane.y >= after.y + after.h - 1.0, format!("펼친 줄은 단추 아래 {after:?} {lane:?}"));
        a.eq(ops(&s), json!([]), "ops");
        a.check(c, "'나머지'를 펴도 단추는 제자리이고 펼친 줄은 그 아래에 선다");
    }
    {
        // 프로젝트 판은 메모는 생각 공간, 할 일은 프로젝트 줄. 할 일을 생각 공간에 놓으면 알려 주고 제자리로
        let (mut p, s) = open(b, fx, 10, View::new(1440, 900));
        let mut a = Asserts::default();
        let spot = |p: &mut Page| {
            p.eval(r#"(() => { const n = document.querySelector('[data-card="21"]'); return [n.style.left, n.style.top]; })()"#)
        };
        let home = spot(&mut p);
        let (from, to) = (mid(&mut p, &card(21)), mid(&mut p, r#".sec[data-sec="think"] .head"#));
        drag(&mut p, from, (to.0 + 200.0, to.1 + 60.0));
        a.eq(ops(&s), json!([]), "ops");
        a.eq(spot(&mut p), home, "제자리");
        let t = p.text("#cvtoast");
        a.ok(t.contains("할 일은 프로젝트 줄"), &t);
        a.check(c, "프로젝트 판에서 할 일을 생각 공간에 놓으면 알려 주고 제자리로 돌아간다");
    }
}
