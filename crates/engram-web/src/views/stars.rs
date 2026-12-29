//! 별자리(`/about`, 화면 2·3·5·6). 별은 노트 주제(영역)다. API `GET /stars`(지도)와 `GET /star`(별 하나, 별 밖)를 부른다.
//!
//! - `/about`: 지도(가운데 나, 둘레에 큰 별 8개까지)와 큰 별 목록. 큰 별은 고정(설정 star_pins) 먼저, 그다음 수가 많은 차례다.
//!   남은 맨 위 별은 작은 별이다.
//! - `/about/<별>`, `/about/<큰 별>/<아래 별>`: 별 판. 할 일, 일정, 노트(50개씩, 다음 쪽은 `?cursor=`), 작업일지, 붙인 묶음(봇, 나누기).
//!   큰 별은 아래 별 것까지 싣고 줄마다 어느 아래 별 것인지 적는다. `?own=1` 은 아래 별 밖의 노트만이다.
//! - `/about/_small`, `/about/_floating`, `/about/_memory`, `/about/_meals`: 지도 밖의 별, 어느 별에도 없는 것, 기억, 식단.
//! - 넓은 화면(1200 이상)에서 별 판은 왼쪽에 지도를 둔다. 지도는 `/about?part=map` 조각을 그 칸이 보일 때만 읽는다(그 폭 밖에서는 읽지 않는다).
//! - 나누기(사람만, 맨 위 별): 별 머리의 「나누기」가 `?split=1` 양식(새 아래 별 이름, 묶음과 노트 고르기)을 연다. 아래 별에 없는
//!   노트가 기준(설정 star_split_at, 기본 100)을 넘으면 머리 아래에 권하기 카드를 두고(묶음 하나로 바로 나누기, 골라서, 넘기기),
//!   봇이 남긴 나누기 제안이 있으면 그 제안을 묻는다. 나눈 뒤에는 이 별 판에 그 묶음을 되돌리는 단추가 뜬다.
//! - 고치기(사람만): 별 머리의 「고치기」가 `?fix=1` 양식을 연다. 이 판의 노트(쪽마다 50개)를 골라 떼거나 다른 별로 옮긴다.
//!   큰 별 판이면 아래 별에 붙은 것도 함께 뗀다. 한 번이 묶음 하나라 알림의 되돌리기로 되돌린다. 항목 화면의 별 고치기도
//!   옮길 별 목록(`targets`)을 여기서 가져간다.
//! - 이름 바꾸기(사람만): `?rename=1` 양식. 옛 이름은 별칭으로 남는다. 바꾼 뒤에는 새 이름의 판으로 가서 되돌리기를 띄운다.
//! - 합치기(사람만, 산 별): `?merge=1` 양식에서 합칠 별을 고르면(`into=`, 쓰지 않는 GET) 같은 화면에 미리 보기(API `GET /stars/merge`):
//!   옮겨 갈 노트 새것 20개와 그 밖의 수, 따라갈 아래 별, 두 별에 다 있는 노트, 고정, 거절 까닭, 반대로 합치기. 합치면 합친 별 판으로 가서
//!   알림의 되돌리기를 띄운다. 합쳐 보관한 별 판은 합친 별로 가는 길을 둔다. 봇은 합치기를 제안만 한다(다음 판).
//! - 고정 바꾸기·붙이기는 동작 표에 있고 처리기는 다음 판이다. 봇 묶음 되돌리기는 묶음 화면에서 한다
//!   (별 판에서 누르면 그 묶음이 다른 별에 붙인 것까지 한꺼번에 되돌아가서다).

use engram_core::json::Value;
use jiff::Timestamp;
use jiff::civil::Date;

use crate::Web;
use crate::actions::find;
use crate::api::{ApiFail, bearer};
use crate::doc::{
    Act, Block, Chip, Doc, FixForm, Group, Kind, MapStar, MapView, MergeForm, MergePlan, Pick, RenameForm, Row, Section, SplitCard,
    SplitForm, StarGroup, StarHead, StarsPage, Style, Tab, Toast, You,
};
use crate::guard::Caller;
use crate::views::proposal::who_of;
use crate::words;

pub const PATH: &str = "/about";
pub const PREFIX: &str = "/about/";
/// 지도 둘레 자리 수.
pub const RING: usize = 8;
/// 별 판의 곁 지도 조각.
pub const PART: &str = "map";

fn get<'a>(v: &'a Value, k: &str) -> Option<&'a Value> {
    match v {
        Value::Dict(m) => m.get(k),
        _ => None,
    }
}

fn s<'a>(v: &'a Value, k: &str) -> Option<&'a str> {
    match get(v, k) {
        Some(Value::Str(x)) => Some(x),
        _ => None,
    }
}

fn int(v: &Value, k: &str) -> Option<String> {
    match get(v, k) {
        Some(Value::Int(n)) => Some(n.clone()),
        _ => None,
    }
}

fn count(v: &Value, k: &str) -> usize {
    int(v, k).and_then(|n| n.parse().ok()).unwrap_or(0)
}

fn truthy(v: &Value, k: &str) -> bool {
    matches!(get(v, k), Some(Value::Bool(true)))
}

fn list<'a>(v: &'a Value, k: &str) -> &'a [Value] {
    match get(v, k) {
        Some(Value::List(l)) => l,
        _ => &[],
    }
}

/// 화면 하나. 별 이름은 주소에서 푼 것이다.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    Map,
    Small,
    Floating,
    Memory,
    Meals,
    /// 루틴(`/about/_routines`, 옛 화면 /routines 에서 옮김).
    Routines,
    /// 주간 리뷰(`/about/_review`, 옛 화면 /review 에서 옮김).
    Review,
    /// (맨 앞 이름, 그 아래 이름).
    Star(String, Option<String>),
}

