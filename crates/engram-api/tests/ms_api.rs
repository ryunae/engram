//! 원고(`/ms`). 시험 DB `rt_ms_api_*` 와 빈 포트만 쓴다.
//!
//! T: 틀과 연결 종류. A: 글 더하기. M: 옮기기와 다시 매기기. W: 글자 수. S: 장면 문맥. C: 봇 맥락 묶음. N: 스냅샷. P: 제안.
//! H: 스냅샷 없이는 적용 길이 본문을 바꾸지 못한다. R: 누가 제안하고 누가 넣었는지의 기록과 본 버전 검사.
//! D: 날짜 화면·노트 목록·노트 추이에서 가리기. F: 자유 배치 자리와 쓰기 문 미리 보기. X: 지우기와 스키마 없이 돌기.
//! O: 원고 나무 한 번에 읽기. K: 원고별 요약. G: 여러 글 한꺼번에 옮기기. Q: 원고 안 본문 찾기.
//! B: 원고 완전 삭제(066, 보관하지 않은 원고도 067).

mod common;

use std::fs::File;
use std::sync::atomic::{AtomicUsize, Ordering};

use common::{Api, Core, ids, s, start_api, strs, today_kst, with};
use engram_core::pg::lit_str;
use engram_testkit::db::{TestDb, base};
use engram_testkit::{Checks, Tmp, Value, json};

struct W<'a> {
    api: &'a Api,
    core: &'a Core<'a>,
    db: &'a TestDb,
    seq: AtomicUsize,
}

impl W<'_> {
    /// 기본 actor mybot.
    fn post(&self, path: &str, body: Value) -> (u16, Value) {
        self.api.post(path, &with(&json!({"actor": "mybot"}), body))
    }

    fn get(&self, path: &str) -> (u16, Value) {
        self.api.get(path)
    }

    /// 그릇 아래 새 글. 돌려주는 것은 id.
    fn add(&self, parent: i64, title: &str, more: Value) -> i64 {
        let n = self.seq.fetch_add(1, Ordering::SeqCst);
        let body = with(&json!({"parent": parent, "title": title, "said_by": "bot", "source_key": format!("ms-{n}")}), more);
        let (st, b) = self.post("/ms/add", body);
        assert_eq!(st, 201, "{b}");
        b["item"]["id"].as_i64().unwrap()
    }

    fn item(&self, id: i64) -> Value {
        self.get(&format!("/item?id={id}")).1
    }

    /// 사람이 직접 고친다(PUT /item). 화면처럼 전체 본문을 읽은 저장(whole_body)이다. 돌려주는 것은 새 버전.
    fn set(&self, id: i64, changes: Value) -> i64 {
        let v = self.item(id)["version"].as_i64().unwrap();
        let (st, b) =
            self.api.put("/item", &json!({"actor": "user", "id": id, "expected_version": v, "changes": changes, "whole_body": true}));
        assert_eq!(st, 200, "{b}");
        b["item"]["version"].as_i64().unwrap()
    }

    fn kids(&self, parent: i64) -> Vec<i64> {
        ids(&self.get(&format!("/ms/children?id={parent}")).1["items"])
    }

    fn count(&self, sql: &str) -> i64 {
        self.db.scalar(sql).unwrap().parse().unwrap()
    }

    fn snapshots(&self, item: i64) -> i64 {
        self.count(&format!("select count(*) from manuscript.snapshots where item_id = {item}"))
    }

    fn writer(&self) -> String {
        format!("{}, {}, 'mybot'", lit_str(&self.core.host), self.core.epoch)
    }
}

/// 원고 하나: 초고(1장[s1 s2 s3], 2장[s4])와 자료(인물, 장소).
struct Book {
    project: i64,
    draft: i64,
    ch1: i64,
    ch2: i64,
    s: [i64; 4],
    who: i64,
    place: i64,
}

fn test_types(c: &mut Checks, w: &W) {
    let before = w.get("/types");
    let first = w.post("/ms/init", json!({}));
    let again = w.post("/ms/init", json!({}));
    c.check_d(
        "T0 틀은 마이그레이션이 아니라 /ms/init 이 올린다. 두 번 불러도 같은 답이고 틀 기록은 셋뿐(원고, 원고 글, 자료집)",
        before.0 == 200
            && before.1.as_array().map(|a| a.iter().map(|t| t["name"].clone()).collect::<Vec<_>>())
                == Some(vec![json!("기억"), json!("사람"), json!("일기"), json!("장소")])
            && first
                == (
                    200,
                    json!({"types": [{"name": "원고", "kind": "project", "version": 1}, {"name": "원고 글", "kind": "note", "version": 1},
                                     {"name": "자료집", "kind": "project", "version": 1}]}),
                )
            && again == first
            && w.count("select count(*) from core.type_events where name in ('원고', '원고 글', '자료집')") == 3,
        format!("{before:?} {first:?} {again:?}"),
    );
    let (_, types) = w.get("/types");
    let frame = types.as_array().unwrap().iter().find(|t| t["name"] == "원고 글").cloned().unwrap_or_default();
    let prop = |name: &str| frame["props"].as_array().and_then(|p| p.iter().find(|x| x["name"] == name)).cloned().unwrap_or_default();
    c.check_d(
        "T1 장면 틀: 라벨·상태·포함은 선택지가 있는 select 다",
        frame["kind"] == "note"
            && ["label", "scene_status", "include", "role"]
                .iter()
                .all(|k| prop(k)["format"] == "select" && prop(k)["options"].as_array().is_some_and(|o| !o.is_empty()))
            && prop("include")["options"] == json!(["포함", "제외"])
            && prop("story_date")["format"] == "date"
            && prop("target_words")["format"] == "number",
        &frame,
    );
    let project = types.as_array().unwrap().iter().find(|t| t["name"] == "원고").cloned().unwrap_or_default();
    c.check_d(
        "T2 원고 틀은 프로젝트 틀이고 초고 목표 칸이 있다",
        project["kind"] == "project" && project["props"][0]["name"] == "draft_target",
        &project,
    );
    let kinds = w.db.rows("select name, one_per_from, from_kinds, to_kinds from core.link_kinds where name in ('in', 'bookmark', 'cast', 'setting') order by name");
    c.check_d(
        "T3 연결 종류 넷. in 은 부모 하나다",
        kinds.as_array().is_some_and(|k| k.len() == 4)
            && kinds[2] == json!({"name": "in", "one_per_from": true, "from_kinds": ["note"], "to_kinds": ["note", "project"]}),
        &kinds,
    );
}

fn test_add(c: &mut Checks, w: &W) -> Book {
    let (st, p) = w.api.post(
        "/project",
        &json!({"actor": "user", "name": "첫 소설", "subkind": "project", "type": "원고", "props": {"draft_target": 1000}, "source_key": "ms-project"}),
    );
    assert_eq!(st, 201, "{p}");
    let project = p["project"]["id"].as_i64().unwrap();
    let draft = w.add(project, "초고", json!({"role": "folder"}));
    let research = w.add(project, "자료", json!({"role": "folder", "props": {"include": "제외"}}));
    let ch1 = w.add(draft, "1장", json!({"role": "chapter"}));
    let ch2 = w.add(draft, "2장", json!({"role": "chapter"}));
    let s1 = w.add(ch1, "장면 하나", json!({"synopsis": "기차가 떠난다", "body": "기차가 떠났다.\n아무도 손을 흔들지 않았다."}));
    let s2 = w.add(ch1, "장면 둘", json!({"synopsis": "편지를 읽는다"}));
    let s3 = w.add(ch1, "장면 셋", json!({"synopsis": "역에 내린다"}));
    let s4 = w.add(ch2, "장면 넷", json!({"synopsis": "집에 닿는다"}));
    let who = w.add(research, "민서", json!({"role": "character", "body": "스물아홉. 왼손잡이."}));
    let place = w.add(research, "간이역", json!({"role": "place", "body": "하루 두 번 기차가 선다."}));
    let it = w.item(s1);
    c.check_d(
        "A1 새 글은 원고 글 틀의 노트이고 그릇의 프로젝트를 따른다. 역할 기본은 scene",
        it["kind"] == "note"
            && it["type"] == "원고 글"
            && it["project_id"] == json!(project)
            && it["props"]["role"] == "scene"
            && it["version"] == 1,
        &it,
    );
    let (_, kids) = w.get(&format!("/ms/children?id={ch1}"));
    let rows = kids["items"].as_array().cloned().unwrap_or_default();
    c.check_d(
        "A2 자식은 붙인 차례대로 n 1, 2, 3",
        ids(&kids["items"]) == [s1, s2, s3]
            && rows.iter().map(|r| r["n"].as_i64()).collect::<Vec<_>>() == [Some(1), Some(2), Some(3)]
            && rows[0]["synopsis"] == "기차가 떠난다"
            && rows[0]["words"] == 6
            && kids["parent"]["id"] == json!(ch1),
        &kids,
    );
    c.check_d("A3 원고 바로 아래는 뿌리 그릇", w.kids(project) == [draft, research] && w.kids(draft) == [ch1, ch2], w.kids(project).len());
    let again = json!({"parent": ch1, "title": "장면 셋", "said_by": "bot", "source_key": "ms-6", "synopsis": "역에 내린다"});
    let (st, b) = w.post("/ms/add", again);
    c.check_d(
        "A4 같은 키로 다시 보내면 200 replayed, 글도 연결도 늘지 않는다",
        st == 200 && b["replayed"] == true && w.kids(ch1) == [s1, s2, s3],
        &b,
    );
    let before = w.count("select count(*) from core.items");
    let bad = [
        w.post("/ms/add", json!({"parent": ch1, "title": "x", "said_by": "bot", "source_key": "bad-1", "props": {"label": "없는 라벨"}})),
        w.post("/ms/add", json!({"parent": ch1, "title": "x", "said_by": "bot", "source_key": "bad-2", "props": {"include": true}})),
        w.post(
            "/ms/add",
            json!({"parent": ch1, "title": "x", "said_by": "bot", "source_key": "bad-3", "props": {"labels": [{"name": "a"}]}}),
        ),
    ];
    c.check_d(
        "A5 틀에 없는 라벨, 참·거짓 include, 객체 목록은 400 invalid_props 이고 아무것도 안 남는다",
        bad.iter().all(|(st, b)| *st == 400 && b["error"] == "invalid_props") && w.count("select count(*) from core.items") == before,
        format!("{bad:?}"),
    );
    let (st, b) = w.post("/ms/add", json!({"parent": 99999999, "title": "x", "said_by": "bot", "source_key": "bad-4"}));
    let (st2, _) = w.post("/ms/add", json!({"parent": ch1, "title": "x", "source_key": "bad-5"}));
    c.check_d("A6 없는 그릇은 404, said_by 없으면 400", st == 404 && st2 == 400, &b);
    let (st, b) =
        w.post("/ms/add", json!({"parent": ch1, "title": "x", "said_by": "bot", "source_key": "bad-6", "body": "password = hunter22"}));
    c.check_d("A7 비밀값으로 보이는 본문은 422", st == 422 && b["error"] == "secret", &b);
    Book { project, draft, ch1, ch2, s: [s1, s2, s3, s4], who, place }
}

fn test_move(c: &mut Checks, w: &W, k: &Book) {
    let [s1, s2, s3, s4] = k.s;
    let events = || w.count("select count(*) from core.link_events where kind = 'in'");
    let before = events();
    let (st, b) = w.post("/ms/move", json!({"id": s3, "parent": k.ch1, "before": s1}));
    c.check_d(
        "M1 형제 앞으로 옮기면 그 글 하나만 다시 잇는다(연결 기록 두 줄)",
        st == 200 && w.kids(k.ch1) == [s3, s1, s2] && b["pos"] == 1 && events() == before + 2,
        &b,
    );
    let (st, b) = w.post("/ms/move", json!({"id": s3, "parent": k.ch1, "before": s2}));
    c.check_d("M2 두 형제 사이는 가운데 n", st == 200 && w.kids(k.ch1) == [s1, s3, s2] && b["n"].as_f64() == Some(1.5), &b);
    let same = events();
    let (st, _) = w.post("/ms/move", json!({"id": s3, "parent": k.ch1, "before": s2}));
    c.check("M3 이미 그 자리면 연결 기록이 늘지 않는다", st == 200 && events() == same);
    let (st, b) = w.post("/ms/move", json!({"id": s3, "parent": k.ch2}));
    c.check_d("M4 다른 그릇으로 옮기면 그 그릇 맨 뒤", st == 200 && w.kids(k.ch1) == [s1, s2] && w.kids(k.ch2) == [s4, s3], &b);
    let (st, b) = w.post("/ms/move", json!({"id": k.ch1, "parent": s1}));
    c.check_d(
        "M5 자기 아래로 옮기면 409 link_cycle, 있던 자리 그대로",
        st == 409 && b["error"] == "link_cycle" && w.kids(k.draft) == [k.ch1, k.ch2],
        &b,
    );
    let (st, b) = w.post("/ms/move", json!({"id": s1, "parent": k.ch1, "before": s4}));
    c.check_d("M6 그 그릇의 형제가 아닌 before 는 400", st == 400 && b["error"] == "invalid_change" && w.kids(k.ch1) == [s1, s2], &b);
    let (st, b) = w.post("/link", json!({"from": s1, "to": k.ch2, "kind": "in"}));
    c.check_d("M7 부모는 하나: 이미 그릇이 있는 글을 link 로 또 이으면 409 parent_exists", st == 409 && b["error"] == "parent_exists", &b);
    let (st, b) = w.post("/ms/renumber", json!({"parent": k.ch2, "order": [s3, s4]}));
    let ns: Vec<_> = b["items"].as_array().map(|a| a.iter().map(|r| r["n"].as_i64()).collect()).unwrap_or_default();
    c.check_d("M8 다시 매기면 준 차례대로 1, 2", st == 200 && ids(&b["items"]) == [s3, s4] && ns == [Some(1), Some(2)], &b);
    let (st, b) = w.post("/ms/renumber", json!({"parent": k.ch2, "order": [s3]}));
    c.check_d("M9 자식 전부가 아닌 차례는 400", st == 400 && b["error"] == "invalid_change", &b);
    // 뒤 시험을 위해 처음 모양으로: 1장[s1 s2 s3], 2장[s4]
    w.post("/ms/move", json!({"id": s3, "parent": k.ch1}));
    c.check("M10 되돌려 놓은 나무", w.kids(k.ch1) == [s1, s2, s3] && w.kids(k.ch2) == [s4]);
}

fn test_words(c: &mut Checks, w: &W, k: &Book) {
    let [_, s2, s3, s4] = k.s;
    w.set(s2, json!({"body": "편지는 짧았다", "props": {"role": "scene", "synopsis": "편지를 읽는다", "target_words": 500}}));
    w.set(s3, json!({"body": "하나 둘 셋 넷"}));
    w.set(s4, json!({"body": "집 이다"}));
    let words = |id: i64| w.get(&format!("/ms/words?id={id}")).1;
    let (one, ch1, draft, project) = (words(s2), words(k.ch1), words(k.draft), words(k.project));
    c.check_d("W1 장면: 자기 글자 수와 목표", one["words"] == 2 && one["chars"] == 6 && one["target"] == 500, &one);
    c.check_d("W2 장: 아래 장면의 합", ch1["words"] == 0 && ch1["total_words"] == 12 && ch1["docs"] == 3, &ch1);
    c.check_d("W3 초고: 장들의 합", draft["total_words"] == 14, &draft);
    c.check_d("W4 원고: 제외한 자료는 빼고, 초고 목표가 붙는다", project["total_words"] == 14 && project["target"] == 1000, &project);
    w.set(s3, json!({"props": {"role": "scene", "synopsis": "역에 내린다", "include": "제외"}}));
    w.set(s4, json!({"status": "cancelled"}));
    c.check_d("W5 제외한 장면과 취소한 장면은 합에서 빠진다", words(k.draft)["total_words"] == 8, words(k.draft));
    w.set(s3, json!({"props": {"role": "scene", "synopsis": "역에 내린다"}}));
    w.set(s4, json!({"status": "active"}));
    c.check("W6 없는 글은 404", w.get("/ms/words?id=99999999").0 == 404);
}

