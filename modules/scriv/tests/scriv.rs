//! `.scriv` 가져오기와 내보내기. 견본은 `tests/fixtures/Sample.scriv` 다(이 모듈이 만든 것이고 실제 프로젝트의 글은 없다).
//!
//! 앞의 시험들은 파일만 본다. `import_and_export` 는 시험 DB `rt_scriv_*` 와 빈 포트에 진짜 API 를 띄우고 실행 파일을 돌린다.
//! P: 미리 보기. L: 잠금 거절. A: 적용. E: 내보내기와 다시 읽기.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use engram_scriv::pack::{self, Item, Kind, Project, Target};
use engram_scriv::plan::{Opts, plan};
use engram_scriv::rtf;
use engram_testkit::db::{TestDb, base};
use engram_testkit::proc::{Proc, cargo_bin, free_port, wait_port};
use engram_testkit::{Checks, Tmp, Value, http, json};

const BODY: &str = "기차가 **떠났다**.\n\n아무도 *손을* 흔들지 않았다. 밑줄 한 곳.";

fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/Sample.scriv")
}

fn copy(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for e in fs::read_dir(from).unwrap().flatten() {
        let (src, dst) = (e.path(), to.join(e.file_name()));
        if src.is_dir() {
            copy(&src, &dst)
        } else {
            let _ = fs::copy(&src, &dst).unwrap();
        }
    }
}

/// 제목으로 찾는다(아래 전체에서).
fn find<'a>(items: &'a [Item], title: &str) -> &'a Item {
    fn walk<'a>(items: &'a [Item], title: &str) -> Option<&'a Item> {
        items.iter().find_map(|it| if it.title == title { Some(it) } else { walk(&it.children, title) })
    }
    walk(items, title).unwrap_or_else(|| panic!("{title} 이 없음"))
}

fn titles(items: &[Item]) -> Vec<&str> {
    items.iter().map(|i| i.title.as_str()).collect()
}

fn pairs(v: &[(&str, &str)]) -> Vec<(String, String)> {
    v.iter().map(|(a, b)| ((*a).to_owned(), (*b).to_owned())).collect()
}

#[test]
fn reads_the_sample_package() {
    let p = pack::read(&fixture()).unwrap();
    assert_eq!((p.name.as_str(), p.id.as_str(), p.format), ("Sample", "5B2F0C1E-0000-4000-8000-00000000F1C7", 3));
    assert_eq!(titles(&p.roots), ["초고", "인물", "장소", "자료", "휴지통"]);
    assert_eq!(
        p.roots.iter().map(|r| r.kind.clone()).collect::<Vec<_>>(),
        [Kind::Draft, Kind::Folder, Kind::Folder, Kind::Research, Kind::Trash]
    );
    assert_eq!(p.draft_target, Some(Target { n: 50000, words: true }));
    let colors = [("민서 시점", "#d9453b"), ("지후 시점", "#2e80d6"), ("안 쓰는 라벨", "#808080")];
    assert_eq!(p.colors, colors.iter().map(|(k, v)| ((*k).to_owned(), (*v).to_owned())).collect::<BTreeMap<_, _>>());
    assert_eq!(p.snapshots, 1);

    let ch1 = find(&p.roots, "1장 겨울역");
    assert_eq!(
        (ch1.kind.clone(), titles(&ch1.children), ch1.include),
        (Kind::Folder, vec!["기차가 떠난다", "편지", "버린 장면"], Some(true))
    );
    let (a, b) = (&ch1.children[0].id, &ch1.children[1].id);
    assert_eq!(ch1.spots, [(a.clone(), 12.5, 40.0), (b.clone(), 310.0, -8.0)]);

    // 한국어 맥이 쓰는 모양(코드페이지 949 의 \'hh)과 굵게·기울임. 밑줄은 버리고 센다
    let s = &ch1.children[0];
    assert_eq!(s.body, BODY);
    assert_eq!((s.synopsis.as_str(), s.notes.as_str()), ("민서가 탄 기차가 역을 떠난다.", "눈 묘사를 **더** 넣기"));
    assert_eq!((s.label.as_deref(), s.status.as_deref()), (Some("민서 시점"), Some("First Draft")));
    assert_eq!(s.keywords, ["겨울", "역"]);
    assert_eq!(
        s.custom,
        pairs(&[
            ("시점", "민서"),
            ("장소", "간이역"),
            ("Story Date", "2024-12-21 00:00:00 +0900"),
            ("분위기", "쓸쓸함"),
            ("등장인물", "민서, 역장")
        ])
    );
    assert_eq!((s.include, s.target, s.lost.get("밑줄")), (Some(true), Some(Target { n: 500, words: true }), Some(&1)));

    // \uN 으로 적힌 글, 글자 수 목표, 컴파일 포함 표시가 없는 글
    let letter = &ch1.children[1];
    assert_eq!((letter.body.as_str(), letter.target), ("지후는 편지를 읽었다.\n\n“돌아오지 마.”", Some(Target { n: 3000, words: false })));
    assert_eq!((ch1.children[2].include, find(&p.roots, "집").body.as_str()), (None, ""));
    assert!(find(&p.roots, "민서").image && !s.image);
    assert_eq!(find(&p.roots, "노선도").kind, Kind::Other("PDF".to_owned()));

    // 손으로 모은 컬렉션은 항목 목록을, 저장된 검색은 표시만 읽는다. 바인더 자체(Type=Binder)는 컬렉션이 아니다
    let lists: Vec<(&str, bool, usize)> = p.collections.iter().map(|c| (c.title.as_str(), c.search, c.items.len())).collect();
    assert_eq!(lists, [("Search Results", true, 0), ("다시 볼 장면", false, 2)]);
    assert_eq!(p.collections[1].items, [a.clone(), find(&p.roots, "집").id.clone()]);
}