/// 주소 조각에 넣는 별 이름. 글자, 숫자, `-`, `_`, `.` 말고는 퍼센트로 싼다(이름의 `/` 도 싸여 길이 갈리지 않는다).
fn seg(name: &str) -> String {
    let mut out = String::new();
    for b in name.bytes() {
        match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' => out.push(b as char),
            b => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// 별 판 주소. 살아 있는 큰 별 아래면 그 이름을 앞에 둔다.
pub fn href(name: &str, parent: Option<&str>) -> String {
    match parent {
        Some(p) => format!("{PREFIX}{}/{}", seg(p), seg(name)),
        None => format!("{PREFIX}{}", seg(name)),
    }
}

/// 주소 조각의 별 이름. 비었거나 100자를 넘거나 `/`·제어 글자가 있거나 `_` 로 시작하면(별 밖 판 자리) 없다.
fn name_of(raw: &str) -> Option<String> {
    let n = engram_core::url::unquote(raw);
    let ok = !n.trim().is_empty() && n.chars().count() <= 100 && !n.starts_with('_') && !n.chars().any(|c| c == '/' || c.is_control());
    ok.then_some(n)
}

/// 별 판 주소인지(되돌아갈 곳으로 받을 때). 이 모듈이 만드는 꼴 그대로여야 한다.
pub fn is_board(path: &str) -> bool {
    match target(path) {
        Some(Target::Star(a, b)) => match b {
            Some(b) => href(&b, Some(&a)) == path,
            None => href(&a, None) == path,
        },
        _ => false,
    }
}

/// 주소(끝말 `.md`·`.json` 은 떼고 본다)의 화면.
pub fn target(path: &str) -> Option<Target> {
    let raw = path.strip_suffix(".md").or_else(|| path.strip_suffix(".json")).unwrap_or(path);
    if raw == PATH {
        return Some(Target::Map);
    }
    let rest = raw.strip_prefix(PREFIX)?;
    let parts: Vec<&str> = rest.split('/').collect();
    match parts.as_slice() {
        ["_small"] => Some(Target::Small),
        ["_floating"] => Some(Target::Floating),
        ["_memory"] => Some(Target::Memory),
        ["_meals"] => Some(Target::Meals),
        ["_routines"] => Some(Target::Routines),
        ["_review"] => Some(Target::Review),
        [a] => Some(Target::Star(name_of(a)?, None)),
        [a, b] => Some(Target::Star(name_of(a)?, Some(name_of(b)?))),
        _ => None,
    }
}

/// 지도의 별 하나(`/stars` 의 줄).
#[derive(Clone, Debug)]
struct Star {
    id: String,
    name: String,
    parent: Option<String>,
    notes: usize,
    tasks: usize,
    events: usize,
    logs: usize,
    today: usize,
    total: usize,
    /// 나누기를 권할 때(맨 위 별이고 아래 별에 없는 노트가 기준을 넘음).
    split_due: bool,
}

fn stars_of(map: &Value) -> Vec<Star> {
    list(map, "stars")
        .iter()
        .filter_map(|x| {
            Some(Star {
                id: int(x, "id")?,
                name: s(x, "name")?.to_owned(),
                parent: int(x, "parent_id"),
                notes: count(x, "notes"),
                tasks: count(x, "tasks"),
                events: count(x, "events"),
                logs: count(x, "logs"),
                today: count(x, "today"),
                total: count(x, "total"),
                split_due: truthy(x, "split_due"),
            })
        })
        .collect()
}

/// 맨 위 별을 지도 둘레(고정 먼저, 그다음 수가 많은 차례로 8개까지)와 작은 별로 가른다.
fn ring(stars: &[Star], pins: &[String]) -> (Vec<Star>, Vec<Star>) {
    let mut top: Vec<Star> = stars.iter().filter(|x| x.parent.is_none()).cloned().collect();
    top.sort_by(|a, b| b.total.cmp(&a.total).then_with(|| a.name.cmp(&b.name)));
    let mut on: Vec<Star> = pins.iter().filter_map(|p| top.iter().find(|x| &x.id == p).cloned()).collect();
    for x in &top {
        if on.len() >= RING {
            break;
        }
        if !on.iter().any(|o| o.id == x.id) {
            on.push(x.clone());
        }
    }
    let small = top.into_iter().filter(|x| !on.iter().any(|o| o.id == x.id)).collect();
    (on, small)
}

fn kids<'a>(stars: &'a [Star], id: &str) -> Vec<&'a Star> {
    let mut k: Vec<&Star> = stars.iter().filter(|x| x.parent.as_deref() == Some(id)).collect();
    k.sort_by(|a, b| b.total.cmp(&a.total).then_with(|| a.name.cmp(&b.name)));
    k
}

fn parent_name<'a>(stars: &'a [Star], x: &Star) -> Option<&'a str> {
    let p = x.parent.as_deref()?;
    stars.iter().find(|y| y.id == p).map(|y| y.name.as_str())
}

fn star_href(stars: &[Star], x: &Star) -> String {
    href(&x.name, parent_name(stars, x))
}

/// 별 줄의 둘째 줄: 있는 것만 센다.
fn counts_line(notes: usize, tasks: usize, events: usize, logs: usize) -> Vec<String> {
    let mut out = Vec::new();
    for (label, n) in [(words::KIND_NOTE, notes), (words::KIND_TASK, tasks), (words::KIND_EVENT, events), (words::KIND_LOG, logs)] {
        if n > 0 {
            out.push(words::star_count(label, n));
        }
    }
    out
}

fn star_row(stars: &[Star], x: &Star) -> Row {
    let mut r = Row::new(Kind::Star, x.name.clone());
    r.id = Some(x.id.clone());
    r.href = Some(star_href(stars, x));
    r.meta = counts_line(x.notes, x.tasks, x.events, x.logs);
    let k = kids(stars, &x.id).len();
    if k > 0 {
        r.meta.push(words::star_count(words::STARS_SUB, k));
    }
    if x.today > 0 {
        r.meta.push(words::star_today(x.today));
    }
    if x.split_due {
        r.meta.push(words::SPLIT_DUE.to_owned());
    }
    if r.meta.is_empty() {
        r.meta.push(words::star_total(0));
    }
    r
}

fn map_star(stars: &[Star], x: &Star, here: Option<&str>) -> MapStar {
    MapStar {
        id: x.id.clone(),
        name: x.name.clone(),
        href: star_href(stars, x),
        total: x.total,
        today: x.today,
        here: here == Some(x.id.as_str()),
    }
}

/// 지도 아래 칩: 프로젝트, 사람, 떠 있는 것, 작은 별, 기억, 식단, 루틴, 주간 리뷰.
fn map_chips(map: &Value, small: usize, here: Option<&Target>) -> Vec<Chip> {
    let f = get(map, "floating").cloned().unwrap_or(Value::Null);
    let float = count(&f, "notes") + count(&f, "tasks") + count(&f, "events");
    vec![
        // 프로젝트, 거래처, 저장소 목록(옛 화면 「분류」). 별 판은 그 별에 붙은 것을 「프로젝트」 구역에 보인다
        Chip { code: "projects", label: words::PJ_TITLE.to_owned(), count: None, href: super::projects::PATH.to_owned(), here: false },
        // 사람과 장소(옛 화면 「사람과 장소」). 별 밖에서 할 일과 일정에 이어진다
        Chip { code: "people", label: words::WHO_TITLE.to_owned(), count: None, href: super::people::PATH.to_owned(), here: false },
        Chip {
            code: "floating",
            label: words::STARS_FLOATING.to_owned(),
            count: Some(float),
            href: format!("{PREFIX}_floating"),
            here: here == Some(&Target::Floating),
        },
        Chip {
            code: "small",
            label: words::STARS_SMALL.to_owned(),
            count: Some(small),
            href: format!("{PREFIX}_small"),
            here: here == Some(&Target::Small),
        },
        Chip {
            code: "memory",
            label: words::STARS_MEMORY.to_owned(),
            count: Some(count(map, "memories")),
            href: format!("{PREFIX}_memory"),
            here: here == Some(&Target::Memory),
        },
        Chip {
            code: "meals",
            label: words::STARS_MEALS.to_owned(),
            count: None,
            href: format!("{PREFIX}_meals"),
            here: here == Some(&Target::Meals),
        },
        Chip {
            code: "routines",
            label: words::RT_TITLE.to_owned(),
            count: None,
            href: format!("{PREFIX}_routines"),
            here: here == Some(&Target::Routines),
        },
        Chip {
            code: "review",
            label: words::RV_TITLE.to_owned(),
            count: None,
            href: format!("{PREFIX}_review"),
            here: here == Some(&Target::Review),
        },
    ]
}

fn pins_of(map: &Value) -> Vec<String> {
    list(map, "pins").iter().filter_map(|p| if let Value::Int(n) = p { Some(n.clone()) } else { None }).collect()
}

