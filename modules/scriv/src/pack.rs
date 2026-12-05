//! `.scriv` 패키지 읽기와 쓰기. 형식 명세는 공개되지 않았다. 여기 적힌 구조의 근거는 공식 포럼 스태프 글과 제3자 관찰,
//! 그리고 이 모듈의 시험 견본(`tests/fixtures`)뿐이다. 「확인 필요」는 닫힌 실제 샘플로 대조하지 못한 곳이다.
//!
//! 읽는 구조: 맨 위의 `<이름>.scrivx`(XML 색인)와 글 파일.
//! - 3 형식: `Files/Data/<UUID>/content.rtf`, `synopsis.txt`, `notes.rtf`
//! - 2 형식: `Files/Docs/<ID>.rtf`, `<ID>_synopsis.txt`, `<ID>_notes.rtf`

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use roxmltree::{Document, Node};

use crate::rtf::{self, Lost};

const IMAGES: [&str; 7] = ["png", "jpg", "jpeg", "gif", "tif", "tiff", "webp"];

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Kind {
    Draft,
    Research,
    Trash,
    Folder,
    #[default]
    Text,
    /// PDF, 그림, 웹 보관 같은 글이 아닌 자료. 적힌 `Type` 그대로다.
    Other(String),
}

/// 목표. 단위가 단어가 아니면 글자다.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Target {
    pub n: u64,
    pub words: bool,
}

/// 바인더 항목 하나. 라벨·상태·키워드·사용자 칸은 번호가 아니라 이름으로 풀어 둔다. 본문과 노트는 마크다운이다.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Item {
    pub id: String,
    pub kind: Kind,
    pub title: String,
    pub synopsis: String,
    pub notes: String,
    pub body: String,
    pub label: Option<String>,
    pub status: Option<String>,
    pub keywords: Vec<String>,
    /// (칸 제목, 값)
    pub custom: Vec<(String, String)>,
    /// `IncludeInCompile` 이 적혀 있을 때만 값이 있다.
    pub include: Option<bool>,
    pub target: Option<Target>,
    /// 자유 배치 자리: (바로 아래 글의 id, x, y)
    pub spots: Vec<(String, f64, f64)>,
    /// 줄거리 이미지로 보이는 그림 파일이 있다.
    pub image: bool,
    pub lost: Lost,
    pub children: Vec<Item>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Collection {
    pub title: String,
    pub items: Vec<String>,
    /// 저장된 검색이다(손으로 모은 목록이 아니다).
    pub search: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Project {
    pub name: String,
    pub id: String,
    /// 2 또는 3.
    pub format: u8,
    /// 라벨 이름 → `#rrggbb`
    pub colors: BTreeMap<String, String>,
    pub draft_target: Option<Target>,
    pub roots: Vec<Item>,
    pub collections: Vec<Collection>,
    pub snapshots: usize,
}

/// 열려 있거나 잠긴 패키지로 보이면 그 잠금 파일의 자리.
/// 스크리브너는 프로젝트를 여는 동안 `Files/user.lock` 을 둔다는 관찰이 있다(확인 필요: 파일 이름, 앱이 죽었을 때 남는지).
/// 그래서 패키지 맨 위와 `Files`, `Settings` 바로 아래의 `.lock` 파일은 모두 잠금으로 본다.
pub fn locked(pkg: &Path) -> Option<String> {
    ["", "Files", "Settings"].iter().find_map(|sub| {
        let mut names: Vec<String> =
            fs::read_dir(pkg.join(sub)).ok()?.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        names.sort();
        names.into_iter().find(|n| n.to_lowercase().ends_with(".lock")).map(|n| Path::new(sub).join(n).to_string_lossy().into_owned())
    })
}

fn kid<'a>(n: Node<'a, 'a>, name: &str) -> Option<Node<'a, 'a>> {
    n.children().find(|c| c.has_tag_name(name))
}

/// 바로 아래 글자만 모은다(아래 요소의 글자는 빼고).
fn text(n: Node) -> String {
    n.children().filter(Node::is_text).filter_map(|t| t.text()).collect::<String>().trim().to_owned()
}

fn named(n: Node) -> String {
    kid(n, "Title").map(text).filter(|t| !t.is_empty()).unwrap_or_else(|| text(n))
}