#[test]
fn refuses_a_locked_or_broken_package() {
    let tmp = Tmp::new("scriv-lock");
    let pkg = tmp.join("Open.scriv");
    copy(&fixture(), &pkg);
    assert_eq!(pack::locked(&pkg), None);
    fs::write(pkg.join("Files/user.lock"), "").unwrap();
    assert_eq!(pack::locked(&pkg).as_deref(), Some("Files/user.lock"));
    let err = pack::read(&pkg).unwrap_err();
    assert!(err.contains("잠금 파일 Files/user.lock") && err.contains("닫은 뒤"), "{err}");

    // 색인이 없거나 둘이면 읽지 않는다. 색인이 스크리브너 것이 아니어도 마찬가지다
    let empty = tmp.join("Empty.scriv");
    fs::create_dir_all(&empty).unwrap();
    assert!(pack::read(&empty).unwrap_err().contains(".scrivx 색인이 하나"));
    fs::write(empty.join("a.scrivx"), "<Other/>").unwrap();
    assert!(pack::read(&empty).unwrap_err().contains("스크리브너 색인이 아니에요"));
    assert!(pack::read(&tmp.join("없음.scriv")).unwrap_err().contains("패키지 폴더가 아니에요"));
}

#[test]
fn reads_the_older_layout_and_ignores_ids_that_leave_the_package() {
    // 2 형식: 글 파일이 Files/Docs 에 번호 이름으로 있다
    let tmp = Tmp::new("scriv-v2");
    let pkg = tmp.join("옛 원고.scriv");
    fs::create_dir_all(pkg.join("Files/Docs")).unwrap();
    fs::write(tmp.join("outside.rtf"), "{\\rtf1 leaked}").unwrap();
    let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<ScrivenerProject Version="1.0"><Binder>
<BinderItem ID="1" Type="DraftFolder"><Title>Draft</Title><Children>
<BinderItem ID="3" Type="Text"><Title>Scene &amp; one</Title><MetaData><IncludeInCompile>Yes</IncludeInCompile></MetaData></BinderItem>
<BinderItem ID="../../outside" Type="Text"><Title>escape</Title></BinderItem>
</Children></BinderItem></Binder></ScrivenerProject>"#;
    fs::write(pkg.join("옛 원고.scrivx"), xml).unwrap();
    fs::write(pkg.join("Files/Docs/3.rtf"), "{\\rtf1\\ansi old body}").unwrap();
    fs::write(pkg.join("Files/Docs/3_synopsis.txt"), "old synopsis").unwrap();
    fs::write(pkg.join("Files/Docs/3_notes.rtf"), "{\\rtf1\\ansi old notes}").unwrap();
    let p = pack::read(&pkg).unwrap();
    let scene = find(&p.roots, "Scene & one");
    assert_eq!((p.format, p.name.as_str(), p.id.as_str()), (2, "옛 원고", "옛 원고"));
    assert_eq!((scene.body.as_str(), scene.synopsis.as_str(), scene.notes.as_str()), ("old body", "old synopsis", "old notes"));
    assert_eq!(find(&p.roots, "escape").body, "");
}