/// 지도 하나. `at` 이 아래 별이 있는 별이면 그 별 안(가운데 그 별, 둘레 아래 별), 아래 별이면 그 큰 별 안이다.
fn map_view(map: &Value, at: Option<&str>, page: Option<&Target>) -> MapView {
    let stars = stars_of(map);
    let (on, small) = ring(&stars, &pins_of(map));
    let at_star = at.and_then(|a| stars.iter().find(|x| x.id == a));
    let inside = at_star.and_then(|x| if kids(&stars, &x.id).is_empty() { x.parent.as_deref() } else { Some(x.id.as_str()) });
    if let Some(big) = inside.and_then(|b| stars.iter().find(|x| x.id == b)) {
        return MapView {
            center: (big.name.clone(), star_href(&stars, big)),
            center_here: at == Some(big.id.as_str()),
            stars: kids(&stars, &big.id).into_iter().take(RING).map(|x| map_star(&stars, x, at)).collect(),
            chips: vec![Chip { code: "map", label: words::STARS_BACK.to_owned(), count: None, href: PATH.to_owned(), here: false }],
        };
    }
    MapView {
        center: (words::MAP_ME.to_owned(), crate::views::now::PATH.to_owned()),
        center_here: false,
        stars: on.iter().map(|x| map_star(&stars, x, at)).collect(),
        chips: map_chips(map, small.len(), page),
    }
}

fn today_of(web: &Web) -> Date {
    web.clock.now().to_zoned_datetime(web.cfg.tz.clone()).date()
}

fn fail(e: &ApiFail) -> Doc {
    match e {
        ApiFail::Refused(404, _) => Doc::fail(404, "not_found", None),
        e => {
            let (code, why) = e.status();
            Doc::fail(code, why, None)
        }
    }
}

/// 화면이 받는 물음.
#[derive(Clone, Debug, Default)]
pub struct Ask<'a> {
    pub cursor: Option<&'a str>,
    pub own: bool,
    /// 나누기 양식을 연다(`?split=1`). 채워 둘 이름(`name`)과 고른 것(`g`, `n`)을 함께 받는다(거절된 뒤 다시 열 때).
    pub split: bool,
    pub name: Option<&'a str>,
    /// 고른 묶음(`g`)과 노트(`n`).
    pub groups: Vec<&'a str>,
    pub notes: Vec<&'a str>,
    /// 쓰고 난 뒤의 알림(`did`, `say`). 나눈 뒤면 그 묶음(`set`), 새 아래 별(`sub`), 옮긴 수(`n`)도 받는다.
    pub did: Option<&'a str>,
    pub say: Option<&'a str>,
    pub set: Option<&'a str>,
    pub sub: Option<&'a str>,
    pub moved: Option<&'a str>,
    /// 고치기 양식을 연다(`?fix=1`). 고른 노트는 `notes`(`n`), 옮길 별은 `to` 다(거절된 뒤 다시 열 때).
    pub fix: bool,
    pub to: Option<&'a str>,
    /// 고친 뒤 그대로 둔 수(`skip`).
    pub skip: Option<&'a str>,
    /// 이름 바꾸기 양식을 연다(`?rename=1`). 친 이름은 `name` 이다. 바꾼 뒤면 옛 이름(`old`)으로 되돌아갈 곳을 만든다.
    pub rename: bool,
    pub old: Option<&'a str>,
    /// 고치기 양식의 옮길 별(지도, `/stars`). 양식을 열 때만 읽는다.
    pub map: Option<&'a Value>,
    /// 합치기 양식을 연다(`?merge=1`). 고른 합칠 별은 `into` 다. 합친 뒤면 합쳐 보관한 별 이름은 `old` 다.
    pub merge: bool,
    pub into: Option<&'a str>,
    /// 합치기 미리 보기(`GET /stars/merge`). 못 읽었으면 그 까닭 코드.
    pub plan: Option<Result<&'a Value, &'static str>>,
    /// 프로젝트 목록(`GET /projects`, 「프로젝트」 구역). 양식을 연 동안과 다음 쪽에서는 읽지 않는다.
    pub projects: Option<&'a Value>,
}

/// 별 판이 주소로 받는 거절 까닭(정해 둔 것만 알린다).
pub const SAY_CODES: &[&str] = &[
    "bad_star_name",
    "bad_pick",
    "nothing_picked",
    "nothing_to_split",
    "not_top_star",
    "alias_taken",
    "too_long",
    "not_owner",
    "not_found",
    "proposal_closed",
    "proposal_stale",
    "bad_change",
    "set_reverted",
    "set_too_old",
    "own_only",
    "nothing_chosen",
    "no_target",
    "nothing_to_fix",
    "same_star",
    "star_not_live",
    "same_name",
    "reserved_name",
    "merge_same",
    "merge_not_live",
    "into_sub_star",
    "merge_no_shelf",
    "merge_no_target",
    "merge_later",
];

/// 별 판이 주소로 받는 해낸 것.
pub const DID_CODES: &[&str] = &[
    "split",
    "split_skip",
    "rejected",
    "later",
    "set_reverted",
    "set_partly",
    "star_moved",
    "star_removed",
    "star_renamed",
    "star_merged",
];

/// 쪽 표지(`마이크로초_id`)인지. API 가 다시 보지만 주소에 그대로 싣기 전에 거른다.
fn cursor_ok(c: &str) -> bool {
    c.split_once('_').is_some_and(|(a, b)| {
        let d = |x: &str| !x.is_empty() && x.len() <= 18 && x.bytes().all(|c| c.is_ascii_digit());
        d(a) && d(b)
    })
}

async fn read_map(web: &Web, b: Option<String>) -> Result<Value, ApiFail> {
    web.api.get(b, format!("/stars?day={}", today_of(web))).await
}

/// 넓은 화면 별 판의 곁 지도(HTML 조각). 읽지 못하면 그 까닭 한 줄이다.
pub async fn side_map(web: &Web, who: &Caller, at: Option<&str>) -> Result<MapView, &'static str> {
    let b = bearer(who, || web.cfg.owner_token());
    match read_map(web, b).await {
        Ok(v) => Ok(map_view(&v, at.filter(|a| a.bytes().all(|c| c.is_ascii_digit())), None)),
        Err(e) => Err(e.status().1),
    }
}