fn test_scene(c: &mut Checks, w: &W, k: &Book) {
    let [s1, s2, s3, s4] = k.s;
    w.set(s3, json!({"tags": ["겨울"], "props": {"role": "scene", "synopsis": "역에 내린다", "pov": "민서", "label": "파랑", "scene_status": "초고", "notes": "눈 묘사 보강"}}));
    let cast = w.post("/link", json!({"from": s3, "to": k.who, "kind": "cast"}));
    let setting = w.post("/link", json!({"from": s3, "to": k.place, "kind": "setting"}));
    let mark = w.post("/link", json!({"from": s3, "to": k.who, "kind": "bookmark"}));
    c.check_d(
        "S1 cast·setting·bookmark 를 link 로 잇는다",
        cast.0 == 200 && setting.0 == 200 && mark.0 == 200,
        format!("{cast:?} {setting:?} {mark:?}"),
    );
    let (st, b) = w.get(&format!("/ms/scene?id={s3}"));
    let sheets = b["sheets"].as_array().cloned().unwrap_or_default();
    c.check_d(
        "S2 한 번에: 본문, 칸, 태그, 글자 수, 그릇 안 자리",
        st == 200
            && b["item"]["body"] == "하나 둘 셋 넷"
            && b["item"]["props"]["pov"] == "민서"
            && b["item"]["props"]["label"] == "파랑"
            && b["item"]["tags"] == json!(["겨울"])
            && b["item"]["body_parts"] == 1
            && b["count"]["words"] == 4
            && b["parent"]["id"] == json!(k.ch1)
            && b["parent"]["pos"] == 3,
        &b,
    );
    c.check_d(
        "S3 앞뒤 장면의 줄거리. 뒤는 다음 장의 첫 장면이다",
        b["prev"] == json!({"id": s2, "title": "장면 둘", "synopsis": "편지를 읽는다"})
            && b["next"]["id"] == json!(s4)
            && b["next"]["synopsis"] == "집에 닿는다",
        format!("{} {}", b["prev"], b["next"]),
    );
    c.check_d(
        "S4 이은 인물·장소 시트의 본문과 참조",
        sheets.len() == 2
            && sheets[0]["kind"] == "cast"
            && sheets[0]["body"] == "스물아홉. 왼손잡이."
            && sheets[1]["kind"] == "setting"
            && sheets[1]["role"] == "place"
            && b["bookmarks"][0]["id"] == json!(k.who),
        &b["sheets"],
    );
    let first = w.get(&format!("/ms/scene?id={s1}")).1;
    c.check_d("S5 첫 장면은 앞이 없다", first["prev"].is_null() && first["next"]["id"] == json!(s2), &first["prev"]);
    let plain = w.core.capture(&json!([{"kind": "note", "title": "그냥 노트"}]), "plain-note")["items"][0]["id"].as_i64().unwrap();
    let (st, b) = w.get(&format!("/ms/scene?id={plain}"));
    c.check_d(
        "S6 원고 글이 아니면 400 not_manuscript, 없으면 404",
        st == 400 && b["error"] == "not_manuscript" && w.get("/ms/scene?id=99999999").0 == 404,
        &b,
    );
    let long = "가".repeat(9000);
    let v = w.set(s4, json!({"body": long}));
    let (_, b) = w.get(&format!("/ms/scene?id={s4}&part=2"));
    c.check_d(
        "S7 긴 본문은 get 처럼 쪽으로 나뉜다",
        b["item"]["body_parts"] == 2 && b["item"]["body_part"] == 2 && b["item"]["version"] == json!(v),
        &b["item"]["body_parts"],
    );
    w.set(s4, json!({"body": "집 이다"}));
}

/// 맥락 묶음(`/ms/context`). 다른 시험과 섞이지 않게 원고를 따로 만든다: 자료(제외)[등대지기], 1부[e1 e2], 2부[e3 e4 e5].
fn test_context(c: &mut Checks, w: &W) {
    let project = |name: &str, key: &str, props: Value| {
        let body = json!({"actor": "user", "name": name, "subkind": "project", "type": "원고", "props": props, "source_key": key});
        let (st, p) = w.api.post("/project", &body);
        assert_eq!(st, 201, "{p}");
        p["project"]["id"].as_i64().unwrap()
    };
    let book = project("둘째 소설", "ctx-project", json!({"notes": "일인칭 현재형."}));
    // 자료 폴더가 바인더에서 맨 앞이다. 세지 않는 그릇이라 arcs 에 나오면 안 된다
    let refs = w.add(book, "자료", json!({"role": "folder", "synopsis": "자료 모음", "props": {"include": "제외"}}));
    let part1 = w.add(book, "1부", json!({"role": "folder", "synopsis": "섬에 닿는다"}));
    let part2 = w.add(book, "2부", json!({"role": "folder", "synopsis": "등대를 고친다"}));
    let far = "등대 불빛이 멀리서 깜박였다.";
    let e1 = w.add(part1, "1화", json!({"synopsis": "배를 탄다", "body": far, "text": far}));
    let e2 = w.add(part1, "2화", json!({"synopsis": "섬에 내린다", "body": "선착장은 비어 있었다."}));
    let e3 = w.add(part2, "3화", json!({"synopsis": "계단을 오른다", "body": "계단은 백 개였다."}));
    let prev_body = format!("{}문 앞에 섰다.", "가".repeat(2000));
    let e4 = w.add(part2, "4화", json!({"synopsis": "문을 두드린다", "body": prev_body}));
    let e5 =
        w.add(part2, "5화", json!({"synopsis": "등대 불빛", "body": "이번 본문", "props": {"notes": "바람 묘사", "target_words": 500}}));
    let sheet_body = format!("예순둘. 말이 없다.\n{}", "긴 설정 ".repeat(400) + "끝");
    let keeper = w.add(refs, "등대지기", json!({"role": "character", "body": sheet_body}));
    let linked = w.post("/link", json!({"from": e5, "to": keeper, "kind": "cast"})).0 == 200
        && w.post("/link", json!({"from": e5, "to": keeper, "kind": "bookmark"})).0 == 200;
    // 다른 원고의 글과 원고 글이 아닌 노트. 같은 낱말이 든 원문이 있다
    let other = project("셋째 소설", "ctx-project-other", json!({}));
    let stray = w.add(other, "남의 1화", json!({"synopsis": "남의 등대", "body": far, "text": far}));
    let plain =
        w.core.capture_as(&json!([{"kind": "note", "title": "등대 메모", "body": far}]), "ctx-plain", far, "user", None, "mybot")["items"]
            [0]["id"]
            .as_i64()
            .unwrap();

    let ctx = |id: i64, more: &str| w.get(&format!("/ms/context?id={id}{more}"));
    let section =
        |b: &Value, key: &str| b["sections"].as_array().and_then(|a| a.iter().find(|s| s["key"] == key)).cloned().unwrap_or_default();
    let keys = |b: &Value| -> Vec<String> {
        b["sections"].as_array().map(|a| a.iter().map(|s| s["key"].as_str().unwrap_or("").to_owned()).collect()).unwrap_or_default()
    };
    let sum = |b: &Value| b["sections"].as_array().map(|a| a.iter().map(|s| s["chars"].as_i64().unwrap_or(0)).sum::<i64>()).unwrap_or(-1);

    let (st, b) = ctx(e5, "");
    c.check_d(
        "C1 일을 안 주면 draft: 여덟 구역이 정해진 순서로 오고, 예산 24000 안이며 글자 수는 구역의 합",
        linked
            && st == 200
            && keys(&b) == ["book", "arcs", "sheets", "state", "threads", "recent", "past", "now"]
            && b["job"] == "draft"
            && b["budget"] == 24000
            && b["id"] == json!(e5)
            && b["version"] == w.item(e5)["version"]
            && b["chars"].as_i64() == Some(sum(&b))
            && b["sections"].as_array().is_some_and(|a| a.iter().all(|s| s["cut"] == false)),
        &b,
    );
    let (bk, arcs, sheets) = (section(&b, "book"), section(&b, "arcs"), section(&b, "sheets"));
    c.check_d(
        "C2 book 은 원고의 notes, arcs 는 앞 그릇과 위 그릇의 줄거리(제외한 자료 폴더는 없다), sheets 는 이은 글 본문을 한 번만",
        ids(&bk["items"]) == [book]
            && bk["items"][0]["text"] == "일인칭 현재형."
            && ids(&arcs["items"]) == [part1, part2]
            && arcs["items"][0]["above"] == false
            && arcs["items"][1]["above"] == true
            && arcs["items"][1]["text"] == "등대를 고친다"
            && ids(&sheets["items"]) == [keeper]
            && sheets["items"][0]["link"] == "cast"
            && sheets["items"][0]["text"] == json!(sheet_body),
        format!("{bk} {arcs} {}", sheets["chars"]),
    );
    let (recent, now) = (section(&b, "recent"), section(&b, "now"));
    let tail: String = prev_body.chars().skip(prev_body.chars().count() - 1500).collect();
    c.check_d(
        "C3 recent 는 장이 달라도 앞 글 셋의 줄거리, 바로 앞 글만 본문 끝 1,500자. state 와 threads 는 빈 자리",
        ids(&recent["items"]) == [e2, e3, e4]
            && recent["items"][0]["text"] == "섬에 내린다"
            && recent["items"][0].get("tail").is_none()
            && recent["items"][2]["tail"] == json!(tail)
            && section(&b, "state")["items"] == json!([])
            && section(&b, "threads")["items"] == json!([]),
        &recent["items"][0],
    );
    c.check_d(
        "C4 now 는 이 글의 본문·줄거리·노트·목표",
        ids(&now["items"]) == [e5]
            && now["items"][0]["text"] == "이번 본문"
            && now["items"][0]["synopsis"] == "등대 불빛"
            && now["items"][0]["notes"] == "바람 묘사"
            && now["items"][0]["target_words"] == 500
            && now["chars"] == 2 + 5 + 5 + 5,
        &now,
    );
    let past = section(&b, "past");
    c.check_d(
        "C5 past 는 줄거리로 찾은 같은 원고의 글만: 다른 원고의 글, 그냥 노트, 이 글, recent·sheets 에 든 글은 없다. 모델이 없으면 keyword_only",
        ids(&past["items"]) == [e1]
            && past["items"][0]["text"] == far
            && past["items"][0]["version"] == w.item(e1)["version"]
            && ![stray, plain, e5, e4, keeper].iter().any(|x| ids(&past["items"]).contains(x))
            && b["search"] == "keyword_only",
        format!("{past} {}", b["search"]),
    );

    let jobs = [
        ("polish", 8000, vec!["book", "now"]),
        ("check", 30000, vec!["book", "sheets", "state", "threads", "past", "now"]),
        ("digest", 12000, vec!["sheets", "state", "threads", "now"]),
    ];
    let got: Vec<(u16, Value)> = jobs.iter().map(|(j, _, _)| ctx(e5, &format!("&job={j}"))).collect();
    c.check_d(
        "C6 일마다 받는 구역과 기본 예산이 다르다. digest 의 sheets 는 제목만, past 가 없는 일은 search 가 없다",
        jobs.iter()
            .zip(&got)
            .all(|((j, budget, want), (st, b))| *st == 200 && b["job"] == *j && b["budget"] == *budget && keys(b) == *want)
            && section(&got[2].1, "sheets")["items"][0]["text"] == ""
            && section(&got[2].1, "sheets")["chars"] == 4
            && got[0].1.get("search").is_none()
            && got[1].1["search"] == "keyword_only",
        format!("{:?}", got.iter().map(|(st, b)| (*st, keys(b), b["budget"].clone())).collect::<Vec<_>>()),
    );

    // 3000자: past 몫 750 을 뺀 2250 을 넘으니 sheets 만 첫 문단으로 줄인다
    let (st, b) = ctx(e5, "&budget=3000");
    let (sheets, arcs, recent) = (section(&b, "sheets"), section(&b, "arcs"), section(&b, "recent"));
    c.check_d(
        "C7 예산을 넘으면 먼저 sheets 를 첫 문단으로 줄인다. 그걸로 들어가면 arcs 와 recent 는 그대로다",
        st == 200
            && sheets["cut"] == true
            && sheets["items"][0]["text"] == "예순둘. 말이 없다."
            && arcs["cut"] == false
            && ids(&arcs["items"]) == [part1, part2]
            && recent["cut"] == false
            && recent["items"][2]["tail"] == json!(tail)
            && b["chars"].as_i64().is_some_and(|n| n <= 3000 && n == sum(&b)),
        format!("{} {} {} {}", b["chars"], sheets, arcs["cut"], recent["cut"]),
    );
    // 1000자: sheets, arcs(위 그릇만), recent 의 꼬리 순으로 줄인다. book 과 now 는 그대로다
    let (st, b) = ctx(e5, "&budget=1000");
    let (sheets, arcs, recent, past) = (section(&b, "sheets"), section(&b, "arcs"), section(&b, "recent"), section(&b, "past"));
    let short = recent["items"][2]["tail"].as_str().map_or(0, |t| t.chars().count());
    c.check_d(
        "C8 그래도 넘으면 arcs 는 위 그릇만 남기고, 그래도 넘으면 recent 의 본문 꼬리를 줄인다. book 과 now 는 자르지 않는다",
        st == 200
            && sheets["cut"] == true
            && arcs["cut"] == true
            && ids(&arcs["items"]) == [part2]
            && recent["cut"] == true
            && short > 0
            && short < 1500
            && tail.ends_with(recent["items"][2]["tail"].as_str().unwrap_or("x"))
            && section(&b, "book")["cut"] == false
            && section(&b, "now")["cut"] == false
            && section(&b, "now")["items"][0]["text"] == "이번 본문"
            && b["chars"].as_i64().is_some_and(|n| n <= 1000 && n == sum(&b))
            && b["chars"].as_i64() == Some(750 + past["chars"].as_i64().unwrap_or(-1)),
        format!("{} {} {} {short} {past}", b["chars"], arcs, recent["cut"]),
    );
    let first = ctx(e1, "").1;
    c.check_d(
        "C9 첫 글은 recent 가 비고 arcs 는 자기 그릇뿐이다",
        section(&first, "recent")["items"] == json!([]) && ids(&section(&first, "arcs")["items"]) == [part1],
        &first["sections"][1],
    );
    let bad = [ctx(plain, ""), ctx(99999999, ""), ctx(e5, "&job=write"), ctx(e5, "&budget=10"), ctx(e5, "&budget=abc"), ctx(book, "")];
    c.check_d(
        "C10 원고 글이 아니면 400 not_manuscript(원고 자체도), 없으면 404, 모르는 일과 범위 밖 예산은 400",
        bad[0].0 == 400
            && bad[0].1["error"] == "not_manuscript"
            && bad[1].0 == 404
            && bad[2].0 == 400
            && bad[3].0 == 400
            && bad[4].0 == 400
            && bad[5].1["error"] == "not_manuscript",
        format!("{bad:?}"),
    );
    let direct = w.core.call(&format!("select manuscript.context({e5}, 'draft', null)"));
    c.check_d(
        "C11 DB 함수만 부르면 past 는 빈 자리이고 나머지는 API 답과 같다",
        section(&direct, "past")["items"] == json!([]) && section(&direct, "recent") == section(&ctx(e5, "").1, "recent"),
        &direct["chars"],
    );
}