#[test]
fn plans_what_to_make() {
    let p = pack::read(&fixture()).unwrap();
    let got = plan(&p, &Opts::default());
    let at = |title: &str| got.entries.iter().position(|e| e.title == title).unwrap_or_else(|| panic!("{title} 이 없음"));
    let row = |title: &str| &got.entries[at(title)];
    let shape: Vec<(&str, &str, Option<&str>)> =
        got.entries.iter().map(|e| (e.title.as_str(), e.role, e.parent.map(|p| got.entries[p].title.as_str()))).collect();
    assert_eq!(
        shape,
        [
            ("초고", "chapter", None),
            ("1장 겨울역", "chapter", Some("초고")),
            ("기차가 떠난다", "scene", Some("1장 겨울역")),
            ("편지", "scene", Some("1장 겨울역")),
            ("버린 장면", "scene", Some("1장 겨울역")),
            ("2장", "chapter", Some("초고")),
            ("집", "scene", Some("2장")),
            ("인물", "chapter", None),
            ("민서", "character", Some("인물")),
            ("역장", "character", Some("인물")),
            ("장소", "chapter", None),
            ("간이역", "place", Some("장소")),
            ("자료", "chapter", None),
            ("시간표 메모", "scene", Some("자료")),
            ("컬렉션", "chapter", None),
            ("다시 볼 장면", "collection", Some("컬렉션")),
        ]
    );
    assert_eq!((got.title.as_str(), got.draft_target, got.format), ("Sample", Some(50000), 3));
    let s = row("기차가 떠난다");
    let want = json!({"synopsis": "민서가 탄 기차가 역을 떠난다.", "notes": "눈 묘사를 **더** 넣기", "label": "민서 시점", "scene_status": "First Draft",
                      "include": "포함", "target_words": 500, "pov": "민서", "place": "간이역", "story_date": "2024-12-21",
                      "분위기": "쓸쓸함", "등장인물": "민서, 역장"});
    assert_eq!((Value::Object(s.props.clone()), s.body.as_str(), &s.tags), (want, BODY, &vec!["겨울".to_owned(), "역".to_owned()]));
    // 날짜로 못 읽는 값은 버리지 않고 그 이름의 칸에 담는다. 글자 수 목표는 넣지 않는다
    assert_eq!(
        Value::Object(row("편지").props.clone()),
        json!({"synopsis": "지후가 편지를 읽는다.", "label": "지후 시점", "scene_status": "To Do", "include": "포함", "pov": "지후", "Story Date": "겨울 어느 날"})
    );
    // 포함 표시: 표시가 없는 글은 제외, 초고 그릇은 그대로, 초고 밖은 모두 제외
    let include = |t: &str| row(t).props.get("include").and_then(Value::as_str);
    assert_eq!(
        ["초고", "1장 겨울역", "버린 장면", "집", "인물", "민서", "자료", "시간표 메모", "다시 볼 장면"].map(include),
        [None, Some("포함"), Some("제외"), Some("포함"), Some("제외"), Some("제외"), Some("제외"), Some("제외"), Some("제외")]
    );
    // 쓰인 라벨과 상태만, 쓰인 차례로
    assert_eq!(got.labels, [("민서 시점".to_owned(), Some("#d9453b".to_owned())), ("지후 시점".to_owned(), Some("#2e80d6".to_owned()))]);
    assert_eq!(
        (got.statuses.as_slice(), got.fields.as_slice()),
        (["First Draft".to_owned(), "To Do".to_owned()].as_slice(), ["분위기", "등장인물", "Story Date"].map(String::from).as_slice())
    );
    assert!(got.collection_role);
    let (scene, letter) = (at("기차가 떠난다"), at("편지"));
    assert_eq!(
        got.links,
        [
            (scene, at("민서"), "cast"),
            (scene, at("역장"), "cast"),
            (scene, at("간이역"), "setting"),
            (at("다시 볼 장면"), scene, "bookmark"),
            (at("다시 볼 장면"), at("집"), "bookmark"),
        ]
    );
    assert_eq!(got.spots, [(Some(at("1장 겨울역")), scene, 12.5, 40.0), (Some(at("1장 겨울역")), letter, 310.0, -8.0)]);
    assert_eq!(
        got.skipped,
        [
            "휴지통의 글 1개",
            "글이 아닌 자료(PDF·그림 등) 1개",
            "스크리브너 스냅샷 1개",
            "줄거리 이미지로 보이는 그림 1개",
            "저장된 검색 컬렉션 1개",
            "글자 수 목표(Engram 의 목표는 단어 수) 1개"
        ]
    );
    assert!(got.notes[0].contains("굵게와 기울임만 남고") && got.notes[0].ends_with("빠진 것: 밑줄 1"), "{:?}", got.notes);
    assert!(got.notes[1].starts_with("날짜 칸의 값 1개는") && got.notes.len() == 2 && got.blockers.is_empty(), "{:?}", got.notes);

    // 폴더 이름이 기본 이름과 다르면 옵션으로 알려 준다. 원고 이름도 바꿀 수 있다
    let other = plan(&p, &Opts { title: Some("겨울역".to_owned()), characters: vec!["자료".to_owned()], places: vec![] });
    let memo = other.entries.iter().find(|e| e.title == "시간표 메모").unwrap();
    assert_eq!((other.title.as_str(), memo.role), ("겨울역", "character"));
}

#[test]
fn plan_without_include_marks_keeps_everything_in() {
    let scene = |title: &str| Item { id: title.to_owned(), title: title.to_owned(), body: "글".to_owned(), ..Item::default() };
    let draft =
        Item { id: "d".to_owned(), kind: Kind::Draft, title: "Draft".to_owned(), children: vec![scene("a"), scene("")], ..Item::default() };
    let got =
        plan(&Project { name: "p".to_owned(), id: "p".to_owned(), format: 3, roots: vec![draft], ..Project::default() }, &Opts::default());
    assert!(got.entries.iter().all(|e| !e.props.contains_key("include")), "{:?}", got.entries);
    assert_eq!(got.entries[2].title, "제목 없음");
    assert!(got.notes.iter().any(|n| n.contains("포함 표시가 하나도 없어")), "{:?}", got.notes);
}

/// 다시 읽어 견줄 때 쓰기가 싣지 않는 것(자유 배치 자리, 그림 표시, 버린 서식 수)을 지운다.
fn written(it: &Item) -> Item {
    Item { spots: Vec::new(), image: false, lost: Default::default(), children: it.children.iter().map(written).collect(), ..it.clone() }
}

#[test]
fn writes_a_closed_package_that_reads_back_the_same() {
    let p = pack::read(&fixture()).unwrap();
    let tmp = Tmp::new("scriv-write");
    let out = tmp.join("다시.scriv");
    pack::write(&p, &out).unwrap();
    assert!(out.join("다시.scrivx").is_file() && out.join("Files/version.txt").is_file() && pack::locked(&out).is_none());
    // 공식 앱은 Settings 가 없으면 열지 않는다. 견본도 같은 모양이어야 한다
    assert!(out.join("Settings/User").is_dir() && fixture().join("Settings/User").is_dir());
    let again = pack::read(&out).unwrap();
    assert_eq!(again.roots, p.roots.iter().map(written).collect::<Vec<_>>());
    // 라벨 색은 쓰인 라벨의 것만 싣는다
    assert_eq!((again.id, again.format, again.draft_target, again.colors.len()), (p.id.clone(), 3, p.draft_target, 2));
    assert_eq!(again.colors["민서 시점"], "#d9453b");
    // 있는 자리에는 쓰지 않는다
    let before = fs::read(out.join("다시.scrivx")).unwrap();
    assert!(pack::write(&p, &out).unwrap_err().contains("이미 있어요"));
    assert_eq!(fs::read(out.join("다시.scrivx")).unwrap(), before);
}