pub async fn load(web: &Web, who: &Caller, t: &Target, ask: &Ask<'_>) -> Doc {
    let b = bearer(who, || web.cfg.owner_token());
    let you = You::of(who);
    let mut d = match t {
        Target::Map | Target::Small => match read_map(web, b).await {
            Ok(map) if *t == Target::Map => map_doc(&map, you),
            Ok(map) => small_doc(&map, you),
            Err(e) => return fail(&e),
        },
        Target::Floating => match web.api.get(b, format!("/star?what=floating&day={}{}", today_of(web), cursor_q(ask.cursor))).await {
            Ok(v) => rest_doc(web, &v, ask, you),
            Err(e) => return fail(&e),
        },
        // 기억은 거르기와 받아들이기가 있는 따로 된 화면이다(`views::memory`, 길에서 먼저 가른다)
        Target::Memory | Target::Meals | Target::Routines | Target::Review => return Doc::fail(404, "not_found", None),
        Target::Star(first, second) => {
            let name = second.as_deref().unwrap_or(first);
            let q = format!(
                "/star?name={}&day={}{}{}",
                engram_core::py::quote_plus(name),
                today_of(web),
                if ask.split || ask.rename || ask.merge { String::new() } else { cursor_q(ask.cursor) },
                if (ask.own || ask.split) && !ask.fix { "&own=1" } else { "" }
            );
            // 고치기·합치기 양식은 옮길 별(지도)도 읽는다. 못 읽으면 고치기는 떼기만 남는다
            let map = async { if ask.fix || ask.merge { read_map(web, b.clone()).await.ok() } else { None } };
            // 「프로젝트」 구역(판만 보일 때). 못 읽으면 구역이 없다
            let plain = !(ask.split || ask.fix || ask.rename || ask.merge) && ask.cursor.is_none();
            let projs = async { if plain { web.api.get(b.clone(), super::projects::star_query().to_owned()).await.ok() } else { None } };
            let (got, map, projs) = tokio::join!(web.api.get(b.clone(), q), map, projs);
            match got {
                Ok(v) => {
                    // 아래 별 주소는 그 큰 별 아래에서만(이름이 같은 다른 별로 가지 않게)
                    let parent = get(&v, "parent").and_then(|p| s(p, "name"));
                    if second.is_some() && parent != Some(first.as_str()) {
                        return Doc::fail(404, "not_found", None);
                    }
                    // 합칠 별을 골랐으면 미리 보기(별 번호는 판에서 안다)
                    let star = get(&v, "star").cloned().unwrap_or(Value::Null);
                    let plan = match (int(&star, "id"), ask.into.filter(|t| digits(t))) {
                        (Some(id), Some(into)) if ask.merge && truthy(&star, "live") => Some(
                            web.api
                                .get(b.clone(), format!("/stars/merge?from={id}&into={into}&limit={MERGE_ROWS}&day={}", today_of(web)))
                                .await
                                .map_err(|e| match e {
                                    ApiFail::Refused(404, _) => "not_found",
                                    e => e.status().1,
                                }),
                        ),
                        _ => None,
                    };
                    let mut ask = ask.clone();
                    ask.map = map.as_ref();
                    ask.plan = plan.as_ref().map(|p| p.as_ref().map_err(|e| *e));
                    ask.projects = projs.as_ref();
                    star_doc(web, &v, &ask, you)
                }
                Err(e) => return fail(&e),
            }
        }
    };
    // 넓은 화면에서 보이는 지도(별 판은 곁에서 늦게 읽는다)
    if d.stars.is_none() {
        let at = d.blocks.iter().find_map(|b| if let Block::Star(h) = b { h.id.clone() } else { None });
        let side = match at {
            Some(id) => format!("{PATH}?part={PART}&at={id}"),
            None => format!("{PATH}?part={PART}"),
        };
        d.stars = Some(StarsPage { side: Some(side) });
    }
    d.capture_key = Some(engram_cli::ids::uuid4().replace('-', ""));
    d
}

fn cursor_q(c: Option<&str>) -> String {
    match c.filter(|c| cursor_ok(c)) {
        Some(c) => format!("&cursor={c}"),
        None => String::new(),
    }
}

fn map_doc(map: &Value, you: You) -> Doc {
    let stars = stars_of(map);
    let (on, _) = ring(&stars, &pins_of(map));
    let mut d = Doc::page(PATH, words::STARS_TITLE, Tab::Stars, you);
    d.stars = Some(StarsPage { side: None });
    d.blocks.push(Block::Map(Box::new(map_view(map, None, Some(&Target::Map)))));
    d.blocks.push(Block::Section(Section {
        role: "stars",
        title: words::STARS_BIG,
        note: None,
        style: Style::List,
        groups: vec![Group { label: None, rows: on.iter().map(|x| star_row(&stars, x)).collect() }],
        empty: words::STARS_EMPTY,
        more: 0,
        next: None,
        more_href: None,
    }));
    d
}

fn small_doc(map: &Value, you: You) -> Doc {
    let stars = stars_of(map);
    let (_, small) = ring(&stars, &pins_of(map));
    let mut d = Doc::page(format!("{PREFIX}_small"), format!("{} | {}", words::STARS_SMALL, words::STARS_TITLE), Tab::Stars, you);
    d.blocks.push(Block::Star(Box::new(StarHead {
        id: None,
        name: words::STARS_SMALL.to_owned(),
        crumbs: vec![(words::STARS_TITLE.to_owned(), PATH.to_owned())],
        counts: vec![words::stars_n(small.len())],
        note: None,
        split: None,
        split_open: None,
        fix_open: None,
        rename_open: None,
        merge_open: None,
        merged: None,
        chips: map_chips(map, small.len(), Some(&Target::Small)),
    })));
    d.blocks.push(Block::Section(Section {
        role: "stars",
        title: words::STARS_SMALL,
        note: None,
        style: Style::List,
        groups: vec![Group { label: None, rows: small.iter().map(|x| star_row(&stars, x)).collect() }],
        empty: words::STARS_SMALL_EMPTY,
        more: 0,
        next: None,
        more_href: None,
    }));
    d
}

/// 줄의 날 글(올해는 `12월 3일`, 그 밖은 해까지).
pub(crate) fn day_text(d: Date, today: Date) -> String {
    match d.since(today).ok().map(|s| s.get_days()) {
        Some(-1..=1) => words::day_label(d, today),
        _ => words::date_short(d, today.year()),
    }
}

fn date_of(v: &Value, k: &str) -> Option<Date> {
    s(v, k)?.parse().ok()
}

fn stamp_day(web: &Web, v: &Value, k: &str) -> Option<Date> {
    let t: Timestamp = s(v, k)?.parse().ok()?;
    Some(t.to_zoned_datetime(web.cfg.tz.clone()).date())
}

fn task_row(web: &Web, x: &Value, today: Date) -> Row {
    let mut r = Row::new(Kind::Task, s(x, "title").unwrap_or(""));
    r.id = int(x, "id");
    r.who = who_of(web, s(x, "created_by"));
    if let Some(d) = date_of(x, "day") {
        r.meta.push(day_text(d, today));
        r.flagged = d < today;
        if r.flagged
            && let Ok(span) = today.since(d)
        {
            r.meta.push(words::overdue(span.get_days()));
        }
    }
    if s(x, "status") == Some("blocked") {
        r.meta.push(words::BLOCKED.to_owned());
        r.flagged = true;
    }
    if let Some(sub) = s(x, "sub") {
        r.meta.push(sub.to_owned());
    }
    r
}

fn event_row(web: &Web, x: &Value, today: Date) -> Row {
    let mut r = Row::new(Kind::Event, s(x, "title").unwrap_or(""));
    r.id = int(x, "id");
    r.who = who_of(web, s(x, "created_by"));
    r.time = s(x, "starts_at").map(|t| t.get(..5).unwrap_or(t).to_owned());
    if let Some(d) = date_of(x, "day") {
        let mut when = day_text(d, today);
        if let Some(e) = date_of(x, "end_day").filter(|e| *e != d) {
            when = format!("{when} - {}", day_text(e, today));
        }
        r.meta.push(when);
    }
    if let Some(sub) = s(x, "sub") {
        r.meta.push(sub.to_owned());
    }
    r
}

/// 노트·작업일지 줄. 봇이 붙인 것이면 붙인 봇을 적는다(사람이 보고 고르려고).
fn note_row(web: &Web, x: &Value, today: Date, kind: Kind) -> Row {
    let mut r = Row::new(kind, s(x, "title").unwrap_or(""));
    r.id = int(x, "id");
    r.who = who_of(web, s(x, "created_by"));
    if let Some(d) = stamp_day(web, x, "occurred_at") {
        r.meta.push(day_text(d, today));
    }
    if let Some(t) = s(x, "type").filter(|t| !t.is_empty()) {
        r.meta.push(t.to_owned());
    }
    if let Some(sub) = s(x, "sub") {
        r.meta.push(sub.to_owned());
    }
    if let Some(Value::Dict(_)) = get(x, "linked")
        && let Some(a) = get(x, "linked").and_then(|l| s(l, "actor")).filter(|a| !web.cfg.is_owner(a))
    {
        r.meta.push(words::star_linked_by(&web.cfg.bot(a).name));
    }
    r
}