fn test_day_hidden(c: &mut Checks, w: &W) {
    let (st, day) = w.get(&format!("/day?date={}", today_kst()));
    let titles: Vec<&str> = day["notes"].as_array().map(|a| a.iter().filter_map(|n| n["title"].as_str()).collect()).unwrap_or_default();
    c.check_d("D1 원고 글은 그날 노트 목록에 나오지 않고 보통 노트는 나온다", st == 200 && titles == ["그냥 노트"], format!("{titles:?}"));
    let made = day["changes"].to_string().contains("장면 하나");
    c.check("D2 그날 바뀐 기록에는 남는다(누가 무엇을 만들었는지)", made);
    let titles = |v: &Value| -> Vec<String> {
        v.as_array().map(|a| a.iter().filter_map(|n| n["title"].as_str().map(str::to_owned)).collect()).unwrap_or_default()
    };
    let word = "%EC%9E%A5%EB%A9%B4"; // 장면
    let (st, list) = w.get("/items?kind=note&limit=200");
    let (_, found) = w.get(&format!("/items?kind=note&q={word}"));
    c.check_d(
        "D3 원고 글은 노트 목록과 그 수, 노트 찾기에 나오지 않고 보통 노트는 나온다",
        st == 200 && titles(&list["items"]) == ["그냥 노트"] && list["total"] == 1 && found["total"] == 0,
        format!("{:?} {} {}", titles(&list["items"]), list["total"], found["total"]),
    );
    let (_, trend) = w.get("/trend");
    c.check_d("D4 노트 추이는 원고 글을 세지 않는다", trend["notes"].as_array().and_then(|n| n.last()) == Some(&json!(1)), &trend["notes"]);
    let (_, all) = w.get(&format!("/items?kind=all&q={word}"));
    c.check_d(
        "D5 낱말 찾기(kind=all)에는 원고 글이 그대로 나온다",
        titles(&all).iter().any(|t| t == "장면 하나"),
        format!("{:?}", titles(&all)),
    );
}

fn test_snapshots(c: &mut Checks, w: &W, k: &Book) {
    let s1 = k.s[0];
    let old = "기차가 떠났다.\n아무도 손을 흔들지 않았다.";
    let (st, snap) = w.post("/ms/snapshot", json!({"id": s1, "label": "초고 끝", "memo": "고치기 전"}));
    let sid = snap["id"].as_i64().unwrap_or(-1);
    c.check_d(
        "N1 스냅샷을 남긴다. 답에 본문은 없고 항목은 그대로다",
        st == 200 && snap["label"] == "초고 끝" && snap["item_version"] == 1 && snap.get("body").is_none() && w.item(s1)["version"] == 1,
        &snap,
    );
    let (_, got) = w.get(&format!("/ms/snapshot?id={sid}"));
    c.check_d("N2 스냅샷 하나는 그때 제목과 본문", got["body"] == old && got["title"] == "장면 하나" && got["memo"] == "고치기 전", &got);
    let v2 = w.set(s1, json!({"body": "기차가 떠났다.\n민서만 손을 흔들었다.\n눈이 왔다."}));
    let (st, diff) = w.get(&format!("/ms/snapshot/compare?id={sid}"));
    c.check_d(
        "N3 비교: 지금 글과 다른 줄만 조각으로",
        st == 200
            && diff["same"] == false
            && diff["pieces"] == json!([{"n": 1, "line": 2, "removed": 1, "added": 2, "before": "아무도 손을 흔들지 않았다.", "after": "민서만 손을 흔들었다.\n눈이 왔다."}])
            && diff["to"]["item_version"] == json!(v2)
            && diff["from"].get("body").is_none(),
        &diff,
    );
    c.check_d("N3b 비교의 marks 는 조각마다 하나, 줄 수가 다른 조각은 null", diff["marks"] == json!([null]), &diff);
    let (st, b) = w.post("/ms/snapshot/restore", json!({"id": sid, "expected_version": 1}));
    c.check_d(
        "N4 낡은 버전으로 되돌리면 409 version_conflict 와 지금 글, 아무것도 안 바뀐다",
        st == 409
            && b["error"] == "version_conflict"
            && b["item"]["version"] == json!(v2)
            && w.item(s1)["version"] == json!(v2)
            && w.snapshots(s1) == 1,
        &b,
    );
    let (st, b) = w.post("/ms/snapshot/restore", json!({"id": sid}));
    c.check_d("N5 expected_version 없는 되돌리기는 400", st == 400, &b);
    let (st, b) = w.post("/ms/snapshot/restore", json!({"id": sid, "expected_version": v2}));
    let kept = w
        .db
        .rows(&format!("select body, label, actor, item_version from manuscript.snapshots where item_id = {s1} order by id desc limit 1"));
    c.check_d(
        "N6 되돌리면 본문이 돌아오고, 되돌리기 전 글이 먼저 스냅샷으로 남는다",
        st == 200
            && b["item"]["body"] == old
            && b["item"]["version"] == json!(v2 + 1)
            && kept[0]["body"] == "기차가 떠났다.\n민서만 손을 흔들었다.\n눈이 왔다."
            && kept[0]["item_version"] == json!(v2)
            && kept[0]["actor"] == "mybot"
            && b["snapshot"]["id"].is_i64(),
        format!("{b} {kept}"),
    );
    let (st, b) = w.post("/ms/snapshot/restore", json!({"id": sid, "expected_version": v2 + 1}));
    c.check_d("N7 이미 같은 글이면 noop, 스냅샷도 안 늘어난다", st == 200 && b["noop"] == true && w.snapshots(s1) == 2, &b);
    let (_, list) = w.get(&format!("/ms/snapshots?id={s1}"));
    c.check_d(
        "N8 목록은 새것부터, 본문 없이",
        list.as_array().is_some_and(|a| a.len() == 2 && a[1]["id"] == json!(sid) && a[0].get("body").is_none()),
        &list,
    );
    let (_, same) = w.get(&format!("/ms/snapshot/compare?id={sid}"));
    c.check_d("N9 되돌린 뒤 비교는 같다", same["same"] == true && same["pieces"] == json!([]), &same);
    c.check("N10 없는 스냅샷은 404", w.get("/ms/snapshot?id=99999999").0 == 404 && w.get("/ms/snapshot/compare?id=99999999").0 == 404);
    // 이름 바꾸기(070)와 스냅샷끼리 비교
    let last = list[0]["id"].as_i64().unwrap_or(-1);
    let before = (w.item(s1), w.get(&format!("/ms/snapshot?id={sid}")).1);
    let (st, b) = w.post("/ms/snapshot/rename", json!({"id": sid, "label": "1차 퇴고"}));
    let after = (w.item(s1), w.get(&format!("/ms/snapshot?id={sid}")).1);
    c.check_d(
        "N11 이름만 바뀐다. 스냅샷의 본문·때·남긴 사람과 글은 그대로다",
        st == 200
            && b["label"] == "1차 퇴고"
            && b["id"] == json!(sid)
            && b.get("body").is_none()
            && after.1["label"] == "1차 퇴고"
            && after.1["body"] == before.1["body"]
            && after.1["taken_at"] == before.1["taken_at"]
            && after.1["actor"] == before.1["actor"]
            && after.0["version"] == before.0["version"]
            && w.snapshots(s1) == 2,
        format!("{b} {}", after.1),
    );
    let (st, b) = w.post("/ms/snapshot/rename", json!({"id": last}));
    let long = w.post("/ms/snapshot/rename", json!({"id": sid, "label": "가".repeat(201)}));
    let fits = w.post("/ms/snapshot/rename", json!({"id": last, "label": "가".repeat(200)}));
    c.check_d(
        "N12 이름을 비우면 이름 없는 스냅샷, 200자까지, 없는 스냅샷은 404, id 가 없으면 400",
        st == 200
            && b["label"] == ""
            && long.0 == 400
            && long.1["error"] == "invalid_change"
            && fits.0 == 200
            && w.get(&format!("/ms/snapshot?id={sid}")).1["label"] == "1차 퇴고"
            && w.post("/ms/snapshot/rename", json!({"id": 99_999_999, "label": "x"})).0 == 404
            && w.post("/ms/snapshot/rename", json!({"label": "x"})).0 == 400,
        format!("{b} {long:?}"),
    );
    let (st, two) = w.get(&format!("/ms/snapshot/compare?id={sid}&with={last}"));
    let other = w.db.scalar(&format!("select coalesce(max(id), 0) from manuscript.snapshots where item_id <> {s1}")).unwrap();
    c.check_d(
        "N13 스냅샷끼리 비교: 앞의 것이 from, 뒤의 것이 to 다. 다른 글의 스냅샷과는 404",
        st == 200
            && two["same"] == false
            && two["from"]["id"] == json!(sid)
            && two["to"]["id"] == json!(last)
            && two["to"].get("body").is_none()
            && two["pieces"] == json!([{"n": 1, "line": 2, "removed": 1, "added": 2, "before": "아무도 손을 흔들지 않았다.", "after": "민서만 손을 흔들었다.\n눈이 왔다."}])
            && (other == "0" || w.get(&format!("/ms/snapshot/compare?id={sid}&with={other}")).0 == 404),
        &two,
    );
}

fn test_proposals(c: &mut Checks, w: &W, k: &Book) {
    let s2 = k.s[1];
    let v = w.set(s2, json!({"body": "편지는 짧았다.\n민서는 두 번 읽었다.\n창밖은 어두웠다."}));
    let before = w.item(s2);
    let proposed = "편지는 놀랄 만큼 짧았다.\n민서는 두 번 읽었다.\n창밖은 어두웠다.\n기차가 속도를 줄였다.";
    let (st, b) = w.post("/ms/proposal", json!({"id": s2, "expected_version": v - 1, "text": proposed}));
    c.check_d(
        "P1 낡은 버전을 읽고 만든 제안은 409 version_conflict",
        st == 409 && b["error"] == "version_conflict" && b["item"]["version"] == json!(v),
        &b,
    );
    let (st, p) = w.post("/ms/proposal", json!({"id": s2, "expected_version": v, "text": proposed, "note": "첫 줄 다듬고 한 줄 이어 씀"}));
    let pid = p["id"].as_i64().unwrap_or(-1);
    let after = w.item(s2);
    c.check_d(
        "P2 제안을 만들어도 본문과 버전은 그대로다",
        st == 200
            && p["status"] == "open"
            && p["base_version"] == json!(v)
            && p["actor"] == "mybot"
            && after["body"] == before["body"]
            && after["version"] == json!(v),
        &p,
    );
    let (_, got) = w.get(&format!("/ms/proposal?id={pid}"));
    c.check_d(
        "P3 제안 읽기: 조각 둘, 글 전체는 full=1 일 때만",
        got["pieces"].as_array().is_some_and(|a| a.len() == 2)
            && got["pieces"][0]["after"] == "편지는 놀랄 만큼 짧았다."
            && got["pieces"][1]["after"] == "기차가 속도를 줄였다."
            && got["stale"] == false
            && got.get("proposed_text").is_none()
            && w.get(&format!("/ms/proposal?id={pid}&full=1")).1["proposed_text"] == proposed,
        &got,
    );
    c.check_d(
        "P3b 제안 읽기의 marks 는 pieces 와 같은 차례다. 첫 줄은 더한 「놀랄 만큼 」만, 새로 이은 줄은 null",
        got["marks"] == json!([{"before": [], "after": [[4, 10]]}, null]),
        &got,
    );
    let (st, b) = w.post("/ms/proposal", json!({"id": s2, "expected_version": v, "text": before["body"]}));
    c.check_d("P4 지금 글과 같은 제안은 400", st == 400 && b["error"] == "invalid_change", &b);
    let (st, b) =
        w.post("/ms/proposal", json!({"id": s2, "expected_version": v, "text": "token: ghp_abcdefghijklmnopqrstuvwxyz0123456789"}));
    c.check_d("P5 비밀값으로 보이는 제안은 422", st == 422, &b);
    let bad = [
        w.post("/ms/proposal/accept", json!({"id": pid, "pieces": [3]})),
        w.post("/ms/proposal/accept", json!({"id": pid, "pieces": []})),
        w.post("/ms/proposal/accept", json!({"id": pid, "pieces": "1"})),
    ];
    c.check_d(
        "P6 없는 조각 번호와 빈 목록은 400, 본문 그대로",
        bad.iter().all(|(st, _)| *st == 400) && w.item(s2)["version"] == json!(v),
        format!("{bad:?}"),
    );

    // 사람이 그사이 고쳤다
    let v2 = w.set(s2, json!({"body": "편지는 짧았다.\n민서는 세 번 읽었다.\n창밖은 어두웠다."}));
    let (st, b) = w.api.post("/ms/proposal/accept", &json!({"actor": "user", "id": pid}));
    c.check_d(
        "P7 글이 그사이 바뀌었으면 수락은 409 version_conflict. 본문·스냅샷·제안 모두 그대로다",
        st == 409
            && b["error"] == "version_conflict"
            && b["item"]["version"] == json!(v2)
            && w.item(s2)["body"] == "편지는 짧았다.\n민서는 세 번 읽었다.\n창밖은 어두웠다."
            && w.snapshots(s2) == 0
            && w.get(&format!("/ms/proposal?id={pid}")).1["status"] == "open"
            && w.get(&format!("/ms/proposal?id={pid}")).1["stale"] == true,
        &b,
    );
    let (st, b) = w.api.post("/ms/proposal/reject", &json!({"actor": "user", "id": pid, "note": "낡았다"}));
    c.check_d(
        "P8 거절하면 본문은 그대로고 제안은 거절로 남는다",
        st == 200 && b["status"] == "rejected" && b["decided_by"] == "user" && w.item(s2)["version"] == json!(v2),
        &b,
    );
    let (st, b) = w.api.post("/ms/proposal/accept", &json!({"actor": "user", "id": pid}));
    c.check_d(
        "P9 닫힌 제안은 수락도 거절도 409 proposal_closed",
        st == 409 && b["error"] == "proposal_closed" && w.post("/ms/proposal/reject", json!({"id": pid})).0 == 409,
        &b,
    );

    // 고른 조각만 넣기
    let now = "편지는 짧았다.\n민서는 세 번 읽었다.\n창밖은 어두웠다.";
    let proposed = "편지는 놀랄 만큼 짧았다.\n민서는 세 번 읽었다.\n창밖은 어두웠다.\n기차가 속도를 줄였다.";
    let (_, p) = w.post("/ms/proposal", json!({"id": s2, "expected_version": v2, "text": proposed}));
    let pid = p["id"].as_i64().unwrap_or(-1);
    let (st, b) = w.api.post("/ms/proposal/accept", &json!({"actor": "user", "id": pid, "pieces": [2]}));
    let snap = w.db.rows(&format!("select id, body, label, actor, item_version from manuscript.snapshots where item_id = {s2}"));
    let row = w.db.rows(&format!("select status, decided_by, snapshot_id, applied_text from manuscript.proposals where id = {pid}"));
    let merged = format!("{now}\n기차가 속도를 줄였다.");
    c.check_d(
        "P10 고른 조각만 들어간다",
        st == 200 && b["item"]["body"] == json!(merged) && b["item"]["version"] == json!(v2 + 1) && b["noop"] == false,
        &b,
    );
    c.check_d(
        "P11 넣기 전에 스냅샷이 남는다: 적용 전 본문·버전, 이름표에 제안 번호와 제안한 이름표",
        snap.as_array().is_some_and(|a| a.len() == 1)
            && snap[0]["body"] == now
            && snap[0]["item_version"] == json!(v2)
            && snap[0]["actor"] == "user"
            && snap[0]["label"] == json!(format!("제안 #{pid}(mybot) 적용 전"))
            && b["snapshot"]["id"] == snap[0]["id"],
        &snap,
    );
    c.check_d(
        "P12 제안은 수락으로 닫히고 스냅샷과 넣은 글을 가리킨다",
        row[0]["status"] == "accepted"
            && row[0]["decided_by"] == "user"
            && row[0]["snapshot_id"] == snap[0]["id"]
            && row[0]["applied_text"] == json!(merged),
        &row,
    );
    let who = w.db.scalar(&format!("select actor from core.item_events where item_id = {s2} order by version desc limit 1")).unwrap();
    c.check_d("P13 본문이 바뀐 기록의 이름표는 넣은 쪽이다", who == "user", &who);

    // 줄거리 제안
    let v3 = v2 + 1;
    let (_, p) = w.post("/ms/proposal", json!({"id": s2, "expected_version": v3, "field": "synopsis", "text": "편지를 세 번 읽는다"}));
    let (st, b) = w.api.post("/ms/proposal/accept", &json!({"actor": "user", "id": p["id"]}));
    c.check_d(
        "P14 줄거리 제안도 스냅샷 뒤에 들어가고 다른 칸은 그대로다",
        st == 200
            && p["before_chars"] == 7
            && b["item"]["props"]["synopsis"] == "편지를 세 번 읽는다"
            && b["item"]["props"]["target_words"] == 500
            && b["item"]["body"] == json!(merged)
            && w.snapshots(s2) == 2,
        &b,
    );
    let (_, list) = w.get(&format!("/ms/proposals?id={s2}"));
    let (_, open) = w.get(&format!("/ms/proposals?id={s2}&status=open"));
    c.check_d(
        "P15 목록과 상태 거르기",
        list.as_array().is_some_and(|a| a.len() == 3) && open == json!([]) && w.get(&format!("/ms/proposals?id={s2}&status=x")).0 == 400,
        &list,
    );
    let (st, b) = w.post("/ms/proposal", json!({"id": s2, "expected_version": v3 + 1, "field": "title", "text": "x"}));
    c.check_d("P16 body·synopsis 밖의 칸은 400", st == 400, &b);
}