fn files(dir: &Path, base: &Path, out: &mut Vec<String>) {
    for e in fs::read_dir(dir).unwrap().flatten() {
        if e.path().is_dir() {
            files(&e.path(), base, out);
        } else {
            out.push(engram_core::nfc(&e.path().strip_prefix(base).unwrap().to_string_lossy()));
        }
    }
    out.sort();
}

#[test]
fn writes_an_rtf_tree_in_binder_order() {
    let p = pack::read(&fixture()).unwrap();
    let tmp = Tmp::new("scriv-tree");
    let out = tmp.join("tree");
    // 뿌리가 여럿이면 뿌리마다 폴더다. 자료와 휴지통 그릇은 싣지 않는다. 제목의 경로 글자는 공백으로 바꾼다
    let mut odd = p.clone();
    odd.roots[1].title = "인물/사람: 목록".to_owned();
    assert_eq!(pack::write_tree(&odd, &out).unwrap(), 7);
    let mut names = Vec::new();
    files(&out, &out, &mut names);
    assert_eq!(
        names,
        [
            "001 초고/001 1장 겨울역/001 기차가 떠난다.rtf",
            "001 초고/001 1장 겨울역/002 편지.rtf",
            "001 초고/001 1장 겨울역/003 버린 장면.rtf",
            "001 초고/002 2장/001 집.rtf",
            "002 인물 사람 목록/001 민서.rtf",
            "002 인물 사람 목록/002 역장.rtf",
            "003 장소/001 간이역.rtf",
        ]
        .map(String::from)
    );
    assert_eq!(rtf::to_markdown(&fs::read(out.join("001 초고/001 1장 겨울역/001 기차가 떠난다.rtf")).unwrap()).0, BODY);
    assert!(pack::write_tree(&p, &out).unwrap_err().contains("이미 있어요"));
}

/// 코어 크레이트는 이 모듈에 기대지 않는다(DESIGN.md 「모듈의 스키마와 서비스」). 기대는 쪽은 모듈이다.
#[test]
fn core_crates_do_not_depend_on_modules() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../crates");
    let mut seen = 0;
    for e in fs::read_dir(crates).unwrap().flatten() {
        let Ok(manifest) = fs::read_to_string(e.path().join("Cargo.toml")) else { continue };
        seen += 1;
        assert!(!manifest.contains("modules/") && !manifest.contains("engram-scriv"), "{} 가 모듈에 기댄다", e.path().display());
    }
    assert!(seen >= 5, "crates/ 를 못 읽음");
}

// ---------- 진짜 API 와 실행 파일 ----------

struct World {
    db: TestDb,
    tmp: Tmp,
    conf: PathBuf,
    port: u16,
    _api: Proc,
}

type Out = (i32, String, String);

impl World {
    fn new() -> World {
        let db = TestDb::migrated("scriv");
        let tmp = Tmp::new("scriv-e2e");
        let port = free_port();
        let s = |v: &str| toml::Value::String(v.to_owned());
        let conf = base().write(
            &tmp.join("engram.toml"),
            &[
                ("engram_url", s(&format!("http://127.0.0.1:{port}"))),
                ("engram_actors", toml::Value::Array(vec![s("mybot"), s("user")])),
                ("owner_actor", s("user")),
            ],
        );
        let mut cmd = Command::new(cargo_bin("engram-api", "engram"));
        cmd.args(["--config", &conf.to_string_lossy(), "--db", &db.name, "--port", &port.to_string()])
            .env_remove("ENGRAM_MODELS")
            .env("ENGRAM_SELF_HOST", base().primary_host())
            .stdout(Stdio::null())
            .stderr(fs::File::create(tmp.join("api.log")).unwrap());
        let mut api = Proc::spawn(&mut cmd);
        wait_port(&mut api, port, Duration::from_secs(10));
        World { db, tmp, conf, port, _api: api }
    }

    fn run(&self, args: &[&str]) -> Out {
        // 바깥 봇 토큰이 시험 API 에 가면 bad_token 이다(Proc::spawn 과 같다)
        let out = Command::new(env!("CARGO_BIN_EXE_engram-scriv"))
            .args(args)
            .env("ENGRAM_CONFIG", &self.conf)
            .env_remove("ENGRAM_TOKEN")
            .env_remove("ENGRAM_TOKEN_FILE")
            .current_dir(self.tmp.path())
            .output()
            .unwrap();
        (out.status.code().unwrap_or(-1), String::from_utf8(out.stdout).unwrap(), String::from_utf8(out.stderr).unwrap())
    }

    fn get(&self, path: &str) -> Value {
        let (st, b) = http::call(self.port, "GET", path, None);
        assert_eq!(st, 200, "{path}: {b}");
        b
    }

    fn count(&self, table: &str) -> i64 {
        self.db.scalar(&format!("select count(*) from {table}")).unwrap().parse().unwrap()
    }