fn section(role: &'static str, title: &'static str, note: Option<&'static str>, rows: Vec<Row>, empty: &'static str) -> Section {
    Section {
        role,
        title,
        note,
        style: Style::List,
        groups: vec![Group { label: None, rows }],
        empty,
        more: 0,
        next: None,
        more_href: None,
    }
}

/// 다음 쪽 주소(이 화면 주소에 표지를 붙인 것).
fn next_href(base: &str, v: &Value, own: bool) -> Option<String> {
    let c = s(v, "next").filter(|c| cursor_ok(c))?;
    Some(format!("{base}?cursor={c}{}", if own { "&own=1" } else { "" }))
}

fn star_doc(web: &Web, v: &Value, ask: &Ask<'_>, you: You) -> Doc {
    let today = today_of(web);
    let star = get(v, "star").cloned().unwrap_or(Value::Null);
    let id = int(&star, "id").unwrap_or_default();
    let name = s(&star, "name").unwrap_or("").to_owned();
    let parent = get(v, "parent").filter(|p| truthy(p, "live"));
    let parent_name = parent.and_then(|p| s(p, "name"));
    let base = href(&name, parent_name);
    let counts = get(v, "counts").cloned().unwrap_or(Value::Null);
    let (notes, own) = (count(&counts, "notes"), count(&counts, "notes_own"));
    let mut crumbs = vec![(words::STARS_TITLE.to_owned(), PATH.to_owned())];
    if let Some(p) = parent_name {
        crumbs.push((p.to_owned(), href(p, None)));
    }
    let children: Vec<&Value> = list(v, "children").iter().filter(|c| truthy(c, "live")).collect();
    let mut chips = Vec::new();
    if !children.is_empty() {
        chips.push(Chip { code: "all", label: words::STARS_ALL.to_owned(), count: Some(notes), href: base.clone(), here: !ask.own });
        chips.push(Chip {
            code: "own",
            label: words::STARS_OWN.to_owned(),
            count: Some(own),
            href: format!("{base}?own=1"),
            here: ask.own,
        });
        for c in &children {
            let n = s(c, "name").unwrap_or("");
            chips.push(Chip { code: "sub", label: n.to_owned(), count: Some(count(c, "notes")), href: href(n, Some(&name)), here: false });
        }
    }
    let sp = get(v, "split").cloned().unwrap_or(Value::Null);
    let top = truthy(&sp, "top");
    let forming = ask.split && top;
    let live = truthy(&star, "live");
    let merging = ask.merge && live;
    // 양식(나누기, 고치기, 이름 바꾸기, 합치기)을 연 동안은 권하기 카드와 여는 길을 두지 않는다
    // 다른 별에 합쳐 보관한 별이면 그 별로 가는 길만 두고, 고치는 길(나누기, 고치기, 이름 바꾸기)은 감춘다
    let merged = get(v, "merged").filter(|m| matches!(m, Value::Dict(_))).and_then(|m| {
        let n = s(m, "name")?;
        Some((words::merged_note(n), href(n, s(m, "parent"))))
    });
    let busy = forming || ask.fix || ask.rename || merging || merged.is_some();
    let card = if busy { None } else { split_card(web, &sp, &id, &base, !children.is_empty()) };
    let head = StarHead {
        id: Some(id.clone()),
        name: name.clone(),
        crumbs,
        counts: {
            let c = counts_line(notes, count(&counts, "tasks"), count(&counts, "events"), count(&counts, "logs"));
            if c.is_empty() { vec![words::star_count(words::KIND_NOTE, 0)] } else { c }
        },
        note: (!live && merged.is_none()).then(|| words::STARS_SHELVED.to_owned()),
        split_open: (top && !busy && card.is_none()).then(|| format!("{base}?split=1")),
        split: card,
        fix_open: (!busy).then(|| format!("{base}?fix=1")),
        rename_open: (!busy).then(|| format!("{base}?rename=1")),
        merge_open: (live && !busy).then(|| format!("{base}?merge=1")),
        merged,
        chips,
    };
    let mut d = Doc::page(base.clone(), format!("{name} | {}", words::STARS_TITLE), Tab::Stars, you);
    d.toast = toast(ask, &children, &base, &name, parent_name);
    d.blocks.push(Block::Star(Box::new(head)));
    if forming && let Some(f) = split_form(web, v, &sp, &id, &base, ask, today) {
        d.blocks.push(Block::Split(Box::new(f)));
        return d;
    }
    if ask.rename
        && let Some(act) = Act::new(find("star_rename"), &[&id], true)
    {
        let name = ask.name.map_or_else(|| name.clone(), str::to_owned);
        d.blocks.push(Block::Rename(Box::new(RenameForm { act: act.with("back", Some(base.clone())), name, cancel: base.clone() })));
        return d;
    }
    if ask.fix
        && let Some(f) = fix_form(web, v, &id, &base, ask, today)
    {
        d.blocks.push(Block::Fix(Box::new(f)));
        return d;
    }
    if merging {
        d.blocks.push(Block::Merge(Box::new(merge_form(web, v, &id, &name, &base, ask, today))));
        return d;
    }
    // 다음 쪽은 노트만 잇는다
    if ask.cursor.is_none() {
        let tasks: Vec<Row> = list(v, "tasks").iter().map(|x| task_row(web, x, today)).collect();
        d.blocks.push(Block::Section(section("tasks", words::SEC_STAR_TASKS, None, tasks, words::EMPTY_STAR_TASKS)));
        // 이 별에 붙은 진행 중인 프로젝트, 거래처, 저장소(큰 별은 아래 별 것도)
        if let Some(data) = ask.projects {
            let kids: Vec<String> = children.iter().filter_map(|c| s(c, "name").map(str::to_owned)).collect();
            let rows = super::projects::star_rows(web, data, &name, parent_name, &kids, ask.own);
            if !rows.is_empty() {
                d.blocks.push(Block::Section(section(
                    crate::role::STAR_PROJECTS,
                    words::SEC_STAR_PROJECTS,
                    None,
                    rows,
                    words::PJ_EMPTY_ROWS,
                )));
            }
        }
        let events: Vec<Row> = list(v, "events").iter().map(|x| event_row(web, x, today)).collect();
        if !events.is_empty() {
            d.blocks.push(Block::Section(section(
                "events",
                words::SEC_STAR_EVENTS,
                Some(words::SEC_STAR_EVENTS_NOTE),
                events,
                words::EMPTY_STAR_TASKS,
            )));
        }
    }
    let rows: Vec<Row> = list(v, "notes").iter().map(|x| note_row(web, x, today, Kind::Note)).collect();
    let mut notes_sec = section("notes", words::SEC_STAR_NOTES, Some(words::SEC_STAR_NOTES_NOTE), rows, words::EMPTY_STAR_NOTES);
    notes_sec.next = next_href(&base, v, ask.own);
    d.blocks.push(Block::Section(notes_sec));
    if ask.cursor.is_none() {
        let logs: Vec<Row> = list(v, "logs").iter().map(|x| note_row(web, x, today, Kind::Log)).collect();
        if !logs.is_empty() {
            d.blocks.push(Block::Section(section(
                "logs",
                words::SEC_STAR_LOGS,
                Some(words::SEC_STAR_LOGS_NOTE),
                logs,
                words::EMPTY_STAR_NOTES,
            )));
        }
        let sets: Vec<Row> = list(v, "sets")
            .iter()
            .map(|x| {
                let mut r = crate::views::bots::set_row(web, x, today, &base);
                // 되돌리기는 묶음 화면에서(그 묶음이 다른 별에 붙인 것까지 함께 되돌아간다)
                r.acts.clear();
                r.meta.insert(0, words::star_added(count(x, "added")));
                r
            })
            .collect();
        if !sets.is_empty() {
            d.blocks.push(Block::Section(section("sets", words::SEC_STAR_SETS, None, sets, words::EMPTY_SETS)));
        }
    }
    crate::views::item::link_rows(&mut d);
    d
}