/// `0.99 0.2 0.2` 를 `#fc3333` 으로.
fn hex(rgb: &str) -> Option<String> {
    let v: Vec<f64> = rgb.split_whitespace().filter_map(|p| p.parse().ok()).collect();
    (v.len() >= 3)
        .then(|| v[..3].iter().map(|c| format!("{:02x}", (c.clamp(0.0, 1.0) * 255.0).round() as u8)).collect::<String>())
        .map(|h| format!("#{h}"))
}

fn rgb(hex: &str) -> Option<String> {
    let h = hex.strip_prefix('#').filter(|h| h.len() == 6 && h.is_ascii())?;
    let part = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).ok().map(|v| format!("{:.4}", f64::from(v) / 255.0));
    Some(format!("{} {} {}", part(0)?, part(2)?, part(4)?))
}

fn target(n: Node) -> Option<Target> {
    let count = text(n).parse::<u64>().ok().filter(|v| *v > 0)?;
    Some(Target { n: count, words: !n.attribute("Type").is_some_and(|t| t.eq_ignore_ascii_case("characters")) })
}

/// 항목 자신의 요소 전부. 아래 글(`Children`) 안은 보지 않는다.
fn own<'a>(n: Node<'a, 'a>, out: &mut Vec<Node<'a, 'a>>) {
    for c in n.children().filter(|c| c.is_element() && !c.has_tag_name("Children")) {
        out.push(c);
        own(c, out);
    }
}

/// 파일 이름에 그대로 쓰는 id. 경로를 벗어나는 글자가 있으면 그 글의 파일은 읽지도 쓰지도 않는다.
fn safe_id(id: &str) -> bool {
    !id.is_empty() && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

fn is_image(p: &Path) -> bool {
    p.extension().is_some_and(|e| IMAGES.contains(&e.to_string_lossy().to_lowercase().as_str()))
}

struct Reader<'a> {
    pkg: &'a Path,
    format: u8,
    labels: HashMap<String, String>,
    statuses: HashMap<String, String>,
    keywords: HashMap<String, String>,
    fields: HashMap<String, String>,
    ids: HashSet<String>,
}