/// 적용 길(`manuscript.apply`)은 지금 본문·버전을 담은 스냅샷이 있어야만 본문을 바꾼다.
fn test_apply_needs_snapshot(c: &mut Checks, w: &W, k: &Book) {
    let s3 = k.s[2];
    let it = w.item(s3);
    let (v, body) = (it["version"].as_i64().unwrap(), it["body"].clone());
    let apply = |snap: &str| w.db.scalar(&format!("select manuscript.apply({}, {s3}, {v}, 'body', '덮어쓴 글', {snap})", w.writer()));
    let refused = |r: Result<String, engram_core::pg::PgFail>| r == Err(engram_core::pg::PgFail::Reject("snapshot_required".into()));
    c.check("H1 스냅샷 없이 바로 덮는 적용은 snapshot_required 로 거절된다", refused(apply("null")) && refused(apply("99999999")));
    let other = w.db.scalar(&format!("select id from manuscript.snapshots where item_id = {} limit 1", k.s[0])).unwrap();
    c.check("H2 다른 글의 스냅샷으로는 안 된다", refused(apply(&other)));
    let (_, snap) = w.post("/ms/snapshot", json!({"id": s3}));
    let v2 = w.set(s3, json!({"body": "하나 둘 셋 넷 다섯"}));
    let stale = w.db.scalar(&format!("select manuscript.apply({}, {s3}, {v2}, 'body', '덮어쓴 글', {})", w.writer(), snap["id"]));
    c.check("H3 옛 버전의 스냅샷으로도 안 된다", refused(stale));
    let now = w.item(s3);
    c.check_d(
        "H4 거절된 적용은 본문도 버전도 바꾸지 않았다",
        now["body"] == "하나 둘 셋 넷 다섯" && now["version"] == json!(v2) && body == "하나 둘 셋 넷",
        &now,
    );
    let (_, p) = w.post("/ms/proposal", json!({"id": s3, "expected_version": v2, "text": "제안 글"}));
    let forced = w.db.run(&format!("update manuscript.proposals set status = 'accepted', decided_by = 'mybot' where id = {}", p["id"]));
    c.check_d(
        "H5 스냅샷 없는 수락 표시는 표가 받지 않는다",
        forced.is_err() && w.get(&format!("/ms/proposal?id={}", p["id"])).1["status"] == "open",
        format!("{forced:?}"),
    );
    let paths = ["/ms/apply", "/ms/proposal/apply", "/ms/set"];
    c.check("H6 스냅샷을 건너뛰는 적용 경로는 없다", paths.iter().all(|p| w.post(p, json!({"id": s3, "text": "x"})).0 == 404));
    let (st, b) = w.post("/ms/proposal/accept", json!({"id": p["id"]}));
    let last = w.db.rows(&format!("select body, item_version from manuscript.snapshots where item_id = {s3} order by id desc limit 1"));
    c.check_d(
        "H7 봇이 수락해도 같은 길이다: 적용 전 글이 스냅샷에 있다",
        st == 200 && b["item"]["body"] == "제안 글" && last[0]["body"] == "하나 둘 셋 넷 다섯" && last[0]["item_version"] == json!(v2),
        &b,
    );
}

/// 누가 제안했고 누가 넣었는지는 제안 행(제안한 이름표, 닫은 이름표), 스냅샷(넣기 전 글과 버전), 변경 기록(넣은 이름표)이 같이 말한다.
/// 비교 화면은 사람이 본 버전을 `expected_version` 으로 같이 보낸다. 제안이 읽은 버전과 다르면 아무것도 넣지 않는다.
fn test_trail(c: &mut Checks, w: &W, k: &Book) {
    let s4 = k.s[3];
    let now = "첫 줄\n둘째 줄\n셋째 줄";
    let v = w.set(s4, json!({"body": now}));
    let (_, p) =
        w.post("/ms/proposal", json!({"id": s4, "expected_version": v, "text": "첫 줄 고침\n둘째 줄\n셋째 줄\n넷째 줄", "note": "다듬기"}));
    let pid = p["id"].as_i64().unwrap_or(-1);
    let (docs, snaps) = (w.count("select count(*) from core.documents"), w.snapshots(s4));
    let (st, b) = w.api.post("/ms/proposal/accept", &json!({"actor": "user", "id": pid, "expected_version": v - 1, "pieces": [1]}));
    c.check_d(
        "R1 넣는 쪽이 본 버전이 제안이 읽은 버전과 다르면 409 version_conflict. 본문·스냅샷·제안 모두 그대로다",
        st == 409
            && b["error"] == "version_conflict"
            && b["item"]["version"] == json!(v)
            && w.item(s4)["body"] == now
            && w.snapshots(s4) == snaps
            && w.get(&format!("/ms/proposal?id={pid}")).1["status"] == "open",
        &b,
    );
    let bad = [
        w.api.post("/ms/proposal/accept", &json!({"actor": "user", "id": pid, "expected_version": 0})),
        w.api.post("/ms/proposal/accept", &json!({"actor": "user", "id": pid, "expected_version": "1"})),
    ];
    c.check_d(
        "R2 expected_version 은 1 이상의 정수다. 아니면 400 이고 본문 그대로",
        bad.iter().all(|(st, _)| *st == 400) && w.item(s4)["version"] == json!(v),
        format!("{bad:?}"),
    );
    let (st, b) = w.api.post("/ms/proposal/accept", &json!({"actor": "user", "id": pid, "expected_version": v, "pieces": [2]}));
    let merged = format!("{now}\n넷째 줄");
    let snap = w.db.rows(&format!(
        "select id, actor, label, body, item_version from manuscript.snapshots where item_id = {s4} order by id desc limit 1"
    ));
    let row = w.db.rows(&format!("select actor, status, decided_by, snapshot_id, applied_text from manuscript.proposals where id = {pid}"));
    let ev =
        w.db.rows(&format!("select version, actor, document_id from core.item_events where item_id = {s4} order by version desc limit 1"));
    c.check_d(
        "R3 넣은 뒤의 기록: 제안한 이름표와 넣은 이름표가 따로 남고, 제안이 넣기 전 글의 스냅샷을 가리킨다",
        st == 200
            && b["item"]["body"] == json!(merged)
            && row[0]["actor"] == "mybot"
            && row[0]["status"] == "accepted"
            && row[0]["decided_by"] == "user"
            && row[0]["applied_text"] == json!(merged)
            && row[0]["snapshot_id"] == snap[0]["id"]
            && snap[0]["actor"] == "user"
            && snap[0]["label"] == json!(format!("제안 #{pid}(mybot) 적용 전"))
            && ev[0]["actor"] == "user",
        format!("{b} {row} {snap} {ev}"),
    );
    c.check_d(
        "R4 스냅샷이 먼저다: 스냅샷은 넣기 전 글과 버전을 담고, 본문은 그다음 버전 하나로 바뀌었다",
        w.snapshots(s4) == snaps + 1 && snap[0]["body"] == now && snap[0]["item_version"] == json!(v) && ev[0]["version"] == json!(v + 1),
        format!("{snap} {ev}"),
    );
    let said = w.db.scalar(&format!("select d.said_by from core.documents d join core.items i on i.document_id = d.id where i.id = {s4}"));
    c.check_d(
        "R5 넣기는 원문을 새로 남기지 않는다. 봇이 쓴 글이 사용자의 말(said_by user)로 적히지 않고, 장면의 said_by 는 만든 쪽이 적은 그대로다",
        w.count("select count(*) from core.documents") == docs && ev[0]["document_id"].is_null() && said.as_deref() == Ok("bot"),
        format!("{ev} {said:?}"),
    );
    let (st, b) = w.api.post("/ms/snapshot/restore", &json!({"actor": "user", "id": snap[0]["id"], "expected_version": v + 1}));
    c.check_d("R6 그 스냅샷으로 되돌리면 넣기 전 글이다", st == 200 && b["item"]["body"] == now, &b);
}

fn test_spots_and_check(c: &mut Checks, w: &W, k: &Book) {
    let [s1, s2, s3, s4] = k.s;
    let key = |id: i64| id.to_string();
    let v = w.item(s1)["version"].clone();
    let events = w.count("select count(*) from core.item_events");
    let (st, b) = w.post("/ms/spots", json!({"id": k.ch1, "spots": {key(s1): [12.5, 40], key(s2): [300, -8]}}));
    c.check_d(
        "F1 그릇 아래 글의 자리를 둔다. 항목 버전과 변경 기록은 그대로다",
        st == 200
            && b == json!({"holder": k.ch1, "spots": {key(s1): [12.5, 40], key(s2): [300, -8]}})
            && w.get(&format!("/ms/spots?id={}", k.ch1)).1 == b
            && w.item(s1)["version"] == v
            && w.count("select count(*) from core.item_events") == events,
        &b,
    );
    let (st, b) = w.post("/ms/spots", json!({"id": k.ch1, "spots": {key(s1): null, key(s3): [1, 2]}}));
    c.check_d("F2 준 열쇠만 바뀐다. null 은 그 자리를 지운다", st == 200 && b["spots"] == json!({key(s2): [300, -8], key(s3): [1, 2]}), &b);
    let bad = [
        w.post("/ms/spots", json!({"id": k.ch1, "spots": {key(s4): [1, 2]}})),
        w.post("/ms/spots", json!({"id": k.ch1, "spots": {key(s2): [1]}})),
        w.post("/ms/spots", json!({"id": k.ch1, "spots": {key(s2): ["1", 2]}})),
        w.post("/ms/spots", json!({"id": k.ch1, "spots": {"x": [1, 2]}})),
        w.post("/ms/spots", json!({"id": k.ch1, "spots": [1, 2]})),
    ];
    c.check_d(
        "F3 다른 그릇의 글, 수 둘이 아닌 값, 숫자가 아닌 열쇠는 받지 않고 자리는 그대로다",
        bad[..4].iter().all(|(st, b)| *st == 400 && b["error"] == "invalid_change")
            && bad[4].0 == 400
            && w.post("/ms/spots", json!({"id": 99999999, "spots": {}})).0 == 404
            && w.get(&format!("/ms/spots?id={}", k.ch1)).1["spots"] == json!({key(s2): [300, -8], key(s3): [1, 2]}),
        format!("{bad:?}"),
    );
    w.post("/ms/move", json!({"id": s3, "parent": k.ch2}));
    let away = w.get(&format!("/ms/spots?id={}", k.ch1)).1;
    w.post("/ms/move", json!({"id": s3, "parent": k.ch1}));
    c.check_d(
        "F4 다른 그릇으로 옮긴 글의 옛 자리는 내지 않는다. 돌아오면 다시 나온다",
        away["spots"] == json!({key(s2): [300, -8]})
            && w.get(&format!("/ms/spots?id={}", k.ch1)).1["spots"] == json!({key(s2): [300, -8], key(s3): [1, 2]})
            && w.kids(k.ch1) == [s1, s2, s3],
        &away,
    );
    let before = w.count("select count(*) from core.items") + w.count("select count(*) from core.documents");
    let fine = w.api.post("/ms/check", &json!({"title": "장면", "body": "역에 내렸다."}));
    let (st, b) = w.api.post("/ms/check", &json!({"title": "장면", "body": "password = hunter22"}));
    c.check_d(
        "F5 /ms/check 는 쓰기 문만 지나 본다: 깨끗한 글은 200, 비밀값으로 보이면 422, 어느 쪽도 아무것도 남기지 않는다",
        fine == (200, json!({"ok": true}))
            && st == 422
            && b == json!({"error": "secret", "rule": "password"})
            && w.count("select count(*) from core.items") + w.count("select count(*) from core.documents") == before,
        &b,
    );
}