/// 권하는 묶음의 고르기 값(`type:<틀>`, `tag:<태그>`).
fn group_value(g: &Value) -> Option<String> {
    let by = s(g, "by").filter(|b| ["type", "tag"].contains(b))?;
    Some(format!("{by}:{}", s(g, "value")?))
}

/// 나누기 권하기 카드. 봇의 열린 나누기 제안이 먼저다(나중에로 미룬 것이면 카드를 두지 않는다). 제안이 없고 기준을 넘었으면
/// 화면이 권한다: 첫 묶음이 아래 별에 없는 노트의 다섯에 하나 이상이면(best) 그 묶음 하나로 바로 나누는 단추를 둔다.
fn split_card(web: &Web, sp: &Value, id: &str, base: &str, has_children: bool) -> Option<SplitCard> {
    if !truthy(sp, "top") {
        return None;
    }
    let back = || Some(base.to_owned());
    if let Some(p) = get(sp, "proposal").filter(|p| matches!(p, Value::Dict(_))) {
        if truthy(p, "later") {
            return None;
        }
        let pid = int(p, "id")?;
        let change = get(p, "change").cloned().unwrap_or(Value::Null);
        let acts = [("accept", true), ("later", false), ("reject", false)]
            .iter()
            .filter_map(|(n, primary)| Act::new(find(n), &[&pid], *primary).map(|a| a.with("back", back())))
            .collect();
        let href = format!("{}{pid}", crate::views::proposal::PREFIX);
        return Some(SplitCard {
            code: "proposal",
            who: who_of(web, s(p, "actor")),
            ask: words::split_into(s(&change, "name").unwrap_or(""), count(p, "count")),
            note: s(p, "why").filter(|w| !w.is_empty()).map(str::to_owned),
            titles: Vec::new(),
            acts,
            fix: Some(format!("{href}?edit=1")),
            href: Some(href),
        });
    }
    if !truthy(sp, "due") {
        return None;
    }
    let (own, at) = (count(sp, "own"), count(sp, "at"));
    let best = get(sp, "best").filter(|b| matches!(b, Value::Dict(_)));
    let mut acts = Vec::new();
    let mut fix = format!("{base}?split=1");
    if let Some(b) = best
        && let (Some(g), Some(n)) = (group_value(b), s(b, "name"))
    {
        acts.extend(
            Act::new(find("star_split"), &[id], true)
                .map(|a| a.with("name", Some(n.to_owned())).with("g", Some(g.clone())).with("back", back())),
        );
        fix.push_str(&format!("&name={}&g={}", engram_core::py::quote_plus(n), engram_core::py::quote_plus(&g)));
    }
    acts.extend(Act::new(find("star_skip"), &[id], false).map(|a| a.with("back", back())));
    let titles =
        best.map(|b| list(b, "titles").iter().filter_map(|t| if let Value::Str(t) = t { Some(t.clone()) } else { None }).collect());
    Some(SplitCard {
        code: "due",
        who: None,
        ask: match best {
            Some(b) => words::split_best(s(b, "by").unwrap_or(""), s(b, "value").unwrap_or(""), count(b, "count")),
            None => words::star_split(own, at, has_children),
        },
        note: best.map(|_| words::star_split(own, at, has_children)),
        titles: titles.unwrap_or_default(),
        acts,
        fix: Some(fix),
        href: None,
    })
}

/// 나누기 양식. 이름은 주소(`name`)나 권하는 묶음의 이름, 묶음 칸은 나눌 거리(groups), 노트 칸은 아래 별에 없는 노트 한 쪽이다.
fn split_form(web: &Web, v: &Value, sp: &Value, id: &str, base: &str, ask: &Ask<'_>, today: Date) -> Option<SplitForm> {
    let act = Act::new(find("star_split"), &[id], true)?.with("back", Some(base.to_owned()));
    let name = ask.name.map(str::to_owned).unwrap_or_default();
    let groups: Vec<Pick> = list(sp, "groups")
        .iter()
        .filter_map(|g| {
            let value = group_value(g)?;
            Some(Pick {
                name: "g",
                on: ask.groups.contains(&value.as_str()),
                label: words::split_group(s(g, "by").unwrap_or(""), s(g, "value").unwrap_or("")),
                meta: vec![words::split_count(count(g, "count"))],
                value,
            })
        })
        .collect();
    let notes: Vec<Pick> = list(v, "notes")
        .iter()
        .filter_map(|x| {
            let nid = int(x, "id")?;
            let r = note_row(web, x, today, Kind::Note);
            Some(Pick { name: "n", on: ask.notes.contains(&nid.as_str()), label: r.title, meta: r.meta, value: nid })
        })
        .collect();
    let own = count(sp, "own");
    Some(SplitForm { act, name, more: own.saturating_sub(notes.len()), groups, notes, own, cancel: base.to_owned() })
}

/// 옮길 별 목록(공용 고르기 칸의 묶음). 큰 별마다 그 별과 아래 별을 묶고(지도 차례: 고정 먼저, 그다음 수가 많은 차례),
/// 아래 별이 없는 맨 위 별은 「다른 별」 한 묶음이다. `skip` 은 뺄 별(지금 별 판)이다. 지도에는 산 별만 온다.
pub fn targets(map: &Value, skip: Option<&str>) -> Vec<StarGroup> {
    let stars = stars_of(map);
    let (on, small) = ring(&stars, &pins_of(map));
    let pair = |x: &Star| (x.id.clone(), x.name.clone());
    let keep = |x: &&Star| skip != Some(x.id.as_str());
    let mut out = Vec::new();
    let mut lone = Vec::new();
    for top in on.iter().chain(small.iter()) {
        let k = kids(&stars, &top.id);
        if k.is_empty() {
            if keep(&top) {
                lone.push(pair(top));
            }
            continue;
        }
        let group: Vec<(String, String)> = std::iter::once(top).chain(k).filter(keep).map(pair).collect();
        if !group.is_empty() {
            out.push(StarGroup { label: Some(top.name.clone()), stars: group });
        }
    }
    if !lone.is_empty() {
        out.push(StarGroup { label: None, stars: lone });
    }
    out
}

