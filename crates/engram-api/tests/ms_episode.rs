//! 회차와 공백 포함 글자 수(062). 시험 DB `rt_ms_episode_*` 와 빈 포트만 쓴다.
//!
//! T: 새로 만든 틀의 회차 칸. C: 공백 포함 글자 수. G: 목표 글자 수를 정하는 순서(글 → 원고 → 5000).
//! K: 062 전부터 있던 열쇠는 이름과 값이 그대로다. L: `/ms/children` 줄에 더한 열쇠.

mod common;

use std::fs::File;
use std::sync::atomic::{AtomicUsize, Ordering};

use common::{Api, s, start_api, strs, with};
use engram_testkit::db::{TestDb, base};
use engram_testkit::{Checks, Tmp, Value, json};

struct W<'a> {
    api: &'a Api,
    seq: AtomicUsize,
}

impl W<'_> {
    fn get(&self, path: &str) -> Value {
        let (st, b) = self.api.get(path);
        assert_eq!(st, 200, "{path} {b}");
        b
    }

    /// 틀 「원고」의 프로젝트. 돌려주는 것은 id.
    fn book(&self, name: &str, props: Value) -> i64 {
        let n = self.seq.fetch_add(1, Ordering::SeqCst);
        let body = json!({"actor": "user", "name": name, "subkind": "project", "type": "원고", "props": props, "source_key": format!("ep-book-{n}")});
        let (st, p) = self.api.post("/project", &body);
        assert_eq!(st, 201, "{p}");
        p["project"]["id"].as_i64().unwrap()
    }

    /// 그릇 아래 새 글. 돌려주는 것은 id.
    fn add(&self, parent: i64, title: &str, more: Value) -> i64 {
        let n = self.seq.fetch_add(1, Ordering::SeqCst);
        let body =
            with(&json!({"actor": "mybot", "parent": parent, "title": title, "said_by": "bot", "source_key": format!("ep-{n}")}), more);
        let (st, b) = self.api.post("/ms/add", &body);
        assert_eq!(st, 201, "{b}");
        b["item"]["id"].as_i64().unwrap()
    }

    fn words(&self, id: i64) -> Value {
        self.get(&format!("/ms/words?id={id}"))
    }

    /// `/ms/children` 에서 그 글의 줄.
    fn row(&self, parent: i64, id: i64) -> Value {
        let kids = self.get(&format!("/ms/children?id={parent}"));
        kids["items"].as_array().and_then(|rows| rows.iter().find(|r| r["id"] == json!(id))).cloned().unwrap_or_default()
    }
}

fn keys(v: &Value) -> Vec<String> {
    let mut out: Vec<String> = v.as_object().map_or(Vec::new(), |o| o.keys().cloned().collect());
    out.sort();
    out
}

fn test_frames(c: &mut Checks, w: &W) {
    let (st, made) = w.api.post("/ms/init", &json!({"actor": "mybot"}));
    assert_eq!(st, 200, "{made}");
    let types = w.get("/types");
    let frame = |name: &str| types.as_array().unwrap().iter().find(|t| t["name"] == name).cloned().unwrap_or_default();
    let (note, book) = (frame("원고 글"), frame("원고"));
    let prop =
        |f: &Value, name: &str| f["props"].as_array().and_then(|p| p.iter().find(|x| x["name"] == name)).cloned().unwrap_or_default();
    c.check_d(
        "T1 새로 만든 틀 「원고 글」: 역할에 episode, 숫자 칸 episode_no·target_chars, 날짜 칸 published_at. 있던 칸은 그대로다",
        prop(&note, "role")["options"] == json!(["scene", "chapter", "folder", "character", "place", "episode", "item", "lore"])
            && prop(&note, "episode_no")["format"] == "number"
            && prop(&note, "target_chars")["format"] == "number"
            && prop(&note, "published_at")["format"] == "date"
            && prop(&note, "target_words")["format"] == "number"
            && prop(&note, "story_date")["format"] == "date"
            && prop(&note, "pov")["format"] == "text",
        &note,
    );
    c.check_d(
        "T2 새로 만든 틀 「원고」: 첫 칸은 그대로 draft_target 이고 episode_target 숫자 칸이 붙는다",
        book["props"][0]["name"] == "draft_target" && prop(&book, "episode_target")["format"] == "number",
        &book,
    );
}