/// 공용 자료집(065). 자기 원고 둘(일곱째·여덟째 소설)과 자료집 하나만 만들고 본다.
fn test_library(c: &mut Checks, w: &W) {
    let project = |name: &str, key: &str, typ: &str| {
        let body = json!({"actor": "user", "name": name, "subkind": "project", "type": typ, "source_key": key});
        let (st, p) = w.api.post("/project", &body);
        assert_eq!(st, 201, "{p}");
        p["project"]["id"].as_i64().unwrap()
    };
    let (moon, ash, world) = (
        project("일곱째 소설", "lib-moon", "원고"),
        project("여덟째 소설", "lib-ash", "원고"),
        project("문지기 세계", "lib-world", "자료집"),
    );
    let who = w.add(world, "서이현", json!({"role": "character", "body": "\n스물아홉. 왼손잡이.\n문 앞에서는 거짓말을 못 한다."}));
    let compass = w.add(world, "은빛 나침반", json!({"role": "item", "body": "열린 문을 가리킨다."}));
    let hall = w.add(world, "회랑 도서관", json!({"role": "place", "body": "회랑."}));
    let lamp = w.add(world, "등불", json!({"role": "place", "body": "장에 이은 것."}));
    let crown = w.add(world, "왕관", json!({"role": "lore", "body": "원고에 이은 것."}));
    let gone = w.add(world, "버린 시트", json!({"role": "character", "body": "취소한 것."}));
    w.set(gone, json!({"status": "cancelled"}));
    let ch = w.add(moon, "일곱째 1장", json!({"role": "chapter"}));
    let e1 = w.add(ch, "일곱째 1화", json!({"role": "episode", "body": "본문 여덟 글자"}));
    let old = w.add(ch, "옛 시트", json!({"role": "character", "body": "원고 안 시트"}));
    let e9 = w.add(ash, "여덟째 1화", json!({"role": "episode", "body": "재."}));
    let link = |from: i64, to: i64, kind: &str| w.post("/link", json!({"from": from, "to": to, "kind": kind}));
    let linked = [
        link(moon, world, "bookmark"),
        link(ash, world, "bookmark"),
        link(e1, who, "cast"),
        link(ch, lamp, "setting"),
        link(moon, crown, "bookmark"),
        link(moon, who, "bookmark"),
    ];
    assert!(linked.iter().all(|(st, _)| *st == 200), "{linked:?}");

    let (st, b) = w.get(&format!("/ms/library?id={e1}"));
    let shelf = &b["libraries"][0];
    let sheets = shelf["sheets"].as_array().cloned().unwrap_or_default();
    c.check_d(
        "L1 글에서 읽은 자료: 원고가 이은 자료집과 그 안 시트(바인더 순서, 취소한 시트는 없다), 같이 쓰는 다른 원고, 이 글에 이은 시트는 linked, 원고 안 시트는 local",
        st == 200
            && b["book"] == json!({"id": moon, "title": "일곱째 소설", "type": "원고"})
            && b["libraries"].as_array().is_some_and(|l| l.len() == 1)
            && shelf["id"] == world
            && shelf["books"] == json!([{"id": ash, "title": "여덟째 소설"}])
            && ids(&shelf["sheets"]) == [who, compass, hall, lamp, crown]
            && sheets[0]["linked"]["kind"] == "cast"
            && sheets[0]["summary"] == "스물아홉. 왼손잡이."
            && sheets[1]["linked"].is_null()
            && sheets[1]["role"] == "item"
            && ids(&b["local"]) == [old],
        &b,
    );
    let (by_book, by_shelf, none) =
        (w.get(&format!("/ms/library?id={ash}")).1, w.get(&format!("/ms/library?id={world}")).1, w.get("/ms/library?id=99999999"));
    c.check_d(
        "L2 원고로 읽으면 linked 는 모두 없다. 자료집 자신은 이은 자료집이 없다. 없는 id 는 404",
        ids(&by_book["libraries"][0]["sheets"]) == [who, compass, hall, lamp, crown]
            && by_book["libraries"][0]["sheets"].as_array().is_some_and(|s| s.iter().all(|x| x["linked"].is_null()))
            && by_book["libraries"][0]["books"] == json!([{"id": moon, "title": "일곱째 소설"}])
            && by_shelf["libraries"] == json!([])
            && by_shelf["local"] == json!([])
            && none.0 == 404,
        format!("{by_book} {by_shelf} {none:?}"),
    );

    let section =
        |b: &Value, key: &str| b["sections"].as_array().and_then(|a| a.iter().find(|s| s["key"] == key)).cloned().unwrap_or_default();
    let (st, ctx) = w.get(&format!("/ms/context?id={e1}&job=draft"));
    let sec = section(&ctx, "sheets");
    let rows = sec["items"].as_array().cloned().unwrap_or_default();
    let col = |k: &str| -> Vec<Value> { rows.iter().map(|r| r[k].clone()).collect() };
    c.check_d(
        "L3 맥락의 시트 구역은 네 층: 이 글에 이은 시트, 위 그릇에 이은 시트(via above), 원고에 이은 시트(via book)는 본문 전체, 자료집의 나머지는 첫 줄만(link library). 같은 시트는 앞 층 하나로만",
        st == 200
            && ids(&sec["items"]) == [who, lamp, crown, compass, hall]
            && col("link") == [json!("cast"), json!("setting"), json!("bookmark"), json!("library"), json!("library")]
            && col("via") == [Value::Null, json!("above"), json!("book"), Value::Null, Value::Null]
            && rows[0]["text"] == "\n스물아홉. 왼손잡이.\n문 앞에서는 거짓말을 못 한다."
            && rows[3]["text"] == "열린 문을 가리킨다.",
        &sec,
    );
    let digest = section(&w.get(&format!("/ms/context?id={e1}&job=digest")).1, "sheets");
    c.check_d(
        "L4 digest 는 이은 시트의 제목만 받고 자료집의 나머지는 받지 않는다",
        ids(&digest["items"]) == [who, lamp, crown] && digest["items"].as_array().is_some_and(|i| i.iter().all(|x| x["text"] == "")),
        &digest,
    );

    let (words, tree) = (w.get(&format!("/ms/words?id={moon}")).1, w.get(&format!("/ms/tree?id={moon}")).1);
    let counted = |id: i64| tree["items"].as_array().and_then(|r| r.iter().find(|x| x["id"] == id)).map(|x| x["counted"].clone());
    let shelf_tree = w.get(&format!("/ms/tree?id={world}"));
    c.check_d(
        "L5 시트는 제외 표시가 없어도 글자 수에 들지 않는다. 자료집도 나무로 읽힌다",
        words["total_chars"] == 6
            && counted(old) == Some(json!(false))
            && counted(e1) == Some(json!(true))
            && shelf_tree.0 == 200
            && shelf_tree.1["items"].as_array().is_some_and(|r| r.len() == 6),
        format!("{words} {shelf_tree:?}"),
    );
    let books = w.get("/ms/books").1;
    c.check_d(
        "L6 자료집은 원고 진행표에 나오지 않는다",
        books["items"].as_array().is_some_and(|b| b.iter().all(|x| x["id"] != world) && b.iter().any(|x| x["id"] == moon)),
        &books,
    );

    let shelve = |book: i64, shelf: i64, apply: Value| w.post("/ms/shelve", json!({"book": book, "library": shelf, "apply": apply}));
    let links_before = w.count("select count(*) from core.link_events");
    let preview = shelve(moon, world, Value::Null);
    let wrong = [
        shelve(world, world, json!(false)),
        shelve(moon, ash, json!(false)),
        shelve(moon, 99_999_999, json!(false)),
        shelve(moon, world, json!("yes")),
    ];
    let links_same = links_before == w.count("select count(*) from core.link_events");
    let done = shelve(moon, world, json!(true));
    let after = w.get(&format!("/ms/library?id={e1}")).1;
    let kept = w.get(&format!("/ms/scene?id={e1}")).1;
    c.check_d(
        "L7 옮기기: apply 없이 부르면 옮길 시트와 지금 그릇만 보여 주고 쓰지 않는다. 틀이 다르면 400, 없으면 404",
        preview == (200, json!({"book": {"id": moon, "title": "일곱째 소설"}, "library": {"id": world, "title": "문지기 세계"}, "applied": false,
                               "linked": true, "sheets": [{"id": old, "title": "옛 시트", "role": "character", "parent": {"id": ch, "title": "일곱째 1장"}}]}))
            && links_same
            && wrong[0].0 == 400
            && wrong[0].1["error"] == "not_manuscript"
            && wrong[1].1["error"] == "not_manuscript"
            && wrong[2].0 == 404
            && wrong[3].0 == 400,
        format!("{preview:?} {wrong:?}"),
    );
    c.check_d(
        "L8 apply 면 시트가 자료집 맨 뒤로 가고 원고 안에는 남지 않는다. 글에서 건 연결은 그대로다",
        done.0 == 200
            && done.1["applied"] == true
            && ids(&done.1["sheets"]) == [old]
            && ids(&after["local"]).is_empty()
            && ids(&after["libraries"][0]["sheets"]) == [who, compass, hall, lamp, crown, old]
            && kept["sheets"].as_array().is_some_and(|s| s.iter().any(|x| x["id"] == who)),
        format!("{done:?} {after}"),
    );
    let _ = e9;
}

/// 자기 원고 셋(넷째·다섯째·여섯째 소설)만 만들고 본다. 앞 시험의 글 수에 기대지 않고, 보통 노트 수를 세는 D 보다 뒤에 돈다.
fn test_outline(c: &mut Checks, w: &W) {
    let project = |name: &str, key: &str, props: Value| {
        let body = json!({"actor": "user", "name": name, "subkind": "project", "type": "원고", "props": props, "source_key": key});
        let (st, p) = w.api.post("/project", &body);
        assert_eq!(st, 201, "{p}");
        p["project"]["id"].as_i64().unwrap()
    };
    let book = project("넷째 소설", "out-project", json!({"episode_target": 10, "notes": "삼인칭 과거형."}));
    let draft = w.add(book, "넷째 초고", json!({"role": "folder"}));
    let refs = w.add(book, "넷째 자료", json!({"role": "folder", "props": {"include": "제외"}}));
    let p1 = w.add(draft, "넷째 1부", json!({"role": "chapter"}));
    let p2 = w.add(draft, "넷째 2부", json!({"role": "chapter"}));
    let ice = "쇄빙선이 얼음을 갈랐다. 쇄빙선은 멈추지 않았다.";
    let (ice_n, short_n) = (ice.chars().count() as i64, "아홉 글자뿐이다".chars().count() as i64);
    let e1 = w.add(
        p1,
        "넷째 1화",
        json!({"role": "episode", "synopsis": "출항", "body": ice, "text": ice,
               "props": {"episode_no": 1, "scene_status": "초고", "label": "파랑", "pov": "선장", "place": "갑판", "published_at": "2026-11-01"}}),
    );
    let e2 = w.add(
        p1,
        "넷째 2화",
        json!({"role": "episode", "body": "짧다", "props": {"episode_no": 2, "scene_status": "구상", "target_chars": 2}}),
    );
    // 3화는 진행 상태가 없다(by_status 의 빈 이름)
    let e3 = w.add(p2, "넷째 3화", json!({"role": "episode", "body": "아홉 글자뿐이다"}));
    let e4 = w.add(p2, "넷째 4화", json!({"role": "episode", "body": "버린 글", "props": {"scene_status": "완성"}}));
    let sheet = "쉰 살. 쇄빙선을 몬다.";
    let who = w.add(refs, "넷째 선장", json!({"role": "character", "body": sheet, "text": sheet}));
    let dock = w.add(refs, "넷째 항구", json!({"role": "place"}));
    let linked = w.post("/link", json!({"from": e1, "to": who, "kind": "cast"})).0 == 200
        && w.post("/link", json!({"from": e1, "to": dock, "kind": "setting"})).0 == 200;
    w.set(e4, json!({"status": "cancelled"}));
    // 세는 글 가운데 마지막으로 바뀐 글이 1화가 되게 제목을 고친다
    w.set(e1, json!({"title": "넷째 1화 출항"}));
    let empty = project("다섯째 소설", "out-project-empty", json!({}));
    // 다른 원고의 글과 원고 글이 아닌 노트. 같은 낱말이 든 원문이 있다
    let other = project("여섯째 소설", "out-project-other", json!({}));
    let stray = w.add(other, "여섯째 1화", json!({"role": "episode", "body": ice, "text": ice}));
    let plain = w.core.capture_as(&json!([{"kind": "note", "title": "쇄빙선 메모", "body": ice}]), "out-plain", ice, "user", None, "mybot")
        ["items"][0]["id"]
        .as_i64()
        .unwrap();

    let (st, t) = w.get(&format!("/ms/tree?id={book}"));
    let rows = t["items"].as_array().cloned().unwrap_or_default();
    let col = |k: &str| -> Vec<Value> { rows.iter().map(|r| r[k].clone()).collect() };
    let row = |id: i64| rows.iter().find(|r| r["id"] == id).cloned().unwrap_or_default();
    c.check_d(
        "O1 나무 전체가 바인더 순서로 한 번에 온다. 원고는 root 에만 있고 깊이는 원고 바로 아래가 1, pos 는 형제 사이 자리다",
        st == 200
            && linked
            && t["root"] == json!({"id": book, "title": "넷째 소설", "version": 1})
            && ids(&t["items"]) == [draft, p1, e1, e2, p2, e3, e4, refs, who, dock]
            && col("depth") == json!([1, 2, 3, 3, 2, 3, 3, 1, 2, 2]).as_array().cloned().unwrap()
            && col("pos") == json!([1, 1, 1, 2, 2, 1, 2, 2, 1, 2]).as_array().cloned().unwrap()
            && col("parent") == json!([book, draft, p1, p1, draft, p2, p2, book, refs, refs]).as_array().cloned().unwrap(),
        format!("{st} {} {:?} {:?}", t["root"], ids(&t["items"]), col("depth")),
    );
    let (r1, r2, rp) = (row(e1), row(e2), row(p1));
    c.check_d(
        "O2 줄의 칸: 진행·라벨·시점·장소·회차·발행일·공백 포함 글자 수·목표·이은 시트. 본문은 없다. 회차 목표는 원고의 기본값을 물려받는다",
        r1["title"] == "넷째 1화 출항"
            && r1["version"] == 2
            && r1["status"] == "active"
            && r1["role"] == "episode"
            && r1["synopsis"] == "출항"
            && r1["scene_status"] == "초고"
            && r1["label"] == "파랑"
            && r1["include"].is_null()
            && r1["pov"] == "선장"
            && r1["place"] == "갑판"
            && r1["episode_no"] == 1
            && r1["chars_sp"] == ice_n
            && r1["target_chars"] == 10
            && r1["published_at"] == "2026-11-01"
            && r1["kids"] == 0
            && r1["cast"] == json!([who])
            && r1["setting"] == json!([dock])
            && r1["edited_at"].as_str().is_some_and(|s| s.starts_with("20"))
            && r1.get("body").is_none()
            && r1.as_object().is_some_and(|m| m.len() == 23)
            && r2["target_chars"] == 2
            && r2["published_at"].is_null()
            && r2["cast"] == json!([])
            && rp["kids"] == 2
            && rp["chars_sp"] == 0
            && rp["target_chars"].is_null()
            && rp["scene_status"].is_null(),
        format!("{r1} {r2} {rp}"),
    );
    c.check_d(
        "O3 제외한 그릇과 그 아래, 취소한 글은 counted 가 거짓이고 줄에는 그대로 나온다",
        col("counted") == json!([true, true, true, true, true, true, false, false, false, false]).as_array().cloned().unwrap()
            && row(e4)["status"] == "cancelled"
            && row(refs)["include"] == "제외",
        format!("{:?}", col("counted")),
    );
    let bad =
        [w.get(&format!("/ms/tree?id={e1}")), w.get("/ms/tree?id=99999999"), w.get("/ms/tree"), w.get(&format!("/ms/tree?id={plain}"))];
    c.check_d(
        "O4 원고(틀 「원고」의 프로젝트)가 아니면 400 not_manuscript, 없으면 404, id 가 없으면 400",
        bad[0].0 == 400
            && bad[0].1["error"] == "not_manuscript"
            && bad[1].0 == 404
            && bad[2].0 == 400
            && bad[3].1["error"] == "not_manuscript",
        format!("{bad:?}"),
    );

    let (st, b) = w.get("/ms/books");
    let books = b["items"].as_array().cloned().unwrap_or_default();
    let at = |id: i64| books.iter().position(|r| r["id"] == id);
    let mine = at(book).map(|k| books[k].clone()).unwrap_or_default();
    c.check_d(
        "K1 원고 요약: 회차 수, 목표를 채운 회차, 합계 글자, 진행별 글 수(회차·장면만, 장·폴더는 빼고 상태 없는 글은 빈 이름), 마지막에 고친 글. 제외·취소한 글은 세지 않는다",
        st == 200
            && mine["name"] == "넷째 소설"
            && mine["notes"] == "삼인칭 과거형."
            && mine["episodes"] == 3
            && mine["episodes_full"] == 2
            && mine["total_chars_sp"] == ice_n + 2 + short_n
            && mine["by_status"] == json!({"": 1, "구상": 1, "초고": 1})
            && mine["edited"] == json!({"id": e1, "title": "넷째 1화 출항"})
            && mine["edited_at"] == r1["edited_at"],
        &mine,
    );
    let none = at(empty).map(|k| books[k].clone()).unwrap_or_default();
    c.check_d(
        "K2 글이 없는 원고도 한 줄이고 수는 0, 고친 글은 null 이다. 최근에 고친 원고가 앞이고 고친 적 없는 원고는 뒤다",
        none["episodes"] == 0
            && none["episodes_full"] == 0
            && none["total_chars_sp"] == 0
            && none["by_status"] == json!({})
            && none["edited"].is_null()
            && none["edited_at"].is_null()
            && at(other) < at(book)
            && at(book) < at(empty),
        format!("{none} {:?} {:?} {:?}", at(other), at(book), at(empty)),
    );

    let (st, b) = w.post("/ms/move", json!({"ids": [e2, e1], "parent": p2, "before": e3}));
    c.check_d(
        "G1 여러 글을 한 번에: 준 차례가 아니라 바인더 순서로 before 앞에 들어간다",
        st == 200 && b == json!({"moved": [e1, e2]}) && w.kids(p2) == [e1, e2, e3, e4] && w.kids(p1).is_empty(),
        &b,
    );
    // 바인더 순서로 1화가 먼저 옮겨지고 그다음 「자료」가 자기 아래로 들어가려다 거절된다
    let (st, b) = w.post("/ms/move", json!({"ids": [refs, e1], "parent": who}));
    c.check_d(
        "G2 하나라도 거절되면(자기 아래로) 409 link_cycle 이고 먼저 옮긴 글까지 전부 그대로다",
        st == 409
            && b["error"] == "link_cycle"
            && w.kids(p2) == [e1, e2, e3, e4]
            && w.kids(who).is_empty()
            && w.kids(book) == [draft, refs],
        &b,
    );
    let bad = [
        w.post("/ms/move", json!({"id": e1, "ids": [e2], "parent": p1})),
        w.post("/ms/move", json!({"ids": [], "parent": p1})),
        w.post("/ms/move", json!({"ids": [e1, "x"], "parent": p1})),
        w.post("/ms/move", json!({"ids": [e1, e1], "parent": p1})),
        w.post("/ms/move", json!({"ids": [e1, e3], "parent": p2, "before": e3})),
        w.post("/ms/move", json!({"ids": [e1, 99999999], "parent": p1})),
        w.post("/ms/move", json!({"ids": (1..=201).collect::<Vec<i64>>(), "parent": p1})),
    ];
    c.check_d(
        "G3 id 와 ids 를 같이 주면 400, 빈 목록·숫자 아님·겹침·before 가 든 목록·201개는 400, 없는 글이 섞이면 404. 어느 것도 옮기지 않는다",
        bad[..5].iter().all(|r| r.0 == 400)
            && bad[3].1["error"] == "invalid_change"
            && bad[4].1["error"] == "invalid_change"
            && bad[5].0 == 404
            && bad[6].0 == 400
            && w.kids(p2) == [e1, e2, e3, e4]
            && w.kids(p1).is_empty(),
        format!("{bad:?}"),
    );
    let (st, b) = w.post("/ms/move", json!({"ids": [e4, e3], "parent": p2, "before": e1}));
    let (st1, b1) = w.post("/ms/move", json!({"ids": [e2], "parent": p1}));
    c.check_d(
        "G4 이미 그 그릇에 있는 글은 자리만 옮기고, 한 개짜리 목록도 같은 답이다",
        st == 200
            && b == json!({"moved": [e3, e4]})
            && st1 == 200
            && b1 == json!({"moved": [e2]})
            && w.kids(p2) == [e3, e4, e1]
            && w.kids(p1) == [e2],
        format!("{b} {b1}"),
    );

    let word = "%EC%87%84%EB%B9%99%EC%84%A0"; // 쇄빙선
    let (st, f) = w.get(&format!("/ms/find?id={book}&q={word}"));
    let mut got = ids(&f["items"]);
    got.sort_unstable();
    let hit = |id: i64| f["items"].as_array().and_then(|a| a.iter().find(|r| r["id"] == id)).cloned().unwrap_or_default();
    c.check_d(
        "Q1 본문 찾기는 그 원고의 원고 글만 준다(다른 원고의 글과 보통 노트는 빠진다). 글마다 낱말 둘레 글과 나온 횟수가 있다",
        st == 200
            && f["search"] == "keyword_only"
            && got == [e1, who]
            && !got.contains(&stray)
            && hit(e1)["title"] == "넷째 1화 출항"
            && hit(e1)["hits"] == 2
            && hit(e1)["text"] == ice
            && hit(who)["hits"] == 1,
        &f,
    );
    let (st, one) = w.get(&format!("/ms/find?id={book}&q={word}&limit=1"));
    c.check_d("Q2 limit 만큼만 준다", st == 200 && one["items"].as_array().is_some_and(|a| a.len() == 1), &one);
    let bad = [
        w.get(&format!("/ms/find?id={book}&q=")),
        w.get(&format!("/ms/find?id={book}")),
        w.get(&format!("/ms/find?id={e1}&q={word}")),
        w.get(&format!("/ms/find?id=99999999&q={word}")),
        w.get(&format!("/ms/find?id={book}&q=%3F")),
    ];
    c.check_d(
        "Q3 빈 q 는 400, 원고가 아니면 400 not_manuscript, 없으면 404, 물음표뿐이면 400 empty_query",
        bad[0].0 == 400
            && bad[1].0 == 400
            && bad[2].1["error"] == "not_manuscript"
            && bad[3].0 == 404
            && bad[4].0 == 400
            && bad[4].1["error"] == "empty_query",
        format!("{bad:?}"),
    );
}