/// 별 판 고치기 양식. 고르기는 이 판 노트 한 쪽(큰 별은 아래 별 노트도), 옮길 별은 지도의 산 별에서 이 별을 뺀 것이다.
fn fix_form(web: &Web, v: &Value, id: &str, base: &str, ask: &Ask<'_>, today: Date) -> Option<FixForm> {
    let act = Act::new(find("star_fix"), &[id], true)?.with("back", Some(base.to_owned()));
    let picks = list(v, "notes")
        .iter()
        .filter_map(|x| {
            let nid = int(x, "id")?;
            let r = note_row(web, x, today, Kind::Note);
            Some(Pick { name: "n", on: ask.notes.contains(&nid.as_str()), label: r.title, meta: r.meta, value: nid })
        })
        .collect();
    let next = s(v, "next").filter(|c| cursor_ok(c)).map(|c| format!("{base}?fix=1&cursor={c}"));
    Some(FixForm {
        code: "board",
        act,
        picks_title: words::FIX_NOTES,
        picks_note: Some(words::FIX_NOTES_NOTE),
        picks_empty: words::EMPTY_STAR_NOTES,
        picks,
        next,
        to: ask.map.map(|m| targets(m, Some(id))).unwrap_or_default(),
        to_on: ask.to.filter(|t| digits(t)).map(str::to_owned),
        hint: None,
        cancel: base.to_owned(),
    })
}

fn digits(x: &str) -> bool {
    !x.is_empty() && x.len() <= 18 && x.bytes().all(|b| b.is_ascii_digit())
}

/// 합치기 미리 보기에 싣는 옮겨 갈 노트 수(새것부터).
pub const MERGE_ROWS: usize = 20;

/// 합칠 별 목록. 옮길 별 목록과 같고(이 별은 뺀다), 이 별에 산 아래 별이 있으면 맨 위 별만이다(별은 두 단계까지).
fn merge_targets(map: &Value, id: &str, top_only: bool) -> Vec<StarGroup> {
    let all = targets(map, Some(id));
    if !top_only {
        return all;
    }
    let stars = stars_of(map);
    let top: Vec<(String, String)> =
        all.into_iter().flat_map(|g| g.stars).filter(|(i, _)| stars.iter().any(|x| &x.id == i && x.parent.is_none())).collect();
    if top.is_empty() { Vec::new() } else { vec![StarGroup { label: None, stars: top }] }
}

/// 미리 보기의 거절 까닭(정해 둔 것만, 그 밖은 읽지 못함).
const MERGE_REFUSE: &[&str] = &["same_star", "star_not_live", "into_sub_star", "no_shelf", "not_found"];

fn refuse_of(code: &str) -> (&'static str, String) {
    let c = MERGE_REFUSE.iter().find(|x| **x == code).copied().unwrap_or("api_refused");
    (c, words::merge_refuse(c).to_owned())
}

/// 별 합치기 양식. 합칠 별은 지도의 산 별에서 이 별을 뺀 것이다. 고른 별이 있으면 미리 보기를 단다.
fn merge_form(web: &Web, v: &Value, id: &str, name: &str, base: &str, ask: &Ask<'_>, today: Date) -> MergeForm {
    let kids = list(v, "children").iter().any(|c| truthy(c, "live"));
    let to = ask.map.map(|m| merge_targets(m, id, kids)).unwrap_or_default();
    let to_on = ask.into.filter(|t| digits(t)).map(str::to_owned);
    let plan = match (&to_on, ask.plan) {
        (Some(into), Some(got)) => Some(merge_plan(web, got, id, into, name, base, today, ask.map)),
        _ => None,
    };
    let hint = if kids { Some(words::MERGE_TO_HINT_TOP) } else { plan.is_none().then_some(words::MERGE_TO_HINT) };
    MergeForm { base: base.to_owned(), to, to_on, hint, plan, cancel: base.to_owned() }
}

/// 미리 보기(API 의 `star_merge_plan`). 못 읽었으면 까닭만 단다(합치기 단추 없음).
#[allow(clippy::too_many_arguments)]
fn merge_plan(
    web: &Web,
    got: Result<&Value, &'static str>,
    id: &str,
    into: &str,
    name: &str,
    base: &str,
    today: Date,
    map: Option<&Value>,
) -> MergePlan {
    let plan = match got {
        Ok(p) => p,
        Err(code) => {
            // 지도에 그 별이 있으면 이름과 판을 단다
            let stars = map.map(stars_of).unwrap_or_default();
            let star = stars.iter().find(|x| x.id == into);
            return MergePlan {
                into: star.map_or_else(|| (format!("#{into}"), PATH.to_owned()), |x| (x.name.clone(), star_href(&stars, x))),
                ask: String::new(),
                counts: Vec::new(),
                notes: Vec::new(),
                refuse: Some(refuse_of(code)),
                reverse: None,
                subs: Vec::new(),
                rows: Vec::new(),
                more: 0,
                act: None,
            };
        }
    };
    let b = get(plan, "into").cloned().unwrap_or(Value::Null);
    let into_name = s(&b, "name").unwrap_or("").to_owned();
    let into_parent = get(&b, "parent").filter(|p| truthy(p, "live")).and_then(|p| s(p, "name"));
    let into_href = href(&into_name, into_parent);
    let c = get(plan, "counts").cloned().unwrap_or(Value::Null);
    let notes = count(&c, "notes");
    let mut counts = vec![words::star_count(words::KIND_NOTE, notes)];
    for (label, k) in [
        (words::KIND_TASK, "tasks"),
        (words::KIND_EVENT, "events"),
        (words::KIND_LOG, "logs"),
        (words::MERGE_PROJECTS, "projects"),
        (words::STARS_SUB, "subs"),
    ] {
        if count(&c, k) > 0 {
            counts.push(words::star_count(label, count(&c, k)));
        }
    }
    let mut hints = Vec::new();
    if count(&c, "both") > 0 {
        hints.push(words::merge_both(count(&c, "both"), &into_name));
    }
    if count(&c, "subs") > 0 {
        hints.push(words::merge_subs(count(&c, "subs"), &into_name));
    }
    if count(&c, "rest") > 0 {
        hints.push(words::merge_rest(count(&c, "rest")));
    }
    if let Some(p) = s(plan, "pin").and_then(|p| words::merge_pin(p, &into_name)) {
        hints.push(p);
    }
    hints.push(words::MERGE_NOTION.to_owned());
    let refuse = s(plan, "refuse").map(refuse_of);
    let reverse = truthy(plan, "reverse").then(|| format!("{into_href}?merge=1&into={id}"));
    // 합칠 수 없으면 무엇이 옮겨 갈지는 보이지 않는다(합친다는 글과 거절이 함께 서지 않게). 까닭과 반대로 합치기만
    if refuse.is_some() {
        return MergePlan {
            into: (into_name, into_href),
            ask: String::new(),
            counts: Vec::new(),
            notes: Vec::new(),
            refuse,
            reverse,
            subs: Vec::new(),
            rows: Vec::new(),
            more: 0,
            act: None,
        };
    }
    let subs = list(plan, "subs")
        .iter()
        .filter_map(|x| {
            let n = s(x, "name")?;
            Some(Chip { code: "sub", label: n.to_owned(), count: Some(count(x, "notes")), href: href(n, Some(name)), here: false })
        })
        .collect();
    let rows = list(plan, "notes")
        .iter()
        .map(|x| {
            let mut r = note_row(web, x, today, Kind::Note);
            if truthy(x, "both") {
                r.meta.push(words::MERGE_BOTH.to_owned());
            }
            if let Some(i) = r.id.as_deref().filter(|i| digits(i)) {
                r.href = Some(format!("{}{i}", crate::views::item::PREFIX));
            }
            r
        })
        .collect();
    let act = Act::new(find("star_merge"), &[id], true).map(|a| a.with("into", Some(into.to_owned())).with("back", Some(base.to_owned())));
    MergePlan {
        ask: words::merge_ask(name, &into_name, notes),
        into: (into_name, into_href),
        counts,
        notes: hints,
        refuse,
        reverse,
        subs,
        rows,
        more: count(plan, "more"),
        act,
    }
}