impl Reader<'_> {
    /// 한 글의 본문·줄거리·노트 파일과, 그 곁의 그림 파일이 있는지.
    fn files(&self, id: &str) -> ([Option<Vec<u8>>; 3], bool) {
        if !safe_id(id) {
            return ([None, None, None], false);
        }
        let dir = if self.format == 3 { self.pkg.join("Files/Data").join(id) } else { self.pkg.join("Files/Docs") };
        let name = |v3: &str, v2: &str| dir.join(if self.format == 3 { v3.to_owned() } else { format!("{id}{v2}") });
        let read = |names: &[PathBuf]| names.iter().find_map(|p| fs::read(p).ok());
        let prefix = format!("{id}_");
        let image = fs::read_dir(&dir).is_ok_and(|d| {
            d.flatten().any(|e| is_image(&e.path()) && (self.format == 3 || e.file_name().to_string_lossy().starts_with(&prefix)))
        });
        (
            [
                read(&[name("content.rtf", ".rtf"), name("content.txt", ".txt")]),
                read(&[name("synopsis.txt", "_synopsis.txt")]),
                read(&[name("notes.rtf", "_notes.rtf")]),
            ],
            image,
        )
    }

    fn item(&mut self, n: Node) -> Item {
        let id = n.attribute("UUID").or(n.attribute("ID")).unwrap_or_default().to_owned();
        self.ids.insert(id.clone());
        let kind = match n.attribute("Type").unwrap_or("Text") {
            "DraftFolder" => Kind::Draft,
            "ResearchFolder" => Kind::Research,
            "TrashFolder" => Kind::Trash,
            "Folder" => Kind::Folder,
            "Text" => Kind::Text,
            other => Kind::Other(other.to_owned()),
        };
        let mut mine = Vec::new();
        own(n, &mut mine);
        let find = |name: &str| mine.iter().find(|e| e.has_tag_name(name)).copied();
        let all = |name: &'static str| mine.iter().filter(move |e| e.has_tag_name(name)).copied();
        let mut it = Item {
            title: kid(n, "Title").map(text).unwrap_or_default(),
            label: find("LabelID").and_then(|e| self.labels.get(&text(e)).cloned()),
            status: find("StatusID").and_then(|e| self.statuses.get(&text(e)).cloned()),
            keywords: all("KeywordID").filter_map(|e| self.keywords.get(&text(e)).cloned()).collect(),
            custom: all("MetaDataItem")
                .filter_map(|e| {
                    let (field, value) = (text(kid(e, "FieldID")?), text(kid(e, "Value")?));
                    (!value.is_empty()).then(|| (self.fields.get(&field).cloned().unwrap_or(field), value))
                })
                .collect(),
            include: find("IncludeInCompile").map(|e| text(e).eq_ignore_ascii_case("yes")),
            target: find("Target").and_then(target),
            // 확인 필요: 공식 포럼의 예는 그릇의 FreeformCorkboardDocuments 아래 IndexCardBinderID Position="x,y" 다.
            // 요소 이름이 판마다 다를 수 있어 Position 이 붙은 요소를 모두 본다
            spots: mine
                .iter()
                .filter_map(|e| {
                    let (x, y) = e.attribute("Position")?.split_once(',')?;
                    Some((text(*e), x.trim().parse().ok()?, y.trim().parse().ok()?))
                })
                .collect(),
            ..Item::default()
        };
        if !matches!(kind, Kind::Other(_)) {
            let ([body, synopsis, notes], image) = self.files(&id);
            let mut md = |raw: Option<Vec<u8>>| {
                let (text, lost) = raw.map(|r| rtf::to_markdown(&r)).unwrap_or_default();
                lost.into_iter().for_each(|(k, v)| *it.lost.entry(k).or_default() += v);
                text
            };
            (it.body, it.notes) = (md(body), md(notes));
            it.synopsis = synopsis.map(|s| encoding_rs::UTF_8.decode(&s).0.trim().to_owned()).unwrap_or_default();
            it.image = image;
        }
        it.children = kid(n, "Children")
            .map(|c| c.children().filter(|b| b.has_tag_name("BinderItem")).map(|b| self.item(b)).collect())
            .unwrap_or_default();
        Item { id, kind, ..it }
    }
}