/// 원고 완전 삭제(066). 보관하지 않은 원고를 바로 지운다(067). 자기 원고 둘과 자료집 하나만 만들고 본다. 지우기 스위치는 끝에 다시 닫는다.
/// 휴지통 비우기와 아래에 글이 있는 휴지통 글 지우기(069). 지우기 스위치는 앞 시험이 열어 두었다.
fn test_purge_trash(c: &mut Checks, w: &W) {
    let project = |name: &str, key: &str, typ: Value| {
        let body = with(&json!({"actor": "user", "name": name, "subkind": "project", "source_key": key}), typ);
        let (st, p) = w.api.post("/project", &body);
        assert_eq!(st, 201, "{p}");
        p["project"]["id"].as_i64().unwrap()
    };
    let (book, plain) = (project("휴지통 소설", "pt-book", json!({"type": "원고"})), project("그냥 프로젝트", "pt-plain", json!({})));
    let ch = w.add(book, "살릴 장", json!({"role": "chapter"}));
    let keep = w.add(ch, "살릴 화", json!({"role": "episode", "body": "남는다"}));
    let lone = w.add(ch, "버린 화", json!({"role": "episode", "body": "가 나 다"}));
    w.set(lone, json!({"status": "cancelled"}));
    // 버린 장 아래의 글은 자기 상태가 살아 있어도 같이 지워진다
    let gone_ch = w.add(book, "버린 장", json!({"role": "chapter"}));
    let under = w.add(gone_ch, "버린 장의 화", json!({"role": "episode", "body": "살아 있는 상태"}));
    let (st, snap) = w.post("/ms/snapshot", json!({"id": under}));
    assert_eq!(st, 200, "{snap}");
    w.set(gone_ch, json!({"status": "cancelled"}));

    let purge = |actor: &str, id: i64, more: Value| {
        w.api.post("/ms/purge-trash", &with(&json!({"actor": actor, "id": id, "reason": "시험"}), more))
    };
    let left = |id: i64| w.get(&format!("/item?id={id}")).0;
    let (st, look) = purge("user", book, json!({}));
    c.check_d(
        "T1 원고를 주면 휴지통의 글과 그 아래 글을 세어 준다(차례 순서의 제목, 공백 포함 글자 수, 스냅샷 수). 아무것도 지우지 않는다",
        st == 200
            && look["applied"] == false
            && look["inside"] == 3
            && look["snapshots"] == 1
            && look["titles"] == json!(["버린 화", "버린 장", "버린 장의 화"])
            && look["chars"].as_i64().is_some_and(|n| n >= 13)
            && look["item"]["title"] == "휴지통 소설"
            && [lone, gone_ch, under].iter().all(|id| left(*id) == 200),
        &look,
    );
    let one = purge("user", gone_ch, json!({}));
    let refused = [
        purge("mybot", book, json!({"apply": true})),
        purge("user", keep, json!({})),
        purge("user", plain, json!({})),
        purge("user", 99999999, json!({})),
        purge("user", gone_ch, json!({"apply": true, "inside": 5})),
    ];
    c.check_d(
        "T2 휴지통의 글을 주면 그 글과 아래 글만 센다. 소유자가 아니면 403, 휴지통에 없는 글은 invalid_change, 원고가 아닌 프로젝트는 not_manuscript, 없는 id 는 404, 본 수와 다르면 409 purge_changed",
        one.0 == 200
            && one.1["inside"] == 2
            && one.1["titles"] == json!(["버린 장", "버린 장의 화"])
            && refused[0].0 == 403
            && refused[1].1["error"] == "invalid_change"
            && refused[2].1["error"] == "not_manuscript"
            && refused[3].0 == 404
            && refused[4] == (409, json!({"error": "purge_changed"}))
            && left(under) == 200,
        format!("{one:?} {refused:?}"),
    );
    // 앞 시험이 스위치를 닫아 두었다. 닫혀 있으면 미리 보기만 된다
    let shut = purge("user", gone_ch, json!({"apply": true, "inside": 2}));
    w.api.post("/purge-switch", &json!({"actor": "user", "open": true}));
    let (st, b) = purge("user", gone_ch, json!({"apply": true, "inside": 2}));
    c.check_d(
        "T3 스위치가 닫혀 있으면 409 purge_closed 이고, 열고 휴지통의 장을 지우면 그 아래 글과 스냅샷까지 사라지고 다른 휴지통 글과 살아 있는 글은 남는다. 글마다 지운 기록이 남는다",
        shut == (409, json!({"error": "purge_closed"}))
            && st == 200
            && b["applied"] == true
            && b["inside"] == 2
            && [gone_ch, under].iter().all(|id| left(*id) == 404)
            && [book, ch, keep, lone].iter().all(|id| left(*id) == 200)
            && w.snapshots(under) == 0
            && w.count(&format!("select count(*) from core.purges where kind = 'item' and item_ids && array[{gone_ch}, {under}]::bigint[]")) == 2,
        &b,
    );
    let (st, b) = purge("user", book, json!({"apply": true, "inside": 1}));
    let again = purge("user", book, json!({}));
    c.check_d(
        "T4 휴지통을 비우면 남은 휴지통 글이 사라지고 원고와 살아 있는 글은 그대로다. 다시 세면 0 이다",
        st == 200
            && b["applied"] == true
            && left(lone) == 404
            && [book, ch, keep].iter().all(|id| left(*id) == 200)
            && w.kids(ch) == [keep]
            && again.0 == 200
            && again.1["inside"] == 0
            && again.1["titles"] == json!([]),
        format!("{b} {again:?}"),
    );
    w.api.post("/purge-switch", &json!({"actor": "user", "open": false}));
}

fn test_replace(c: &mut Checks, w: &W) {
    let project = |name: &str, key: &str, typ: Value| {
        let body = with(&json!({"actor": "user", "name": name, "subkind": "project", "source_key": key}), typ);
        let (st, p) = w.api.post("/project", &body);
        assert_eq!(st, 201, "{p}");
        p["project"]["id"].as_i64().unwrap()
    };
    let (book, plain) = (project("바꾸기 소설", "rp-book", json!({"type": "원고"})), project("그냥 프로젝트 둘", "rp-plain", json!({})));
    let ch = w.add(book, "1장", json!({"role": "chapter"}));
    let a = w.add(ch, "첫 화", json!({"role": "episode", "body": "민서는 걸었다. 민서가 웃었다.\n민족은 다르다. Kim 과 kim."}));
    let b = w.add(ch, "둘째 화", json!({"role": "episode", "body": "민서의 편지. 값은 \\1 이고 & 다."}));
    let quiet = w.add(ch, "셋째 화", json!({"role": "episode", "body": "아무도 없다."}));
    let big = w.add(ch, "긴 화", json!({"role": "episode", "body": format!("민서 {}", "가".repeat(40_000))}));
    let trashed = w.add(ch, "버린 화", json!({"role": "episode", "body": "민서는 버려졌다."}));
    w.set(trashed, json!({"status": "cancelled"}));
    let version = |id: i64| w.item(id)["version"].as_i64().unwrap();
    let body = |id: i64| w.item(id)["body"].as_str().unwrap_or("").to_owned();
    let find = |q: &str, more: &str| w.get(&format!("/ms/find-exact?id={book}&q={q}{more}"));

    let (st, f) = find("%EB%AF%BC%EC%84%9C", "");
    c.check_d(
        "R1 정확히 찾기: 그 말이 나온 글 전부를 차례 순서로, 횟수와 앞뒤 글을 싣는다. 휴지통의 글과 그 말이 없는 글은 없다",
        st == 200
            && ids(&f["items"]) == vec![a, b, big]
            && f["notes"] == 3
            && f["hits"] == 4
            && f["items"][0]["hits"] == 2
            && f["items"][0]["version"] == json!(version(a))
            && f["items"][0]["spots"] == json!([{"before": "", "hit": "민서", "after": "는 걸었다. 민서가 웃었다.\n민족은 "}, {"before": "민서는 걸었다. ", "hit": "민서", "after": "가 웃었다.\n민족은 다르다. Kim "}])
            && f["items"][0]["big"] == false
            && f["items"][2]["big"] == true
            && f["items"].as_array().is_some_and(|l| l.iter().all(|r| r.get("body").is_none())),
        &f,
    );
    let (loose, tight) = (find("KIM", ""), find("Kim", "&case=1"));
    c.check_d(
        "R2 대소문자는 가리지 않다가 case=1 이면 가린다. 정규식 글자는 글자 그대로 찾는다",
        loose.1["hits"] == 2
            && tight.1["hits"] == 1
            && tight.1["items"][0]["spots"][0]["hit"] == "Kim"
            && find(".", "").1["items"][0]["hits"] == 4
            && find("%5C1", "").1["hits"] == 1
            && find(".*", "").1["hits"] == 0,
        format!("{} {}", loose.1, tight.1),
    );
    c.check(
        "R3 빈 말, 빈칸뿐인 말, 101자, 원고가 아닌 것, 없는 것은 거절한다",
        find("", "").0 == 400
            && find("%20%20", "").1["error"] == "invalid_change"
            && find(&"a".repeat(101), "").1["error"] == "invalid_change"
            && find("a", "&case=2").0 == 400
            && w.get(&format!("/ms/find-exact?id={plain}&q=a")).1["error"] == "not_manuscript"
            && w.get(&format!("/ms/find-exact?id={a}&q=a")).1["error"] == "not_manuscript"
            && w.get("/ms/find-exact?id=99999999&q=a").0 == 404,
    );

    let replace = |more: Value| w.post("/ms/replace", with(&json!({"id": book, "find": "민서", "with": "지\\우&"}), more));
    let (va, vb) = (version(a), version(b));
    let stale = w.set(quiet, json!({"body": "민서가 왔다."})) - 1;
    let (st, r) =
        replace(json!({"rows": [[a, va], [b, vb], [quiet, stale], [big, version(big)], [trashed, version(trashed)], [ch, version(ch)]]}));
    let snap = |id: i64| {
        w.db.scalar(&format!(
            "select label || '|' || replace(body, chr(10), '/') from manuscript.snapshots where item_id = {id} order by id desc limit 1"
        ))
        .unwrap()
    };
    c.check_d(
        "R4 바꾸기: 글마다 스냅샷을 먼저 남기고 그 말을 모두 바꾼다. 바꿀 말의 \\ 와 & 는 글자 그대로 들어간다",
        st == 200
            && r["hits"] == 3
            && r["done"].as_array().map(Vec::len) == Some(2)
            && r["done"][0]["id"] == json!(a)
            && r["done"][0]["hits"] == 2
            && r["done"][0]["version"] == json!(va + 1)
            && body(a) == "지\\우&는 걸었다. 지\\우&가 웃었다.\n민족은 다르다. Kim 과 kim."
            && body(b) == "지\\우&의 편지. 값은 \\1 이고 & 다."
            && snap(a) == "바꾸기 전 | 민서 -> 지\\우&|민서는 걸었다. 민서가 웃었다./민족은 다르다. Kim 과 kim."
            && w.snapshots(a) == 1
            && w.snapshots(b) == 1,
        &r,
    );
    let why = |id: i64| r["skipped"].as_array().and_then(|l| l.iter().find(|x| x["id"] == json!(id))).map(|x| x["reason"].clone());
    c.check_d(
        "R5 버전이 달라진 글, 4만 자를 넘는 글, 휴지통의 글, 글이 없는 장은 건너뛰고 그대로 둔다",
        why(quiet) == Some(json!("changed"))
            && why(big) == Some(json!("big"))
            && why(trashed) == Some(json!("gone"))
            && why(ch) == Some(json!("none"))
            && body(quiet) == "민서가 왔다."
            && body(trashed) == "민서는 버려졌다."
            && w.snapshots(quiet) + w.snapshots(big) + w.snapshots(trashed) == 0,
        &r["skipped"],
    );
    c.check(
        "R6 같은 말로 바꾸기, 101자, 빈 rows, 쌍이 아닌 rows, 501개, 원고가 아닌 것은 거절하고 actor 가 없으면 400",
        replace(json!({"with": "민서", "rows": [[a, 1]]})).1["error"] == "invalid_change"
            && replace(json!({"with": "가".repeat(101), "rows": [[a, 1]]})).1["error"] == "invalid_change"
            && replace(json!({"rows": []})).0 == 400
            && replace(json!({"rows": [[a]]})).0 == 400
            && replace(json!({"rows": [[a, "1"]]})).0 == 400
            && replace(json!({"rows": (0..501).map(|n| json!([n + 1, 1])).collect::<Vec<_>>()})).0 == 400
            && w.post("/ms/replace", json!({"id": plain, "find": "a", "with": "b", "rows": [[a, 1]]})).1["error"] == "not_manuscript"
            && w.api.post("/ms/replace", &json!({"id": book, "find": "a", "with": "b", "rows": [[a, 1]]})).0 == 400,
    );
    // 되돌리기: 그 사이 고친 글은 두고 알린다
    let edited = w.set(b, json!({"body": "다시 고친 글"}));
    let rows: Vec<Value> = r["done"].as_array().unwrap().iter().map(|d| json!([d["snapshot"], d["version"]])).collect();
    let (st, u) = w.post("/ms/replace/undo", json!({"id": book, "rows": rows}));
    c.check_d(
        "R7 되돌리기: 바꾸기 전 본문으로 돌아가고 되돌리기 전 글도 스냅샷으로 남는다. 그 사이 고친 글은 되돌리지 않는다",
        st == 200
            && u["done"] == json!([{"id": a, "title": "첫 화"}])
            && u["skipped"] == json!([{"id": b, "title": "둘째 화", "reason": "changed"}])
            && body(a) == "민서는 걸었다. 민서가 웃었다.\n민족은 다르다. Kim 과 kim."
            && w.snapshots(a) == 2
            && body(b) == "다시 고친 글"
            && version(b) == edited,
        &u,
    );
    let other =
        w.db.scalar("select coalesce(min(id), 0) from manuscript.snapshots where item_id not in (select from_id from core.links)").unwrap();
    c.check(
        "R8 없는 스냅샷은 gone 으로 건너뛰고, 빈 rows 와 원고가 아닌 것은 거절한다",
        w.post("/ms/replace/undo", json!({"id": book, "rows": [[99_999_999, 1]]})).1["skipped"][0]["reason"] == "gone"
            && w.post("/ms/replace/undo", json!({"id": book, "rows": []})).0 == 400
            && w.post("/ms/replace/undo", json!({"id": plain, "rows": [[1, 1]]})).1["error"] == "not_manuscript"
            && !other.is_empty(),
    );
    // 대소문자를 가리지 않는 바꾸기와 지우기(빈 말)
    let (_, r) = w.post("/ms/replace", json!({"id": book, "find": "KIM", "with": "Lee", "rows": [[a, version(a)]]}));
    let (_, d) = w.post("/ms/replace", json!({"id": book, "find": " 과 Lee", "case": true, "rows": [[a, version(a)]]}));
    c.check_d(
        "R9 대소문자를 가리지 않고 바꾸고, 바꿀 말이 없으면 그 말을 지운다",
        r["hits"] == 2 && d["hits"] == 1 && body(a).ends_with("민족은 다르다. Lee."),
        format!("{r} {d} {}", body(a)),
    );
}