    /// 그릇 바로 아래의 (id, 제목).
    fn kids(&self, parent: i64) -> Vec<(i64, String)> {
        let rows = self.get(&format!("/ms/children?id={parent}"));
        rows["items"].as_array().unwrap().iter().map(|r| (r["id"].as_i64().unwrap(), r["title"].as_str().unwrap().to_owned())).collect()
    }

    fn kid(&self, parent: i64, title: &str) -> i64 {
        self.kids(parent).into_iter().find(|k| k.1 == title).unwrap_or_else(|| panic!("#{parent} 아래 {title} 이 없음")).0
    }

    fn item(&self, id: i64) -> Value {
        self.get(&format!("/item?id={id}"))
    }
}

fn names(kids: &[(i64, String)]) -> Vec<&str> {
    kids.iter().map(|k| k.1.as_str()).collect()
}

#[test]
fn import_and_export() {
    let mut c = Checks::new("scriv");
    let w = World::new();
    let sample = fixture().to_string_lossy().into_owned();

    // 미리 보기는 아무것도 만들지 않는다. 틀도 올리지 않는다
    let rows = || (w.count("core.items"), w.count("core.documents"), w.count("core.types"), w.count("core.type_events"));
    let empty = rows();
    let (rc, out, err) = w.run(&["import", &sample]);
    c.check_d(
        "P1 미리 보기: 만들 글과 넣지 않는 것, 알아 둘 것을 보여 주고 아무것도 만들지 않는다",
        rc == 0
            && err.is_empty()
            && rows() == empty
            && empty.0 == 0
            && out.contains("→ 원고 「Sample」 (스크리브너 3 형식)")
            && out.contains("글 16개: 장 7 · 장면 5 · 인물 2 · 장소 1 · 컬렉션 1")
            && out.contains("초고 목표 50000단어")
            && out
                .contains("틀 「원고 글」에 더하는 것: 라벨 민서 시점 · 라벨 지후 시점 · 상태 First Draft · 상태 To Do · 역할 collection")
            && out.contains("태그: 겨울, 역")
            && out.contains("연결 5개(등장인물 2 · 장소 1 · 참조 2) · 자유 배치 자리 2개")
            && out.contains("- 휴지통의 글 1개")
            && out.contains("빠진 것: 밑줄 1")
            && out.contains("아직 아무것도 만들지 않았어요"),
        format!("{rc} {out} {err} {empty:?} {:?}", rows()),
    );
    let (rc, out, _) = w.run(&["import", &sample, "--json", "--title", "겨울역"]);
    let looked: Value = serde_json::from_str(&out).unwrap_or_default();
    c.check_d(
        "P2 미리 보기 --json: 글마다 역할과 칸, 넣지 않는 칸이 있다. 본문은 글자 수만 싣는다",
        rc == 0
            && looked["title"] == "겨울역"
            && looked["entries"]
                .as_array()
                .is_some_and(|e| e.len() == 16 && e.iter().all(|x| x["withheld"] == json!([]) && x.get("body").is_none()))
            && looked["entries"][2]["props"]["pov"] == "민서"
            && looked["entries"][2]["chars"] == json!(BODY.chars().count())
            && w.count("core.items") == 0,
        &out,
    );

    // 잠금 파일이 있으면 미리 보기도 적용도 거절한다
    let open = w.tmp.join("Open.scriv");
    copy(&fixture(), &open);
    fs::write(open.join("Files/user.lock"), "").unwrap();
    let open = open.to_string_lossy().into_owned();
    let (looked, applied) = (w.run(&["import", &open]), w.run(&["import", &open, "--apply", "--actor", "user"]));
    c.check_d(
        "L1 열려 있거나 잠긴 패키지는 종료 2 로 거절하고 까닭과 할 일을 말한다. 아무것도 만들지 않는다",
        [&looked, &applied]
            .iter()
            .all(|(rc, out, err)| *rc == 2 && out.is_empty() && err.contains("잠금 파일 Files/user.lock") && err.contains("닫은 뒤"))
            && w.count("core.items") == 0,
        format!("{looked:?} {applied:?}"),
    );
    let (rc, _, err) = w.run(&["import", &sample, "--apply"]);
    c.check_d("L2 --apply 에는 --actor 가 있어야 한다", rc == 2 && err.contains("--actor") && w.count("core.items") == 0, &err);
    let (rc, _, err) = w.run(&["import", &sample, "--ap", "--actor", "user"]);
    c.check_d(
        "L2a 잘린 --ap 는 적용으로 읽히지 않는다",
        rc == 2 && err.contains("unrecognized arguments: --ap") && w.count("core.items") == 0,
        &err,
    );

    // 비밀값으로 보이는 본문이 든 글 하나: 미리 보기가 알리고, 적용은 그 칸만 비우고 나머지를 넣는다
    let pkg = w.tmp.join("겨울역.scriv");
    copy(&fixture(), &pkg);
    fs::rename(pkg.join("Sample.scrivx"), pkg.join("겨울역.scrivx")).unwrap();
    let dropped = pack::read(&pkg).unwrap();
    let dropped = find(&dropped.roots, "버린 장면").id.clone();
    fs::write(pkg.join("Files/Data").join(&dropped).join("content.rtf"), "{\\rtf1\\ansi wifi password = hunter22}").unwrap();
    let pkg = pkg.to_string_lossy().into_owned();
    let (rc, out, _) = w.run(&["import", &pkg]);
    c.check_d(
        "P3 비밀값으로 보이는 본문은 미리 보기에서 그 글과 규칙을 알린다. 적용을 막지는 않는다",
        rc == 0
            && out.contains("- 「버린 장면」의 본문: 비밀값으로 보여요(password). 이 칸만 비우고 나머지는 넣어요")
            && !out.contains("적용을 막는 것")
            && w.count("core.items") == 0,
        &out,
    );

    let (rc, out, err) = w.run(&["import", &pkg, "--apply", "--actor", "user", "--json"]);
    let done: Value = serde_json::from_str(&out).unwrap_or_default();
    let project = done["project"].as_i64().unwrap_or(0);
    c.check_d(
        "A1 적용: 원고 하나와 글 16개를 만든다",
        rc == 0 && project > 0 && done["made"] == 16 && done["replayed"] == 0 && w.count("core.items") == 17,
        format!("{out} {err}"),
    );
    let head = w.item(project);
    let roots = w.kids(project);
    let draft = w.kid(project, "초고");
    let (ch1, ch2) = (w.kid(draft, "1장 겨울역"), w.kid(draft, "2장"));
    c.check_d(
        "A2 나무와 제목: 원고(틀 원고, 초고 목표) 아래 뿌리 그릇, 초고 아래 장, 장 아래 장면이 바인더 차례다. 휴지통과 PDF 는 없다",
        head["kind"] == "project"
            && head["type"] == "원고"
            && head["title"] == "겨울역"
            && head["props"]["draft_target"] == 50000
            && names(&roots) == ["초고", "인물", "장소", "자료", "컬렉션"]
            && names(&w.kids(draft)) == ["1장 겨울역", "2장"]
            && names(&w.kids(ch1)) == ["기차가 떠난다", "편지", "버린 장면"]
            && names(&w.kids(ch2)) == ["집"]
            && names(&w.kids(w.kid(project, "자료"))) == ["시간표 메모"],
        format!("{roots:?} {head}"),
    );
    let (scene, letter, cut, home) = (w.kid(ch1, "기차가 떠난다"), w.kid(ch1, "편지"), w.kid(ch1, "버린 장면"), w.kid(ch2, "집"));
    let s = w.item(scene);
    c.check_d(
        "A3 장면 하나: 본문(마크다운), 줄거리, 노트, 라벨, 상태, 키워드(태그), 목표, 시점·장소·이야기 날짜, 사용자 칸",
        s["type"] == "원고 글"
            && s["body"] == BODY
            && s["tags"] == json!(["겨울", "역"])
            && s["said_by"] == "user"
            && s["props"]
                == json!({"role": "scene", "synopsis": "민서가 탄 기차가 역을 떠난다.", "notes": "눈 묘사를 **더** 넣기", "label": "민서 시점",
                          "scene_status": "First Draft", "include": "포함", "target_words": 500, "pov": "민서", "place": "간이역",
                          "story_date": "2024-12-21", "분위기": "쓸쓸함", "등장인물": "민서, 역장"}),
        &s,
    );
    let l = w.item(letter);
    c.check_d(
        "A4 \\uN 으로 적힌 본문, 날짜로 못 읽은 값은 그 이름의 칸에, 글자 수 목표는 넣지 않는다",
        l["body"] == "지후는 편지를 읽었다.\n\n“돌아오지 마.”"
            && l["props"]["Story Date"] == "겨울 어느 날"
            && l["props"].get("target_words").is_none()
            && l["props"]["label"] == "지후 시점",
        &l,
    );
    let cut_item = w.item(cut);
    c.check_d(
        "A5 비밀값으로 보인 본문만 비었다. 그 글의 제목과 포함 표시(표시 없음 → 제외)는 들어갔다",
        cut_item["body"] == ""
            && cut_item["title"] == "버린 장면"
            && cut_item["props"]["include"] == "제외"
            && w.item(home)["props"]["include"] == "포함",
        &cut_item,
    );
    let frame = w.get("/types").as_array().unwrap().iter().find(|t| t["name"] == "원고 글").cloned().unwrap_or_default();
    let def = |name: &str| frame["props"].as_array().and_then(|p| p.iter().find(|x| x["name"] == name)).cloned().unwrap_or_default();
    let has = |name: &str, option: &str| def(name)["options"].as_array().is_some_and(|o| o.iter().any(|x| x == option));
    c.check_d(
        "A6 틀: 쓰인 라벨과 색, 상태, 역할 collection, 사용자 칸을 더했다. 있던 선택지는 그대로고 쓰이지 않은 라벨은 더하지 않았다",
        has("label", "민서 시점")
            && has("label", "지후 시점")
            && has("label", "빨강")
            && !has("label", "안 쓰는 라벨")
            && def("label")["colors"] == json!({"민서 시점": "#d9453b", "지후 시점": "#2e80d6"})
            && has("scene_status", "First Draft")
            && has("scene_status", "초고")
            && has("role", "collection")
            && ["분위기", "등장인물", "Story Date"].iter().all(|f| def(f)["format"] == "text"),
        &frame,
    );
    let who = w.kids(w.kid(project, "인물"));
    let place = w.kid(w.kid(project, "장소"), "간이역");
    let bundle = w.get(&format!("/ms/scene?id={scene}"));
    let sheets: Vec<(&str, &str)> =
        bundle["sheets"].as_array().unwrap().iter().map(|x| (x["kind"].as_str().unwrap(), x["title"].as_str().unwrap())).collect();
    c.check_d(
        "A7 시트: 인물·장소 폴더 아래 글은 역할이 character·place 이고, 장면과 cast·setting 으로 이어져 봇 문맥에 본문이 실린다",
        names(&who) == ["민서", "역장"]
            && who.iter().all(|k| w.item(k.0)["props"]["role"] == "character" && w.item(k.0)["props"]["include"] == "제외")
            && w.item(place)["props"]["role"] == "place"
            && sheets == [("cast", "민서"), ("cast", "역장"), ("setting", "간이역")]
            && bundle["sheets"][0]["body"] == "스물아홉. 왼손잡이.\n\n겨울을 싫어한다.",
        &bundle["sheets"],
    );
    let list = w.kid(w.kid(project, "컬렉션"), "다시 볼 장면");
    let marks: Vec<i64> =
        w.get(&format!("/ms/scene?id={list}"))["bookmarks"].as_array().unwrap().iter().map(|b| b["id"].as_i64().unwrap()).collect();
    let spots = w.get(&format!("/ms/spots?id={ch1}"));
    c.check_d(
        "A8 컬렉션은 역할 collection 인 글과 참조 연결(모은 차례), 자유 배치 자리는 그릇마다 채워 둔다",
        w.item(list)["props"]["role"] == "collection"
            && marks == [scene, home]
            && spots["spots"] == json!({scene.to_string(): [12.5, 40.0], letter.to_string(): [310.0, -8.0]}),
        format!("{marks:?} {spots}"),
    );
    let words = w.get(&format!("/ms/words?id={project}"));
    c.check_d("A9 글자 수는 포함된 글만 센다(시트와 자료, 제외한 장면은 빼고)", words["docs"] == 2 && words["target"] == 50000, &words);

    let before = (w.count("core.items"), w.count("core.links"), w.count("core.type_events"));
    let (rc, out, _) = w.run(&["import", &pkg, "--apply", "--actor", "user"]);
    c.check_d(
        "A10 같은 패키지를 같은 이름표로 다시 적용하면 만든 글을 그대로 두고 아무것도 늘지 않는다",
        rc == 0
            && out.contains("(새로 0 · 이미 있던 16)")
            && (w.count("core.items"), w.count("core.links"), w.count("core.type_events")) == before,
        &out,
    );

    // 내보내기 전에 한 글을 쪽이 나뉘는 길이로 바꾼다(읽기가 쪽을 이어 붙이는지)
    let long: String = (0..700).map(|i| format!("{i}번째 문단은 **길게** 이어진다.")).collect::<Vec<_>>().join("\n\n");
    let v = w.item(home)["version"].clone();
    let (st, b) =
        http::call(w.port, "PUT", "/item", Some(&json!({"actor": "user", "id": home, "expected_version": v, "changes": {"body": long}})));
    assert_eq!(st, 200, "{b}");

    let zip = w.tmp.join("out/겨울역.zip");
    fs::create_dir_all(zip.parent().unwrap()).unwrap();
    let zip_arg = zip.to_string_lossy().into_owned();
    let (rc, out, err) = w.run(&["export", &project.to_string(), "--out", &zip_arg]);
    let unzipped = w.tmp.join("unzipped");
    let ok = Command::new("/usr/bin/unzip").arg("-q").arg(&zip).arg("-d").arg(&unzipped).status().is_ok_and(|s| s.success());
    let mut listed = Vec::new();
    if ok {
        files(&unzipped, &unzipped, &mut listed);
    }
    let back = |rel: &str| rtf::to_markdown(&fs::read(unzipped.join(rel)).unwrap_or_default()).0;
    c.check_d(
        "E1 내보내기(기본): 포함된 글만 바인더 차례로 든 RTF 파일 나무 zip. 제외한 장면과 시트, 자료는 없고 본문이 그대로다",
        rc == 0
            && err.is_empty()
            && out.contains("글 5개")
            && out.contains("File ▸ Import ▸ Files…")
            && !w.tmp.join("out/겨울역").exists()
            && listed == ["겨울역/001 1장 겨울역/001 기차가 떠난다.rtf", "겨울역/001 1장 겨울역/002 편지.rtf", "겨울역/002 2장/001 집.rtf"]
            && back("겨울역/001 1장 겨울역/001 기차가 떠난다.rtf") == BODY
            && back("겨울역/002 2장/001 집.rtf") == long,
        format!("{rc} {out} {err} {listed:?}"),
    );
    let size = fs::metadata(&zip).map(|m| m.len()).unwrap_or(0);
    let again = w.run(&["export", &project.to_string(), "--out", &zip_arg]);
    let wrong = [
        w.run(&["export", &project.to_string(), "--out", "x.scriv"]),
        w.run(&["export", &scene.to_string(), "--out", "y.zip"]),
        w.run(&["export", "99999999", "--out", "z.zip"]),
    ];
    c.check_d(
        "E2 있는 자리에는 쓰지 않는다. 확장자가 안 맞거나 원고가 아니면 종료 2, 없는 id 는 찾을 수 없음이고 파일이 생기지 않는다",
        again.0 == 2
            && again.2.contains("이미 있어요")
            && fs::metadata(&zip).map(|m| m.len()).unwrap_or(1) == size
            && wrong[0].0 == 2
            && wrong[0].2.contains(".zip 로 끝나야")
            && wrong[1].0 == 2
            && wrong[1].2.contains("프로젝트가 아니에요")
            && wrong[2].0 == 2
            && wrong[2].2.contains("찾을 수 없어요")
            && ["x.scriv", "y.zip", "z.zip"].iter().all(|f| !w.tmp.join(f).exists()),
        format!("{again:?} {wrong:?}"),
    );

    let scriv = w.tmp.join("out/겨울역.scriv");
    let (rc, out, err) = w.run(&["export", &project.to_string(), "--out", &scriv.to_string_lossy(), "--format", "scriv"]);
    let p = pack::read(&scriv).unwrap_or_default();
    let s3 = if p.roots.is_empty() { Item::default() } else { find(&p.roots, "기차가 떠난다").clone() };
    c.check_d(
        "E3 닫힌 .scriv 로 내보내면 다시 읽을 수 있다: 초고 그릇 아래 포함된 글만, 본문·줄거리·노트·라벨·상태·키워드·목표·사용자 칸이 그대로다",
        rc == 0
            && err.is_empty()
            && out.contains("공식 맥 앱에서 바로 열어요")
            && p.roots.iter().map(|r| r.kind.clone()).collect::<Vec<_>>() == [Kind::Draft, Kind::Research, Kind::Trash]
            && p.roots[0].title == "초고"
            && titles(&p.roots[0].children) == ["1장 겨울역", "2장"]
            && titles(&p.roots[0].children[0].children) == ["기차가 떠난다", "편지"]
            && p.draft_target == Some(Target { n: 50000, words: true })
            && p.colors.get("민서 시점").map(String::as_str) == Some("#d9453b")
            && (s3.body.as_str(), s3.synopsis.as_str(), s3.notes.as_str()) == (BODY, "민서가 탄 기차가 역을 떠난다.", "눈 묘사를 **더** 넣기")
            && (s3.label.as_deref(), s3.status.as_deref(), s3.include, s3.target) == (Some("민서 시점"), Some("First Draft"), Some(true), Some(Target { n: 500, words: true }))
            && s3.keywords == ["겨울", "역"]
            && s3.custom == pairs(&[("시점", "민서"), ("장소", "간이역"), ("이야기 날짜", "2024-12-21"), ("분위기", "쓸쓸함"), ("등장인물", "민서, 역장")])
            && find(&p.roots, "집").body == long,
        format!("{rc} {out} {err} {s3:?}"),
    );
    // 내보낸 패키지를 다시 가져올 계획: 같은 칸으로 돌아온다
    let round = plan(&p, &Opts::default());
    let again = round.entries.iter().find(|e| e.title == "기차가 떠난다").cloned().unwrap_or_default();
    let mut want = s["props"].as_object().cloned().unwrap_or_default();
    want.shift_remove("role");
    c.check_d(
        "E4 왕복: 내보낸 패키지의 가져오기 계획은 그 장면의 칸·본문·태그가 Engram 에 있던 것과 같다(글 6개와 빈 자료 그릇)",
        again.props == want && again.body == BODY && again.tags == ["겨울", "역"] && again.role == "scene" && round.entries.len() == 7,
        format!("{again:?} {want:?} {:?}", round.entries.iter().map(|e| &e.title).collect::<Vec<_>>()),
    );

    // engram-cli 는 옆에 놓인 모듈 실행 파일에 인자를 넘기고 종료 코드를 그대로 돌려준다. 링크로 불러도 가리키는 곳 옆을 본다
    let (bin, alone) = (w.tmp.join("bin"), w.tmp.join("alone"));
    fs::create_dir_all(&bin).unwrap();
    fs::create_dir_all(&alone).unwrap();
    let cli = cargo_bin("engram-cli", "engram-cli");
    fs::copy(&cli, bin.join("engram-cli")).unwrap();
    fs::copy(&cli, alone.join("engram-cli")).unwrap();
    fs::copy(env!("CARGO_BIN_EXE_engram-scriv"), bin.join("engram-scriv")).unwrap();
    std::os::unix::fs::symlink(bin.join("engram-cli"), w.tmp.join("cli-link")).unwrap();
    let cli = |exe: PathBuf, args: &[&str]| -> Out {
        let out = Command::new(exe)
            .args(args)
            .env("ENGRAM_CONFIG", &w.conf)
            .env_remove("ENGRAM_TOKEN")
            .env_remove("ENGRAM_TOKEN_FILE")
            .output()
            .unwrap();
        (out.status.code().unwrap_or(-1), String::from_utf8(out.stdout).unwrap(), String::from_utf8(out.stderr).unwrap())
    };
    let direct = w.run(&["import", &sample]);
    let (through, refused) =
        (cli(w.tmp.join("cli-link"), &["ms", "import", &sample]), cli(w.tmp.join("cli-link"), &["ms", "import", &open]));
    let missing = cli(alone.join("engram-cli"), &["ms", "export", &project.to_string(), "--out", "c.zip"]);
    c.check_d(
        "C1 engram-cli ms import|export 는 옆의 모듈 실행 파일이 한다. 종료 코드를 그대로 돌려주고, 모듈이 없으면 종료 2 로 그렇게 말한다",
        direct.0 == 0
            && through == direct
            && refused.0 == 2
            && refused.2.contains("잠금 파일 Files/user.lock")
            && missing.0 == 2
            && missing.1.is_empty()
            && missing.2.contains("모듈 engram-scriv")
            && !w.tmp.join("c.zip").exists(),
        format!("{through:?} {refused:?} {missing:?}"),
    );
}