/// 닫힌 패키지를 읽는다. 잠금 파일이 있으면 읽지 않는다. 패키지는 고치지 않는다.
pub fn read(pkg: &Path) -> Result<Project, String> {
    if !pkg.is_dir() {
        return Err(format!("{} 는 .scriv 패키지 폴더가 아니에요(zip 이면 먼저 풀어요)", pkg.display()));
    }
    let mut index: Vec<PathBuf> = fs::read_dir(pkg)
        .map_err(|e| e.to_string())?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "scrivx"))
        .collect();
    index.sort();
    let [index] = index.as_slice() else {
        return Err(format!("패키지 맨 위에 .scrivx 색인이 하나 있어야 해요({}개 있음)", index.len()));
    };
    if let Some(lock) = locked(pkg) {
        return Err(format!(
            "열려 있거나 잠긴 프로젝트로 보여요(잠금 파일 {lock}). 스크리브너에서 프로젝트를 닫은 뒤 다시 하세요. \
             닫았는데도 남아 있으면 패키지 사본에서 그 파일을 지우고 사본을 가져오세요"
        ));
    }
    let raw = fs::read(index).map_err(|e| format!("{}: {e}", index.display()))?;
    let xml = encoding_rs::UTF_8.decode(&raw).0;
    let doc = Document::parse(&xml).map_err(|e| format!("{} 를 XML 로 읽지 못했어요: {e}", index.display()))?;
    let root = doc.root_element();
    let binder = kid(root, "Binder").filter(|_| root.has_tag_name("ScrivenerProject"));
    let Some(binder) = binder else {
        return Err("ScrivenerProject 와 Binder 가 없어요. 스크리브너 색인이 아니에요".to_owned());
    };
    // 번호 → 이름. "없음" 자리(-1)는 싣지 않는다
    let table = |under: &str, leaf: &str| -> Vec<(String, Node)> {
        kid(root, under)
            .into_iter()
            .flat_map(|n| n.descendants().filter(|d| d.has_tag_name(leaf)).collect::<Vec<_>>())
            .filter_map(|n| Some((n.attribute("ID").filter(|id| *id != "-1")?.to_owned(), n)))
            .collect()
    };
    let titles = |rows: &[(String, Node)]| rows.iter().map(|(id, n)| (id.clone(), named(*n))).filter(|(_, t)| !t.is_empty()).collect();
    let labels = table("LabelSettings", "Label");
    let format = if pkg.join("Files/Data").is_dir() { 3 } else { 2 };
    let mut r = Reader {
        pkg,
        format,
        labels: titles(&labels),
        statuses: titles(&table("StatusSettings", "Status")),
        keywords: titles(&table("Keywords", "Keyword")),
        fields: titles(&table("CustomMetaDataSettings", "MetaDataField")),
        ids: HashSet::new(),
    };
    let roots = binder.children().filter(|b| b.has_tag_name("BinderItem")).map(|b| r.item(b)).collect();
    // 확인 필요: 컬렉션 안 항목 목록의 요소 이름. 잎 요소의 글자가 바인더 id 와 같으면 그 항목으로 본다
    let collections = kid(root, "Collections")
        .into_iter()
        .flat_map(|n| n.descendants().filter(|d| d.has_tag_name("Collection")).collect::<Vec<_>>())
        .filter(|c| c.attribute("Type") != Some("Binder"))
        .map(|c| Collection {
            title: c.attribute("Title").map(str::to_owned).unwrap_or_else(|| named(c)),
            items: c
                .descendants()
                .filter(|d| d.is_element() && !d.children().any(|k| k.is_element()))
                .map(text)
                .filter(|t| r.ids.contains(t))
                .collect(),
            search: c.attribute("Type") == Some("SearchResults") || c.descendants().any(|d| d.has_tag_name("SearchSettings")),
        })
        .collect();
    let name = engram_core::nfc(&pkg.file_stem().unwrap_or_default().to_string_lossy());
    Ok(Project {
        id: root.attribute("Identifier").filter(|i| !i.is_empty()).unwrap_or(&name).to_owned(),
        name,
        format,
        colors: labels
            .iter()
            .filter_map(|(id, n)| {
                Some((
                    r.labels.get(id)?.clone(),
                    n.attribute("Color").map(str::to_owned).or(kid(*n, "Color").map(text)).and_then(|c| hex(&c))?,
                ))
            })
            .collect(),
        draft_target: kid(root, "ProjectTargets").and_then(|t| kid(t, "DraftTarget")).and_then(target),
        roots,
        collections,
        snapshots: fs::read_dir(pkg.join("Snapshots"))
            .map_or(0, |d| d.flatten().filter(|e| !e.file_name().to_string_lossy().starts_with('.')).count()),
    })
}