fn test_daily(c: &mut Checks, w: &W) {
    let project = |name: &str, key: &str, more: Value| {
        let body = with(&json!({"actor": "user", "name": name, "subkind": "project", "source_key": key}), more);
        let (st, p) = w.api.post("/project", &body);
        assert_eq!(st, 201, "{p}");
        p["project"]["id"].as_i64().unwrap()
    };
    let book = project("하루 소설", "dy-book", json!({"type": "원고", "props": {"daily_target": 3000}}));
    let (bare, plain) = (project("목표 없는 소설", "dy-bare", json!({"type": "원고"})), project("그냥 프로젝트 셋", "dy-plain", json!({})));
    let ch = w.add(book, "1장", json!({"role": "chapter"}));
    // a 는 본문째 만든 글(가져온 글)이라 첫 판 5자는 쓴 양이 아니다
    let a = w.add(ch, "첫 화", json!({"role": "episode", "body": "가나다라마"}));
    let b = w.add(ch, "둘째 화", json!({"role": "episode"}));
    let sheet = w.add(book, "민서", json!({"role": "character"}));
    let out = w.add(ch, "빼 둔 화", json!({"role": "episode", "props": {"include": "제외"}}));
    let daily = |id: i64, more: &str| w.get(&format!("/ms/daily?id={id}{more}"));
    let today = w.db.scalar("select (now() at time zone core.tz())::date").unwrap();

    let (st, d) = daily(book, "");
    c.check_d(
        "Y1 하루 쓴 양: 본문째 만든 글의 첫 판은 치지 않는다. 날은 오늘까지 30개이고 목표는 원고의 daily_target 이다",
        st == 200
            && d["id"] == book
            && d["target"] == 3000
            && d["today"] == 0
            && d["notes"] == json!({})
            && d["days"].as_array().is_some_and(|l| l.len() == 30 && l[29] == json!({"day": today, "chars": 0})),
        format!("{st} {d}"),
    );

    w.set(a, json!({"body": "가나다라마바사아"}));
    w.set(b, json!({"body": "하나\n둘셋"}));
    w.set(b, json!({"body": "하나 둘\n셋넷"}));
    w.set(sheet, json!({"body": "시트는 세지 않는다"}));
    w.set(out, json!({"body": "제외한 글도 세지 않는다"}));
    let (_, d) = daily(book, "&days=1");
    c.check_d(
        "Y2 글마다 그날 마지막 판에서 그 전 판을 뺀다(공백 포함, 줄바꿈 제외). 시트와 제외한 글은 세지 않는다",
        d["today"] == 9 && d["notes"] == json!({a.to_string(): 3, b.to_string(): 6}) && d["days"] == json!([{"day": today, "chars": 9}]),
        d.to_string(),
    );

    // a 의 지금까지(5자로 만들고 8자로 고침)를 이틀 전으로 옮기고 오늘 2자로 줄인다
    w.db.admin(&format!(
        "set session_replication_role = replica; update core.item_events set received_at = received_at - interval '2 days' where item_id = {a}"
    ));
    w.set(a, json!({"body": "가나"}));
    let (_, d) = daily(book, "&days=3");
    c.check_d(
        "Y3 날마다 따로 센다. 지운 글자는 그날 합계에서 빼고, 글마다의 값은 음수일 수 있다",
        d["today"] == 0
            && d["notes"] == json!({a.to_string(): -6, b.to_string(): 6})
            && d["days"][0]["chars"] == 3
            && d["days"][1]["chars"] == 0
            && d["days"].as_array().is_some_and(|l| l.len() == 3),
        d.to_string(),
    );
    w.set(b, json!({"body": ""}));
    let (_, d) = daily(book, "&days=1");
    c.check_d(
        "Y4 하루 합계는 0 아래로 내려가지 않는다. 그날 값이 0 인 글은 싣지 않는다",
        d["today"] == 0 && d["notes"] == json!({a.to_string(): -6}),
        d.to_string(),
    );

    // 창 앞에 쓴 것은 바탕이 된다: 하루만 보면 a 는 8자에서 2자가 됐다
    w.set(b, json!({"body": "열 글자를 채워 본다."}));
    w.set(b, json!({"status": "cancelled"}));
    let (_, gone) = daily(book, "&days=1");
    let v = w.item(b)["version"].as_i64().unwrap();
    let (st, back) = w.api.put("/item", &json!({"actor": "user", "id": b, "expected_version": v, "changes": {"status": "active"}}));
    let (_, d) = daily(book, "&days=1");
    c.check_d(
        "Y5 휴지통에 든 글은 빠지고 꺼내면 다시 든다",
        st == 200 && gone["notes"].get(b.to_string()).is_none() && gone["today"] == 0 && d["notes"][b.to_string()] == 12 && d["today"] == 6,
        format!("{st} {back} {gone} {d}"),
    );

    let (st, all) = w.get("/ms/daily?days=2");
    let row = all["items"].as_array().and_then(|l| l.iter().find(|r| r["id"] == book)).cloned().unwrap_or(Value::Null);
    let none = all["items"].as_array().and_then(|l| l.iter().find(|r| r["id"] == bare)).cloned().unwrap_or(Value::Null);
    c.check_d(
        "Y6 id 없이 부르면 모든 원고를 한 번에 준다. 글마다의 값은 없고 목표가 없으면 null 이다",
        st == 200
            && row["today"] == 6
            && row["target"] == 3000
            && row.get("notes").is_none()
            && row["days"].as_array().is_some_and(|l| l.len() == 2)
            && none["target"].is_null()
            && none["today"] == 0
            && all["items"].as_array().is_some_and(|l| l.iter().all(|r| r["id"] != plain)),
        format!("{st} {all}"),
    );

    let (_, big) = daily(book, "&days=99");
    c.check_d(
        "Y7 날 수는 30까지다. 원고가 아니면 not_manuscript, 없으면 404, 숫자가 아니면 400",
        big["days"].as_array().is_some_and(|l| l.len() == 30)
            && daily(plain, "").1["error"] == "not_manuscript"
            && daily(a, "").1["error"] == "not_manuscript"
            && daily(99_999_999, "").0 == 404
            && daily(book, "&days=x").0 == 400,
        format!("{big} {:?}", daily(plain, "")),
    );

    let v = w.item(book)["version"].as_i64().unwrap();
    let (st, set) =
        w.api.put("/item", &json!({"actor": "user", "id": book, "expected_version": v, "changes": {"props": {"daily_target": 1500}}}));
    c.check_d(
        "Y8 하루 목표는 원고의 칸이라 PUT /item 으로 바꾼다",
        st == 200 && daily(book, "&days=1").1["target"] == 1500,
        format!("{st} {set}"),
    );
}