/// 고친 뒤 알림의 수(`n`, `skip`). 숫자가 아니면 0.
fn n_of(v: Option<&str>) -> usize {
    v.filter(|x| digits(x)).and_then(|n| n.parse().ok()).unwrap_or(0)
}

/// 묶음 하나를 되돌리는 알림 단추. 돌아올 곳은 `back` 이다.
pub fn undo_set(set: Option<&str>, back: &str) -> Option<Act> {
    set.filter(|x| digits(x)).and_then(|set| Act::new(find("revert_set"), &[set], false)).map(|a| a.with("back", Some(back.to_owned())))
}

/// 별 판의 알림. 나눴으면 새 아래 별 이름과 옮긴 수, 그 묶음을 되돌리는 단추(돌아올 곳은 이 별 판)를 둔다.
/// 고쳤으면 고친 수와 되돌리기, 이름을 바꿨으면 새 이름과 되돌리기(돌아올 곳은 옛 이름의 판)다.
fn toast(ask: &Ask<'_>, children: &[&Value], base: &str, name: &str, parent: Option<&str>) -> Option<Toast> {
    let digits = |x: &&str| digits(x);
    if let Some(code) = ask.did.and_then(|c| DID_CODES.iter().find(|x| **x == c)) {
        match *code {
            "star_moved" | "star_removed" => {
                let text = words::fix_done(*code == "star_moved", n_of(ask.moved), n_of(ask.skip));
                return Some(Toast { code, text, warn: false, undo: undo_set(ask.set, base) });
            }
            "star_renamed" => {
                let back = ask.old.and_then(name_of).map_or_else(|| PATH.to_owned(), |o| href(&o, parent));
                return Some(Toast { code, text: words::rename_done(name), warn: false, undo: undo_set(ask.set, &back) });
            }
            "star_merged" => {
                let old = ask.old.and_then(name_of).unwrap_or_default();
                return Some(Toast { code, text: words::merge_done(&old, n_of(ask.moved)), warn: false, undo: undo_set(ask.set, base) });
            }
            "split" => {}
            _ => return Some(Toast { code, text: words::did(code, ""), warn: false, undo: None }),
        }
        let sub = ask.sub.filter(digits).and_then(|i| children.iter().find(|c| int(c, "id").as_deref() == Some(i)));
        let n = ask.moved.filter(digits).and_then(|n| n.parse().ok()).unwrap_or(0);
        let undo = ask
            .set
            .filter(digits)
            .and_then(|set| Act::new(find("revert_set"), &[set], false))
            .map(|a| a.with("back", Some(base.to_owned())));
        return Some(Toast { code, text: words::split_done(sub.and_then(|c| s(c, "name")).unwrap_or(""), n), warn: false, undo });
    }
    ask.say.and_then(|c| SAY_CODES.iter().find(|x| **x == c)).map(|code| Toast {
        code,
        text: words::reason(code).to_owned(),
        warn: true,
        undo: None,
    })
}

/// 어느 별에도 없는 것(`/about/_floating`).
fn rest_doc(web: &Web, v: &Value, ask: &Ask<'_>, you: You) -> Doc {
    let today = today_of(web);
    let counts = get(v, "counts").cloned().unwrap_or(Value::Null);
    let (name, path) = (words::STARS_FLOATING, format!("{PREFIX}_floating"));
    let counts_line = {
        let c = counts_line(count(&counts, "notes"), count(&counts, "tasks"), count(&counts, "events"), 0);
        if c.is_empty() { vec![words::star_count(words::KIND_NOTE, 0)] } else { c }
    };
    let mut d = Doc::page(path.clone(), format!("{name} | {}", words::STARS_TITLE), Tab::Stars, you);
    d.blocks.push(Block::Star(Box::new(StarHead {
        id: None,
        name: name.to_owned(),
        crumbs: vec![(words::STARS_TITLE.to_owned(), PATH.to_owned())],
        counts: counts_line,
        note: None,
        split: None,
        split_open: None,
        fix_open: None,
        rename_open: None,
        merge_open: None,
        merged: None,
        chips: Vec::new(),
    })));
    if ask.cursor.is_none() {
        let tasks: Vec<Row> = list(v, "tasks").iter().map(|x| task_row(web, x, today)).collect();
        d.blocks.push(Block::Section(section("tasks", words::SEC_STAR_TASKS, None, tasks, words::EMPTY_STAR_TASKS)));
        let events: Vec<Row> = list(v, "events").iter().map(|x| event_row(web, x, today)).collect();
        if !events.is_empty() {
            d.blocks.push(Block::Section(section(
                "events",
                words::SEC_STAR_EVENTS,
                Some(words::SEC_STAR_EVENTS_NOTE),
                events,
                words::EMPTY_STAR_TASKS,
            )));
        }
    }
    let rows: Vec<Row> = list(v, "notes").iter().map(|x| note_row(web, x, today, Kind::Note)).collect();
    let mut notes = section("notes", words::SEC_STAR_NOTES, Some(words::SEC_STAR_NOTES_NOTE), rows, words::EMPTY_STAR_NOTES);
    notes.next = next_href(&path, v, false);
    d.blocks.push(Block::Section(notes));
    crate::views::item::link_rows(&mut d);
    d
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn star_names_go_through_the_address() {
        assert_eq!(href("예시 별", None), "/about/%EC%98%88%EC%8B%9C%20%EB%B3%84");
        assert_eq!(target(&href("예시 별", None)), Some(Target::Star("예시 별".into(), None)));
        assert_eq!(target(&format!("{}.md", href("작은 별", Some("큰 별")))), Some(Target::Star("큰 별".into(), Some("작은 별".into()))));
        assert_eq!(target(&href("a/b", None)), None, "이름의 / 는 길을 가르지 않는다");
        assert_eq!(target("/about.json"), Some(Target::Map));
        assert_eq!(target("/about/_floating"), Some(Target::Floating));
        assert_eq!(target("/about/_other"), None);
        assert_eq!(target("/about/"), None);
        assert_eq!(target("/about/a/b/c"), None);
        assert!(cursor_ok("1766700000000000_42") && !cursor_ok("x_1") && !cursor_ok("12"));
    }

    fn star(id: &str, total: usize, parent: Option<&str>) -> Star {
        Star {
            id: id.into(),
            name: format!("별{id}"),
            parent: parent.map(str::to_owned),
            notes: total,
            tasks: 0,
            events: 0,
            logs: 0,
            today: 0,
            total,
            split_due: false,
        }
    }

    #[test]
    fn pinned_stars_come_first_and_the_rest_fill_the_ring() {
        let mut all: Vec<Star> = (1..=10).map(|n| star(&n.to_string(), n * 10, None)).collect();
        all.push(star("11", 999, Some("1")));
        let (on, small) = ring(&all, &["2".into(), "11".into(), "3".into()]);
        let ids: Vec<&str> = on.iter().map(|x| x.id.as_str()).collect();
        // 고정은 차례대로(아래 별은 둘레에 오지 않는다), 남은 자리는 수가 많은 차례
        assert_eq!(ids, ["2", "3", "10", "9", "8", "7", "6", "5"]);
        let rest: Vec<&str> = small.iter().map(|x| x.id.as_str()).collect();
        assert_eq!(rest, ["4", "1"]);
    }
}