fn x(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// 쓰는 동안 이름에 번호를 매긴다. 처음 나온 차례대로 1부터다.
#[derive(Default)]
struct Numbered(Vec<String>);

impl Numbered {
    fn id(&mut self, name: &str) -> usize {
        self.0.iter().position(|n| n == name).unwrap_or_else(|| {
            self.0.push(name.to_owned());
            self.0.len() - 1
        }) + 1
    }
}

#[derive(Default)]
struct Writer {
    labels: Numbered,
    statuses: Numbered,
    keywords: Numbered,
    fields: Numbered,
    stamp: String,
}

impl Writer {
    fn item(&mut self, it: &Item, depth: usize, out: &Path, xml: &mut String) -> Result<(), String> {
        if !safe_id(&it.id) {
            return Err(format!("글 id 를 파일 이름으로 쓸 수 없어요: {}", it.id));
        }
        let pad = "    ".repeat(depth);
        let kind = match &it.kind {
            Kind::Draft => "DraftFolder",
            Kind::Research => "ResearchFolder",
            Kind::Trash => "TrashFolder",
            Kind::Folder => "Folder",
            Kind::Text => "Text",
            Kind::Other(t) => t,
        };
        let mut meta = String::new();
        if it.include == Some(true) {
            meta.push_str("<IncludeInCompile>Yes</IncludeInCompile>");
        }
        if let Some(l) = &it.label {
            meta.push_str(&format!("<LabelID>{}</LabelID>", self.labels.id(l)));
        }
        if let Some(s) = &it.status {
            meta.push_str(&format!("<StatusID>{}</StatusID>", self.statuses.id(s)));
        }
        if !it.custom.is_empty() {
            let rows: String = it
                .custom
                .iter()
                .map(|(k, v)| format!("<MetaDataItem><FieldID>f{}</FieldID><Value>{}</Value></MetaDataItem>", self.fields.id(k), x(v)))
                .collect();
            meta.push_str(&format!("<CustomMetaData>{rows}</CustomMetaData>"));
        }
        xml.push_str(&format!(
            "{pad}<BinderItem UUID=\"{}\" Type=\"{}\" Created=\"{}\" Modified=\"{}\">\n{pad}    <Title>{}</Title>\n{pad}    <MetaData>{meta}</MetaData>\n",
            x(&it.id),
            x(kind),
            self.stamp,
            self.stamp,
            x(&it.title)
        ));
        if !it.keywords.is_empty() {
            let rows: String = it.keywords.iter().map(|k| format!("<KeywordID>{}</KeywordID>", self.keywords.id(k))).collect();
            xml.push_str(&format!("{pad}    <Keywords>{rows}</Keywords>\n"));
        }
        if let Some(t) = it.target {
            xml.push_str(&format!("{pad}    <Target Type=\"{}\">{}</Target>\n", if t.words { "Words" } else { "Characters" }, t.n));
        }
        let dir = out.join("Files/Data").join(&it.id);
        let rich = |md: &str| if md.is_empty() { String::new() } else { rtf::from_markdown(md) };
        for (name, data) in [("content.rtf", rich(&it.body)), ("synopsis.txt", it.synopsis.clone()), ("notes.rtf", rich(&it.notes))] {
            if !data.is_empty() {
                fs::create_dir_all(&dir).and_then(|()| fs::write(dir.join(name), data)).map_err(|e| format!("{}: {e}", dir.display()))?;
            }
        }
        if !it.children.is_empty() {
            xml.push_str(&format!("{pad}    <Children>\n"));
            for c in &it.children {
                self.item(c, depth + 2, out, xml)?;
            }
            xml.push_str(&format!("{pad}    </Children>\n"));
        }
        xml.push_str(&format!("{pad}</BinderItem>\n"));
        Ok(())
    }
}

/// 새 닫힌 패키지를 3 형식 모양으로 쓴다. `out` 이 이미 있으면 쓰지 않는다(있는 패키지는 열려 있을 수 있다).
/// 확인 필요: 이 함수가 쓴 패키지를 공식 맥 앱으로 열어 보지는 못했다. 자유 배치 자리와 컬렉션은 쓰지 않는다.
pub fn write(p: &Project, out: &Path) -> Result<(), String> {
    if out.exists() {
        return Err(format!("{} 가 이미 있어요. 있는 패키지는 고치지 않아요. 새 이름을 주세요", out.display()));
    }
    // 공식 맥 앱은 Files, Files/Data, Settings 가 다 있어야 연다. 견본에 빈 Settings/User 를 더하니 열렸다(2026-11-25).
    // 확인 필요: Settings 만 있어도 열리는지(앱이 User 를 스스로 만드는 것으로 보인다)
    fs::create_dir_all(out.join("Files/Data"))
        .and_then(|()| fs::create_dir_all(out.join("Settings/User")))
        .map_err(|e| format!("{}: {e}", out.display()))?;
    let stamp = format!("{} {}", engram_core::local_stamp().replace('T', " "), engram_core::local_zone());
    let mut w = Writer { stamp: stamp.clone(), ..Writer::default() };
    let mut binder = String::new();
    for it in &p.roots {
        w.item(it, 2, out, &mut binder)?;
    }
    let rows = |names: &[String], f: &dyn Fn(usize, &str) -> String| names.iter().enumerate().map(|(i, n)| f(i + 1, n)).collect::<String>();
    let labels = rows(&w.labels.0, &|i, n| {
        let color = p.colors.get(n).and_then(|c| rgb(c)).map(|c| format!(" Color=\"{c}\"")).unwrap_or_default();
        format!("            <Label ID=\"{i}\"{color}>{}</Label>\n", x(n))
    });
    let statuses = rows(&w.statuses.0, &|i, n| format!("            <Status ID=\"{i}\">{}</Status>\n", x(n)));
    let keywords = rows(&w.keywords.0, &|i, n| format!("        <Keyword ID=\"{i}\"><Title>{}</Title></Keyword>\n", x(n)));
    let fields =
        rows(&w.fields.0, &|i, n| format!("        <MetaDataField ID=\"f{i}\" Type=\"Text\"><Title>{}</Title></MetaDataField>\n", x(n)));
    let draft = p
        .draft_target
        .map(|t| format!("        <DraftTarget Type=\"{}\">{}</DraftTarget>\n", if t.words { "Words" } else { "Characters" }, t.n))
        .unwrap_or_default();
    let xml = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"no\"?>\n\
         <ScrivenerProject Template=\"No\" Version=\"2.0\" Identifier=\"{}\" Creator=\"engram-scriv\" Modified=\"{stamp}\">\n    <Binder>\n{binder}    </Binder>\n\
         \x20   <LabelSettings>\n        <Title>Label</Title>\n        <DefaultLabelID>-1</DefaultLabelID>\n        <Labels>\n            <Label ID=\"-1\">No Label</Label>\n{labels}        </Labels>\n    </LabelSettings>\n\
         \x20   <StatusSettings>\n        <Title>Status</Title>\n        <DefaultStatusID>-1</DefaultStatusID>\n        <StatusItems>\n            <Status ID=\"-1\">No Status</Status>\n{statuses}        </StatusItems>\n    </StatusSettings>\n\
         \x20   <Keywords>\n{keywords}    </Keywords>\n    <CustomMetaDataSettings>\n{fields}    </CustomMetaDataSettings>\n    <ProjectTargets>\n{draft}    </ProjectTargets>\n</ScrivenerProject>\n",
        x(&p.id)
    );
    let name = out.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    // 확인 필요: 3 형식 패키지의 Files/version.txt 값(관찰된 값은 23)
    fs::write(out.join(format!("{name}.scrivx")), xml)
        .and_then(|()| fs::write(out.join("Files/version.txt"), "23"))
        .map_err(|e| format!("{}: {e}", out.display()))
}