fn test_findings(c: &mut Checks, w: &W) {
    let project = |name: &str, key: &str, more: Value| {
        let body = with(&json!({"actor": "user", "name": name, "subkind": "project", "source_key": key}), more);
        let (st, p) = w.api.post("/project", &body);
        assert_eq!(st, 201, "{p}");
        p["project"]["id"].as_i64().unwrap()
    };
    let book = project("지적 소설", "fd-book", json!({"type": "원고"}));
    let ch = w.add(book, "1장", json!({"role": "chapter"}));
    let text = "민서는 왼손으로 문을 열었다.\n어제는 화요일이었다.\n\"그랬어요.\" 민서가 말했다.";
    let a = w.add(ch, "첫 화", json!({"role": "episode", "body": text}));
    let sheet = w.add(book, "민서", json!({"role": "character", "body": "오른손잡이. 반말을 쓴다."}));
    let v = w.item(a)["version"].as_i64().unwrap();
    let add = |version: i64, items: Value| w.post("/ms/findings", json!({"id": a, "expected_version": version, "items": items}));
    let list = |more: &str| w.get(&format!("/ms/findings?id={a}{more}")).1;
    let quotes = |l: &Value| {
        l.as_array().map(|l| l.iter().map(|f| f["quote"].as_str().unwrap_or("").to_owned()).collect::<Vec<_>>()).unwrap_or_default()
    };

    let (st, b) = add(v + 1, json!([{"kind": "setting", "quote": "왼손으로"}]));
    c.check_d(
        "F1 지금과 다른 버전으로 올린 지적은 409 version_conflict",
        st == 409 && b["error"] == "version_conflict" && b["item"]["version"] == json!(v),
        &b,
    );

    let (st, made) = add(
        v,
        json!([
            {"kind": "voice", "quote": "\"그랬어요.\"", "against": sheet, "note": "  시트에는 반말을 쓴다고 되어 있다  "},
            {"kind": "setting", "quote": "민서는 왼손으로 문을 열었다.", "against": sheet, "note": "오른손잡이다"},
            {"kind": "time", "quote": "어제는 화요일이었다."}
        ]),
    );
    let after = w.item(a);
    c.check_d(
        "F2 지적을 올려도 본문과 버전은 그대로다. 지적마다 읽은 버전, 올린 이름표, 어긋난 글의 제목이 붙는다",
        st == 200
            && made["same"] == 0
            && made["items"].as_array().is_some_and(|l| l.len() == 3)
            && made["items"][0]["status"] == "open"
            && made["items"][0]["base_version"] == json!(v)
            && made["items"][0]["actor"] == "mybot"
            && made["items"][0]["note"] == "시트에는 반말을 쓴다고 되어 있다"
            && made["items"][0]["against_title"] == "민서"
            && made["items"][0]["found"] == true
            && made["items"][2]["against"].is_null()
            && made["items"][2]["note"].is_null()
            && after["body"] == text
            && after["version"] == json!(v),
        &made,
    );
    let l = list("");
    c.check_d(
        "F3 목록은 본문에 나오는 차례다",
        quotes(&l) == ["민서는 왼손으로 문을 열었다.", "어제는 화요일이었다.", "\"그랬어요.\""],
        &l,
    );
    let (st, again) =
        add(v, json!([{"kind": "time", "quote": "어제는 화요일이었다."}, {"kind": "voice", "quote": "어제는 화요일이었다."}]));
    c.check_d(
        "F4 같은 종류·같은 문장의 열린 지적은 다시 만들지 않는다(종류가 다르면 만든다)",
        st == 200
            && again["same"] == 1
            && again["items"].as_array().is_some_and(|l| l.len() == 1)
            && list("").as_array().map(Vec::len) == Some(4),
        &again,
    );

    let bad = [
        json!([]),
        json!([{"kind": "setting", "quote": "본문에 없는 문장"}]),
        json!([{"kind": "typo", "quote": "왼손으로"}]),
        json!([{"kind": "setting", "quote": ""}]),
        json!([{"kind": "setting", "quote": "왼손으로", "against": a}]),
        json!([{"kind": "setting", "quote": "왼손으로", "against": book}]),
        json!([{"kind": "setting", "quote": "왼손으로", "against": 99_999_999}]),
        json!([{"kind": "setting", "quote": "왼손으로", "against": "민서"}]),
        json!([{"kind": "setting", "quote": "왼손으로", "note": "가".repeat(1001)}]),
        json!([{"kind": "setting", "quote": "왼손으로"}, "문장"]),
        json!((0..51).map(|_| json!({"kind": "setting", "quote": "왼손으로"})).collect::<Vec<_>>()),
    ];
    let refused: Vec<(u16, Value)> = bad.iter().map(|rows| add(v, rows.clone())).collect();
    let (st_obj, _) = w.post("/ms/findings", json!({"id": a, "expected_version": v, "items": {"kind": "setting"}}));
    c.check_d(
        "F5 본문에 없는 문장, 모르는 종류, 자기 자신이나 노트가 아닌 against, 긴 메모, 빈 목록과 51개는 400 이고 하나도 남지 않는다",
        refused.iter().all(|(st, b)| *st == 400 && b["error"] == "invalid_change")
            && st_obj == 400
            && list("").as_array().map(Vec::len) == Some(4),
        format!("{refused:?}"),
    );
    let (st, b) = add(v, json!([{"kind": "setting", "quote": "왼손으로", "note": "token: ghp_abcdefghijklmnopqrstuvwxyz0123456789"}]));
    c.check_d("F6 비밀값으로 보이는 지적은 422", st == 422, &b);

    let id_of = |q: &str, kind: &str| {
        list("")
            .as_array()
            .and_then(|l| l.iter().find(|f| f["quote"] == q && f["kind"] == kind).map(|f| f["id"].as_i64().unwrap()))
            .unwrap()
    };
    let (left, day, tone) =
        (id_of("민서는 왼손으로 문을 열었다.", "setting"), id_of("어제는 화요일이었다.", "time"), id_of("\"그랬어요.\"", "voice"));
    let set = |id: i64, status: &str| w.api.post("/ms/finding/set", &json!({"actor": "user", "id": id, "status": status}));
    let (st, fixed) = set(left, "fixed");
    let (_, skipped) = set(day, "skipped");
    let (_, twice) = set(day, "skipped");
    let l = list("");
    c.check_d(
        "F7 고침·넘김은 표시만 한다(본문 그대로). 닫힌 지적은 열린 것 뒤로 가고, 같은 표시를 다시 해도 그대로다",
        st == 200
            && fixed["status"] == "fixed"
            && fixed["decided_by"] == "user"
            && skipped["status"] == "skipped"
            && twice["decided_at"] == skipped["decided_at"]
            && l[0]["status"] == "open"
            && l[1]["status"] == "open"
            && l[2]["status"] != "open"
            && l[3]["status"] != "open"
            && quotes(&list("&status=open")) == ["어제는 화요일이었다.", "\"그랬어요.\""]
            && list("&status=fixed").as_array().map(Vec::len) == Some(1)
            && w.item(a)["version"] == json!(v),
        &l,
    );
    let (_, reopened) = set(left, "open");
    let bad_set = [set(left, "done"), set(99_999_999, "fixed"), w.api.post("/ms/finding/set", &json!({"actor": "user", "id": left}))];
    c.check_d(
        "F8 다시 열 수 있다. 모르는 상태는 400, 없는 지적은 404",
        reopened["status"] == "open"
            && reopened["decided_by"].is_null()
            && bad_set[0].0 == 400
            && bad_set[1].0 == 404
            && bad_set[2].0 == 400,
        format!("{reopened} {bad_set:?}"),
    );

    // 사람이 문장을 고쳤다. 지적은 남고 found 만 거짓이 된다
    w.set(a, json!({"body": text.replace("왼손으로", "오른손으로")}));
    let l = list("&status=open");
    let (st, late) = add(v, json!([{"kind": "setting", "quote": "오른손으로"}]));
    c.check_d(
        "F9 본문에서 그 문장이 사라지면 found 가 거짓이고 목록 뒤로 간다. 지적은 지워지지 않는다. 낡은 버전의 새 지적은 409",
        l.as_array().is_some_and(|l| l.len() == 3)
            && l[1]["id"] == tone
            && l[1]["found"] == true
            && l[2]["id"] == left
            && l[2]["found"] == false
            && st == 409
            && late["error"] == "version_conflict",
        &l,
    );

    // 어긋난 글을 지우면 그 칸만 비고, 글을 지우면 지적도 지워진다
    w.api.post("/purge-switch", &json!({"actor": "user", "open": true}));
    let purge = |id: i64| w.api.post("/purge-item", &json!({"actor": "user", "id": id, "reason": "시험", "apply": true}));
    let gone_sheet = purge(sheet);
    let l = list("");
    let kept = l.as_array().is_some_and(|l| l.len() == 4 && l.iter().all(|f| f["against"].is_null() && f["against_title"].is_null()));
    let gone = purge(a);
    let left_rows = w.count(&format!("select count(*) from manuscript.findings where item_id = {a}"));
    w.api.post("/purge-switch", &json!({"actor": "user", "open": false}));
    c.check_d(
        "F10 어긋난 글을 지우면 그 칸만 비고, 글을 지우면 그 글의 지적도 지워진다",
        gone_sheet.0 == 200 && kept && gone.0 == 200 && left_rows == 0,
        format!("{gone_sheet:?} {l} {gone:?} {left_rows}"),
    );
    let not_note =
        [w.get(&format!("/ms/findings?id={book}")), w.get("/ms/findings?id=99999999"), w.get(&format!("/ms/findings?id={ch}&status=done"))];
    c.check_d(
        "F11 원고 글이 아니면 not_manuscript, 없으면 404, 모르는 상태는 400",
        not_note[0].1["error"] == "not_manuscript" && not_note[1].0 == 404 && not_note[2].0 == 400,
        format!("{not_note:?}"),
    );
}

fn test_purge_book(c: &mut Checks, w: &W) {
    let project = |name: &str, key: &str, typ: &str| {
        let body = json!({"actor": "user", "name": name, "subkind": "project", "type": typ, "source_key": key});
        let (st, p) = w.api.post("/project", &body);
        assert_eq!(st, 201, "{p}");
        p["project"]["id"].as_i64().unwrap()
    };
    let (gone, stay, world) =
        (project("지울 소설", "pb-gone", "원고"), project("남을 소설", "pb-stay", "원고"), project("남을 세계", "pb-world", "자료집"));
    let ch = w.add(gone, "지울 1장", json!({"role": "chapter"}));
    let e1 = w.add(ch, "지울 1화", json!({"role": "episode", "body": "지울 본문"}));
    let trash = w.add(ch, "버린 화", json!({"role": "episode", "body": "휴지통"}));
    w.set(trash, json!({"status": "cancelled"}));
    // 원고 안에서 만든 시트 둘: 하나는 자료집으로 옮기고(소속은 옛 원고로 남는다) 하나는 원고 안에 둔다
    let shared = w.add(gone, "같이 쓰는 인물", json!({"role": "character", "body": "두 원고가 쓴다."}));
    let local = w.add(gone, "이 원고만의 장소", json!({"role": "place", "body": "여기만."}));
    let (st, moved) = w.post("/ms/shelve", json!({"book": gone, "library": world, "apply": true}));
    assert!(st == 200 && ids(&moved["sheets"]) == [shared, local], "{moved}");
    let (st, back) = w.post("/ms/move", json!({"id": local, "parent": gone}));
    assert_eq!(st, 200, "{back}");
    // 다른 원고의 글이 공용 시트를 쓴다. 지울 원고에서 만든 글 하나는 다른 원고로 옮겨 둔다(소속은 그대로)
    let other = w.add(stay, "남을 1화", json!({"role": "episode", "body": "남는 본문"}));
    let moved_out = w.add(gone, "옮겨 간 화", json!({"role": "episode", "body": "남의 원고로"}));
    let moved_in = w.add(stay, "옮겨 온 화", json!({"role": "episode", "body": "지울 원고로"}));
    let hops = [
        w.post("/ms/move", json!({"id": moved_out, "parent": stay})).0,
        w.post("/ms/move", json!({"id": moved_in, "parent": ch})).0,
        w.post("/link", json!({"from": other, "to": shared, "kind": "cast"})).0,
        w.post("/link", json!({"from": e1, "to": shared, "kind": "cast"})).0,
    ];
    assert_eq!(hops, [200, 200, 200, 200]);
    let project_of = |id: i64| w.item(id)["project_id"].clone();
    assert!(project_of(shared) == json!(gone) && project_of(moved_out) == json!(gone) && project_of(moved_in) == json!(stay));

    let purge = |actor: &str, more: Value| w.api.post("/ms/purge", &with(&json!({"actor": actor, "id": gone, "reason": "시험"}), more));
    let (st, b) = purge("user", json!({}));
    c.check_d(
        "B1 보관하지 않은 원고도 미리 보기를 준다(067). 아무것도 지우지 않는다",
        st == 200 && b["applied"] == false && b["inside"] == 5 && w.get(&format!("/item?id={e1}")).0 == 200,
        &b,
    );
    let (st, look) = purge("user", json!({}));
    c.check_d(
        "B2 미리 보기: 나무의 글 수(휴지통과 원고 안 시트, 옮겨 온 글 포함)와 남는 항목 수(자료집 시트, 옮겨 간 글)를 주고 아무것도 지우지 않는다",
        st == 200
            && look["applied"] == false
            && look["item"]["title"] == "지울 소설"
            && look["inside"] == 5
            && look["kept"] == 2
            && look["kept_sheets"] == 1
            && w.get(&format!("/item?id={e1}")).0 == 200,
        &look,
    );
    w.api.post("/purge-switch", &json!({"actor": "user", "open": false}));
    let refused = [
        purge("mybot", json!({"apply": true})),
        w.api.post("/ms/purge", &json!({"actor": "user", "id": stay, "reason": "시험"})),
        w.api.post("/ms/purge", &json!({"actor": "user", "id": world, "reason": "시험"})),
        w.api.post("/ms/purge", &json!({"actor": "user", "id": 99999999, "reason": "시험"})),
        purge("user", json!({"apply": true})),
    ];
    w.api.post("/purge-switch", &json!({"actor": "user", "open": true}));
    let changed = purge("user", json!({"apply": true, "inside": 4}));
    c.check_d(
        "B3 소유자가 아니면 403, 다른 원고는 미리 보기 200, 자료집은 400 not_manuscript, 없는 id 는 404, 스위치가 닫혀 있으면 409 purge_closed, 본 수와 다르면 409 purge_changed",
        refused.iter().map(|r| r.0).collect::<Vec<_>>() == [403, 200, 400, 404, 409]
            && refused[2].1["error"] == "not_manuscript"
            && refused[4].1["error"] == "purge_closed"
            && changed.0 == 409
            && changed.1["error"] == "purge_changed"
            && w.get(&format!("/item?id={gone}")).0 == 200,
        format!("{refused:?} {changed:?}"),
    );
    let (st, b) = purge("user", json!({"apply": true, "inside": 5}));
    let left = |id: i64| w.get(&format!("/item?id={id}")).0;
    c.check_d(
        "B4 지우면 원고와 나무의 글(휴지통, 원고 안 시트, 옮겨 온 글)이 사라지고 지운 기록이 남는다",
        st == 200
            && b["applied"] == true
            && b["inside"] == 5
            && b["counts"]["items"] == 6
            && [gone, ch, e1, trash, local, moved_in].iter().all(|id| left(*id) == 404)
            && w.count(&format!("select count(*) from core.purges where kind = 'item' and {gone} = any (item_ids)")) == 1,
        &b,
    );
    let sheet_rows = w.get(&format!("/ms/library?id={other}")).1;
    c.check_d(
        "B5 자료집으로 옮긴 시트와 다른 원고로 옮겨 간 글은 남고 소속만 비며, 놓인 자리와 다른 원고의 글이 건 연결은 그대로다",
        left(shared) == 200
            && left(moved_out) == 200
            && project_of(shared).is_null()
            && project_of(moved_out).is_null()
            && w.kids(world) == [shared]
            && w.kids(stay) == [other, moved_out]
            && w.count(&format!("select count(*) from core.links where from_id = {other} and to_id = {shared} and kind = 'cast'")) == 1
            && w.get(&format!("/ms/tree?id={stay}")).0 == 200,
        &sheet_rows,
    );
    w.api.post("/purge-switch", &json!({"actor": "user", "open": false}));
}

fn test_purge_and_core_alone(c: &mut Checks, w: &W, k: &Book) {
    let s1 = k.s[0];
    w.api.post("/purge-switch", &json!({"actor": "user", "open": true}));
    let (st, b) = w.api.post("/purge-item", &json!({"actor": "user", "id": s1, "reason": "시험", "apply": true}));
    c.check_d(
        "X1 장면을 지우면 그 스냅샷과 제안도 같이 지워진다",
        st == 200 && w.snapshots(s1) == 0 && w.get(&format!("/item?id={s1}")).0 == 404 && w.kids(k.ch1) == [k.s[1], k.s[2]],
        &b,
    );
    // 수락된 제안은 스냅샷을 가리킨다. 그 줄이 지우기를 막지 않는다.
    let s2 = k.s[1];
    let held = w.count(&format!("select count(*) from manuscript.proposals where item_id = {s2} and snapshot_id is not null"));
    let (st, b) = w.api.post("/purge-item", &json!({"actor": "user", "id": s2, "reason": "시험", "apply": true}));
    c.check_d(
        "X1b 수락된 제안이 있는 장면도 지워지고 제안과 스냅샷이 남지 않는다",
        held > 0
            && st == 200
            && w.snapshots(s2) == 0
            && w.count(&format!("select count(*) from manuscript.proposals where item_id = {s2}")) == 0
            && w.kids(k.ch1) == [k.s[2]],
        format!("{held} {b}"),
    );
    w.db.admin("drop schema manuscript cascade");
    let (st, b) = w.api.post(
        "/capture",
        &json!({"actor": "mybot", "source_key": "after-drop", "said_by": "user", "text": "스키마 없이", "items": [{"kind": "note", "title": "스키마 없이"}]}),
    );
    let reads = [
        w.get("/today").0,
        w.get(&format!("/item?id={}", k.s[2])).0,
        w.get(&format!("/day?date={}", today_kst())).0,
        w.get(&format!("/links?id={}", k.s[2])).0,
    ];
    c.check_d(
        "X2 manuscript 스키마를 지워도 코어의 접수와 읽기는 돈다",
        st == 201 && reads == [200, 200, 200, 200],
        format!("{b} {reads:?}"),
    );
}

#[test]
fn ms_api() {
    let mut c = Checks::new("ms_api");
    let db = TestDb::migrated("ms_api");
    let core = Core::new(&db);
    let tmp = Tmp::new("ms-api");
    let conf = common::conf(&tmp, "engram.toml", &[("engram_actors", strs(&["mybot", "user", "admin"])), ("owner_actor", s("user"))]);
    let log = File::create(tmp.join("api.log")).unwrap();
    let host = base().primary_host().to_owned();
    let api = start_api(&conf, &db.name, &[("ENGRAM_SELF_HOST", host.as_str())], Some(&log));
    let w = W { api: &api, core: &core, db: &db, seq: AtomicUsize::new(0) };
    test_types(&mut c, &w);
    let book = test_add(&mut c, &w);
    test_move(&mut c, &w, &book);
    test_words(&mut c, &w, &book);
    test_scene(&mut c, &w, &book);
    // D 는 보통 노트가 하나뿐이라고 보므로 C 가 만드는 「등대 메모」보다 먼저 돈다
    test_day_hidden(&mut c, &w);
    test_context(&mut c, &w);
    test_snapshots(&mut c, &w, &book);
    test_proposals(&mut c, &w, &book);
    test_apply_needs_snapshot(&mut c, &w, &book);
    test_trail(&mut c, &w, &book);
    test_spots_and_check(&mut c, &w, &book);
    // O·K·G·Q 는 자기 원고만 만든다. X 가 스키마를 지우기 전에 돈다
    test_outline(&mut c, &w);
    test_library(&mut c, &w);
    test_purge_book(&mut c, &w);
    test_purge_trash(&mut c, &w);
    test_replace(&mut c, &w);
    test_daily(&mut c, &w);
    test_findings(&mut c, &w);
    test_purge_and_core_alone(&mut c, &w, &book);
}