fn test_counts(c: &mut Checks, w: &W) {
    // 기본값만 쓰는 원고와, 회차 목표를 4,000자로 정한 원고
    let plain = w.book("기본 목표 연재", json!({"draft_target": 1000}));
    let tuned = w.book("목표를 정한 연재", json!({"episode_target": 4000}));
    let vol = w.add(plain, "1권", json!({"role": "folder"}));
    // 6글자, 공백 넷, 줄바꿈 셋(\r\n 하나 포함)
    let body = "가 나 다\n라  마\r\n\n바";
    let e1 = w.add(vol, "첫 화", json!({"role": "episode", "body": body, "props": {"episode_no": 1}}));
    let e2 = w.add(vol, "둘째 화", json!({"role": "episode", "body": "하나 둘", "props": {"target_chars": 3000}}));
    let off = w.add(vol, "뺀 화", json!({"role": "episode", "body": "가나다라", "props": {"include": "제외", "target_chars": 0}}));
    let scene = w.add(e1, "화 안의 장면", json!({"body": "셋 넷"}));
    let aimed = w.add(vol, "목표가 있는 장면", json!({"props": {"target_chars": 700, "target_words": 200}}));
    let far_vol = w.add(tuned, "1권", json!({"role": "folder"}));
    let far = w.add(far_vol, "다른 원고의 화", json!({"role": "episode", "body": "x y"}));

    let (one, two, gone) = (w.words(e1), w.words(e2), w.words(off));
    c.check_d(
        "C1 공백 포함 글자 수는 줄바꿈만 빼고 센다. 공백을 뺀 수(chars)는 그대로다",
        one["chars_sp"] == 10 && one["chars"] == 6 && two["chars_sp"] == 4 && two["chars"] == 3,
        json!([one, two]),
    );
    let (folder, project) = (w.words(vol), w.words(plain));
    c.check_d(
        "C2 아래 전체의 공백 포함 수는 세는 글만 더한다(자기 포함, 제외한 글은 뺀다)",
        one["total_chars_sp"] == 13
            && folder["chars_sp"] == 0
            && folder["total_chars_sp"] == 17
            && project["total_chars_sp"] == 17
            && gone["chars_sp"] == 4
            && gone["total_chars_sp"] == 0,
        json!([one, folder, project, gone]),
    );

    c.check_d("G1 회차에 목표가 없고 원고에도 없으면 5000 이다", one["target_chars"] == 5000, &one);
    c.check_d("G2 글에 적은 목표가 먼저다", two["target_chars"] == 3000, &two);
    c.check_d(
        "G3 원고의 episode_target 이 그 원고 회차의 기본값이다(폴더 아래 회차도 같다)",
        w.words(far)["target_chars"] == 4000,
        w.words(far),
    );
    c.check_d("G4 0 이하로 적은 목표는 없는 것으로 보고 다음 순서로 간다", gone["target_chars"] == 5000, &gone);
    let (plain_scene, aimed_scene) = (w.words(scene), w.words(aimed));
    c.check_d(
        "G5 회차가 아닌 글은 글에 적힌 값만 낸다. 폴더와 원고에는 목표 글자가 없다",
        plain_scene["target_chars"].is_null()
            && aimed_scene["target_chars"] == 700
            && folder["target_chars"].is_null()
            && project["target_chars"].is_null()
            && w.words(tuned)["target_chars"].is_null(),
        json!([plain_scene, aimed_scene, folder, project]),
    );

    let old = |v: &Value| json!([v["id"], v["words"], v["chars"], v["total_words"], v["total_chars"], v["docs"], v["target"]]);
    c.check_d(
        "K1 있던 열쇠 일곱은 이름과 값이 그대로이고 더한 것은 chars_sp, total_chars_sp, target_chars 셋뿐이다",
        keys(&one)
            == ["chars", "chars_sp", "docs", "id", "target", "target_chars", "total_chars", "total_chars_sp", "total_words", "words"]
            && old(&one) == json!([e1, 6, 6, 8, 8, 2, null])
            && old(&aimed_scene) == json!([aimed, 0, 0, 0, 0, 0, 200])
            && old(&project) == json!([plain, 0, 0, 10, 11, 3, 1000]),
        json!([one, aimed_scene, project]),
    );

    let (r1, r2, r3) = (w.row(vol, e1), w.row(vol, e2), w.row(vol, aimed));
    c.check_d(
        "L1 /ms/children 줄에 chars_sp, episode_no, target_chars 가 붙고 있던 열쇠는 그대로다",
        json!([r1["chars_sp"], r1["episode_no"], r1["target_chars"], r1["role"], r1["words"], r1["kids"], r1["pos"]])
            == json!([10, 1, 5000, "episode", 6, 1, 1])
            && json!([r2["chars_sp"], r2["episode_no"], r2["target_chars"]]) == json!([4, null, 3000])
            && json!([r3["chars_sp"], r3["target_chars"], r3["target"]]) == json!([0, 700, 200])
            && w.row(far_vol, far)["target_chars"] == 4000
            && w.row(e1, scene)["target_chars"].is_null()
            && keys(&r1).len() == 18,
        json!([r1, r2, r3]),
    );
}

#[test]
fn ms_episode() {
    let mut c = Checks::new("ms_episode");
    let db = TestDb::migrated("ms_episode");
    let tmp = Tmp::new("ms-episode");
    let conf = common::conf(&tmp, "engram.toml", &[("engram_actors", strs(&["mybot", "user", "admin"])), ("owner_actor", s("user"))]);
    let log = File::create(tmp.join("api.log")).unwrap();
    let host = base().primary_host().to_owned();
    let api = start_api(&conf, &db.name, &[("ENGRAM_SELF_HOST", host.as_str())], Some(&log));
    let w = W { api: &api, seq: AtomicUsize::new(0) };
    test_frames(&mut c, &w);
    test_counts(&mut c, &w);
}