/// 파일 이름으로 쓸 제목. 경로 글자와 제어 글자를 빼고 80자로 자른다.
fn file_title(title: &str) -> String {
    let t: String = title.chars().map(|c| if c.is_control() || "/\\:".contains(c) { ' ' } else { c }).collect();
    let t: String = t.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(80).collect();
    if t.is_empty() { "제목 없음".to_owned() } else { t }
}

fn tree(items: &[Item], dir: &Path, made: &mut usize) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let texts = items.iter().filter(|it| !matches!(it.kind, Kind::Research | Kind::Trash | Kind::Other(_)));
    for (i, it) in texts.enumerate() {
        let name = format!("{:03} {}", i + 1, file_title(&it.title));
        if !it.body.is_empty() || it.children.is_empty() {
            let file = dir.join(format!("{name}.rtf"));
            fs::write(&file, rtf::from_markdown(&it.body)).map_err(|e| format!("{}: {e}", file.display()))?;
            *made += 1;
        }
        if !it.children.is_empty() {
            tree(&it.children, &dir.join(&name), made)?;
        }
    }
    Ok(())
}

/// 공식 앱이 가져올 수 있는 RTF 파일 나무를 새 폴더에 쓴다. 폴더가 그릇이고 파일이 글이다.
/// 이름 앞의 세 자리 번호가 바인더 차례다. 줄거리와 라벨 같은 정보는 싣지 않는다. 돌려주는 것은 쓴 파일 수.
pub fn write_tree(p: &Project, out: &Path) -> Result<usize, String> {
    if out.exists() {
        return Err(format!("{} 가 이미 있어요. 새 이름을 주세요", out.display()));
    }
    let mut made = 0;
    // 초고 그릇 하나만 있으면 그 안을 맨 위에 편다
    let top = match p.roots.iter().filter(|r| !matches!(r.kind, Kind::Research | Kind::Trash)).collect::<Vec<_>>().as_slice() {
        [one] if one.body.is_empty() => &one.children,
        _ => &p.roots,
    };
    tree(top, out, &mut made)?;
    Ok(made)
}
