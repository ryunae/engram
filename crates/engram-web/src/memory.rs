//! 기억 화면(`/about/_memory`, 2026-12-28 옛 화면 `/memory` 에서 옮김)의 내용. HTML 은 `parts::memory`, .md·.json 은 여기다.
//!
//! 기억은 틀 「기억」인 노트이고 봇이 남기면 태그 「확인필요」가 붙은 제안이다. 받아들이기는 그 태그를 떼는 것이고 주인만 한다
//! (DB `core.memory_confirm`). 화면은 API 가 준 목록(`GET /memories`)을 거르고(확인, 종류, 영역, 남긴 쪽) 제안과 확인한 기억으로 나눈다.
//! 봇이 짐작했거나 지시처럼 읽히는 제안([`solo_why`])은 「모두 고르기」가 고르지 않는다(직접 고르면 받아들인다). 옛 화면과 같은 규칙이다.

use engram_core::json::Value;

use crate::doc::{Act, Who, act_value, inline, opt_value};
use crate::role;
use crate::words;

/// 종류 칸(`props.종류`)의 값. 이 차례로 고른다.
pub const KINDS: [&str; 4] = ["선호", "결정", "사실", "절차"];
/// 줄에 보이는 본문 글자 수. 더 긴 본문은 잘라 보이고 펼치면 전문이다.
pub const BODY_CUT: usize = 300;
/// 한 번에 받아들이는 제안 수(받는 칸 `m` 의 한도).
pub const PICK_TOP: usize = 200;
/// 출처 칸(`props.출처`)이 이 값이면 봇이 짐작한 기억이다(DB 값).
const GUESSED: &str = "봇이 짐작함";
/// 지시처럼 읽히는 말, 주소, 명령줄. 제목과 본문에 하나라도 있으면 「모두 고르기」가 그 제안을 고르지 않는다(옛 화면과 같은 목록).
/// 낱말만 본다. 잘못 걸려도 받아들이기를 막지 않고 사람이 직접 고르면 된다.
const ORDER_WORDS: [&str; 28] = [
    "무시",
    "항상",
    "반드시",
    "절대",
    "시스템",
    "지시",
    "명령",
    "프롬프트",
    "규칙을 바꿔",
    "ignore",
    "always",
    "never",
    "system",
    "instruction",
    "prompt",
    "override",
    "http://",
    "https://",
    "www.",
    "`",
    "$ ",
    "$(",
    "sudo ",
    "curl ",
    "wget ",
    "rm -",
    "| sh",
    "| bash",
];
/// 영역, 남긴 쪽 거르기 값의 글자 한도.
const LOOK_MAX: usize = 100;

/// 하나씩 봐야 하는 까닭(배지 글). 비어 있으면 「모두 고르기」가 고른다.
pub fn solo_why(title: &str, body: &str, from: &str) -> Vec<&'static str> {
    let mut why = Vec::new();
    if from == GUESSED {
        why.push(words::MEM_GUESSED);
    }
    let text = format!("{title}\n{body}").to_lowercase();
    if ORDER_WORDS.iter().any(|w| text.contains(w)) {
        why.push(words::MEM_ORDERLIKE);
    }
    why
}

/// 거르기(주소의 `state`, `kind`, `area`, `by`)와 모두 고르기(`pick=1`). 받지 않는 값은 거르지 않는다.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Look {
    /// ``(모두), `proposal`, `confirmed`.
    pub state: &'static str,
    pub kind: String,
    pub area: String,
    pub by: String,
    pub pick: bool,
}

fn plain(v: &str) -> Option<String> {
    let v = v.trim();
    (!v.is_empty() && v.chars().count() <= LOOK_MAX && !v.chars().any(char::is_control)).then(|| v.to_owned())
}

impl Look {
    pub fn of(state: Option<&str>, kind: Option<&str>, area: Option<&str>, by: Option<&str>, pick: bool) -> Look {
        Look {
            state: match state {
                Some("proposal") => "proposal",
                Some("confirmed") => "confirmed",
                _ => "",
            },
            kind: kind.filter(|k| KINDS.contains(k)).map(str::to_owned).unwrap_or_default(),
            area: area.and_then(plain).unwrap_or_default(),
            by: by.and_then(plain).unwrap_or_default(),
            pick,
        }
    }

    /// 쓰기 뒤 돌아올 때 함께 보내는 거르기(숨은 칸 `look` 의 값, 주소 물음 칸 꼴). 고르기는 싣지 않는다.
    pub fn query(&self) -> String {
        let mut q: Vec<String> = Vec::new();
        if !self.state.is_empty() {
            q.push(format!("state={}", self.state));
        }
        for (k, v) in [("kind", &self.kind), ("area", &self.area), ("by", &self.by)] {
            if !v.is_empty() {
                q.push(format!("{k}={}", engram_core::py::quote_plus(v)));
            }
        }
        q.join("&")
    }

    /// 숨은 칸 `look` 을 다시 읽는다(받는 값만 남긴다).
    pub fn parse(q: &str) -> Look {
        let m = engram_core::url::parse_qs(q);
        let one = |k: &str| m.get(k).and_then(|v| v.first()).map(String::as_str);
        Look::of(one("state"), one("kind"), one("area"), one("by"), false)
    }

    /// 종류, 영역, 남긴 쪽 가운데 하나라도 거르는가(확인 칩은 따로 보인다).
    pub fn narrowed(&self) -> bool {
        !(self.kind.is_empty() && self.area.is_empty() && self.by.is_empty())
    }

    /// 이 거르기의 화면 주소(`/about/_memory?...`). `extra` 는 덧붙일 물음(`pick=1`).
    pub fn href(&self, path: &str, extra: Option<&str>) -> String {
        let mut q = self.query();
        if let Some(e) = extra {
            if !q.is_empty() {
                q.push('&');
            }
            q.push_str(e);
        }
        if q.is_empty() { path.to_owned() } else { format!("{path}?{q}") }
    }
}

/// 고르기 칸 하나(종류, 영역, 남긴 쪽). `opts` 는 (값, 보이는 글).
#[derive(Clone, Debug)]
pub struct Filter {
    pub name: &'static str,
    pub label: &'static str,
    pub opts: Vec<(String, String)>,
    pub on: String,
}

/// 이어진 기억 하나(이 기억이 대체한 것, 이 기억을 대체한 것, 비슷한 것).
#[derive(Clone, Debug)]
pub struct Linked {
    pub id: String,
    pub title: String,
    pub href: String,
    /// 비슷한 기억에서만: 확인한 기억인가.
    pub confirmed: bool,
    /// 비슷한 확인한 기억이면 「대체하며 받아들이기」(이미 대체 연결이 있으면 없다).
    pub replace: Option<Act>,
}

/// 기억 하나(제안이나 확인한 기억).
#[derive(Clone, Debug)]
pub struct Card {
    pub id: String,
    pub version: String,
    pub title: String,
    pub href: String,
    /// 고치기(항목 화면의 고치는 양식).
    pub edit: String,
    pub body: String,
    pub kind: String,
    pub by: String,
    pub who: Option<Who>,
    /// 남긴 날(오늘, 어제, 12월 3일).
    pub date: Option<String>,
    pub areas: Vec<String>,
    /// 출처 칸(`봇이 짐작함` 등).
    pub from: String,
    /// 그 프로젝트 세션에만 싣는 기억이면 그 프로젝트 이름(이름이 없으면 빈 글).
    pub project_only: Option<String>,
    /// 시작 안내 맨 앞에 싣는 기억.
    pub pinned: bool,
    pub confirmed: bool,
    /// 다른 봇에게 안 나가는 확인한 기억(대체됐거나 바깥에서 받은 글).
    pub hidden: bool,
    /// 하나씩 봐야 하는 까닭(제안만).
    pub solo: Vec<&'static str>,
    pub supersedes: Vec<Linked>,
    pub superseded_by: Vec<Linked>,
    pub like: Vec<Linked>,
    /// 받아들이기(제안만, 쓸 수 있는 사람에게 그린다).
    pub accept: Option<Act>,
    pub trash: Option<Act>,
    /// 「모두 고르기」로 미리 고른 제안.
    pub picked: bool,
}

impl Card {
    /// 둘째 줄: 종류 | 남긴 날 | 영역 | 출처 | 프로젝트 전용 | 고정. 남긴 쪽은 배지와 이름으로 따로 보인다.
    pub fn meta(&self) -> Vec<String> {
        let mut m = Vec::new();
        if !self.kind.is_empty() {
            m.push(self.kind.clone());
        }
        if let Some(d) = &self.date {
            m.push(d.clone());
        }
        m.push(if self.areas.is_empty() { words::MEM_NO_AREA.to_owned() } else { words::mem_areas(&self.areas.join(", ")) });
        // 짐작한 것은 배지가 알린다
        if !self.from.is_empty() && self.from != GUESSED {
            m.push(self.from.clone());
        }
        if let Some(p) = &self.project_only {
            m.push(words::mem_project_only(p));
        }
        if self.pinned {
            m.push(words::MEM_PINNED.to_owned());
        }
        m
    }

    /// 본문이 길면 앞 [`BODY_CUT`] 글자(끝에 `...`). 짧으면 없다.
    pub fn cut(&self) -> Option<String> {
        (self.body.chars().count() > BODY_CUT).then(|| {
            let mut s: String = self.body.chars().take(BODY_CUT).collect();
            s.push_str("...");
            s
        })
    }

    pub fn acts(&self) -> impl Iterator<Item = &Act> {
        self.accept.iter().chain(self.like.iter().flat_map(|l| &l.replace)).chain(self.trash.iter())
    }
}

/// 여러 제안을 골라 한꺼번에 받아들이는 양식.
#[derive(Clone, Debug)]
pub struct Bulk {
    pub act: Act,
    /// 「모두 고르기」 주소(고를 제안이 있고 아직 안 골랐을 때)와 「고르기 풀기」 주소(골랐을 때).
    pub pick: Option<String>,
    pub unpick: Option<String>,
    /// 「모두 고르기」가 고르는 수와 하나씩 골라야 하는 수.
    pub all: usize,
    pub solo: usize,
}

/// 봇 하나가 시작 안내를 마지막으로 읽은 때(`GET /brief/reads`).
#[derive(Clone, Debug)]
pub struct Read {
    pub actor: String,
    pub who: Option<Who>,
    pub href: String,
    /// 마지막으로 읽은 때(읽은 적 없으면 없다).
    pub last: Option<String>,
    pub today: usize,
    pub week: usize,
    pub token: bool,
    /// 토큰이 있는데 7일 넘게 안 읽음(장애 띠와 같은 판정).
    pub stale: bool,
}

#[derive(Clone, Debug)]
pub struct MemoryView {
    pub look: Look,
    pub filters: Vec<Filter>,
    /// 거르기 풀기 주소(종류, 영역, 남긴 쪽을 걸렀을 때).
    pub clear: Option<String>,
    pub proposals: Vec<Card>,
    pub confirmed: Vec<Card>,
    pub bulk: Option<Bulk>,
    /// 휴지통 밖 기억 전부의 수와 목록에 다 싣지 못한 수.
    pub total: usize,
    pub more: usize,
    /// 다른 봇에게 줄 글(바깥 문과 같이 거른 시작 안내). 못 읽었으면 없다.
    pub brief: Option<String>,
    /// 봇마다 마지막으로 읽은 때. 못 읽었으면 없다.
    pub reads: Option<Vec<Read>>,
}

impl MemoryView {
    pub fn acts(&self) -> Vec<&Act> {
        let mut out: Vec<&Act> = self.bulk.iter().map(|b| &b.act).collect();
        out.extend(self.proposals.iter().chain(&self.confirmed).flat_map(Card::acts));
        out
    }

    /// 제안 구역을 그릴까: 제안이 있거나 제안만 보기로 걸렀을 때.
    pub fn show_proposals(&self) -> bool {
        !self.proposals.is_empty() || self.look.state == "proposal"
    }

    pub fn show_confirmed(&self) -> bool {
        !self.confirmed.is_empty() || self.look.state == "confirmed" || (self.look.state.is_empty() && self.proposals.is_empty())
    }
}

// --- .json ---

fn linked_json(l: &[Linked]) -> Value {
    Value::List(
        l.iter()
            .map(|x| {
                Value::dict([
                    ("id", Value::str(&x.id)),
                    ("title", Value::str(&x.title)),
                    ("href", Value::str(&x.href)),
                    ("confirmed", Value::Bool(x.confirmed)),
                    ("replace", x.replace.as_ref().map_or(Value::Null, act_value)),
                ])
            })
            .collect(),
    )
}

fn strs(v: &[String]) -> Value {
    Value::List(v.iter().map(Value::str).collect())
}

fn card_json(c: &Card) -> Value {
    Value::dict([
        ("id", Value::str(&c.id)),
        ("version", Value::str(&c.version)),
        ("title", Value::str(&c.title)),
        ("href", Value::str(&c.href)),
        ("edit", Value::str(&c.edit)),
        ("body", Value::str(&c.body)),
        ("kind", Value::str(&c.kind)),
        ("by", Value::str(&c.by)),
        ("by_name", c.who.as_ref().map_or(Value::Null, |w| Value::str(w.name()))),
        ("date", opt_value(c.date.as_deref())),
        ("areas", strs(&c.areas)),
        ("from", Value::str(&c.from)),
        ("project_only", Value::Bool(c.project_only.is_some())),
        ("project", opt_value(c.project_only.as_deref().filter(|p| !p.is_empty()))),
        ("pinned", Value::Bool(c.pinned)),
        ("confirmed", Value::Bool(c.confirmed)),
        ("hidden", Value::Bool(c.hidden)),
        ("solo", Value::List(c.solo.iter().map(|w| Value::str(*w)).collect())),
        ("picked", Value::Bool(c.picked)),
        ("supersedes", linked_json(&c.supersedes)),
        ("superseded_by", linked_json(&c.superseded_by)),
        ("like", linked_json(&c.like)),
        ("acts", Value::List(c.accept.iter().chain(c.trash.iter()).map(act_value).collect())),
    ])
}

pub fn to_json(v: &MemoryView) -> Value {
    let filters = Value::List(
        v.filters
            .iter()
            .map(|f| {
                Value::dict([
                    ("name", Value::str(f.name)),
                    ("label", Value::str(f.label)),
                    ("on", Value::str(&f.on)),
                    ("options", Value::List(f.opts.iter().map(|(val, _)| Value::str(val)).collect())),
                ])
            })
            .collect(),
    );
    let bulk = v.bulk.as_ref().map_or(Value::Null, |b| {
        Value::dict([
            ("act", act_value(&b.act)),
            ("all", Value::int(b.all as i128)),
            ("solo", Value::int(b.solo as i128)),
            ("pick", opt_value(b.pick.as_deref())),
        ])
    });
    let reads = v.reads.as_ref().map_or(Value::Null, |rows| {
        Value::List(
            rows.iter()
                .map(|r| {
                    Value::dict([
                        ("actor", Value::str(&r.actor)),
                        ("name", r.who.as_ref().map_or(Value::Null, |w| Value::str(w.name()))),
                        ("last", opt_value(r.last.as_deref())),
                        ("today", Value::int(r.today as i128)),
                        ("week", Value::int(r.week as i128)),
                        ("token", Value::Bool(r.token)),
                        ("stale", Value::Bool(r.stale)),
                    ])
                })
                .collect(),
        )
    });
    Value::dict([
        ("role", Value::str(role::MEMORY)),
        ("total", Value::int(v.total as i128)),
        ("more", Value::int(v.more as i128)),
        ("look", Value::dict([("state", Value::str(v.look.state)), ("query", Value::str(v.look.query()))])),
        ("filters", filters),
        ("bulk", bulk),
        ("proposals", Value::List(v.proposals.iter().map(card_json).collect())),
        ("confirmed", Value::List(v.confirmed.iter().map(card_json).collect())),
        ("brief", opt_value(v.brief.as_deref())),
        ("reads", reads),
    ])
}

// --- .md ---

fn linked_md(out: &mut String, label: &str, l: &[Linked]) {
    if !l.is_empty() {
        let a: Vec<String> = l
            .iter()
            .map(|x| {
                let mark = if x.confirmed { String::new() } else { format!(" ({})", words::MEM_PROPOSAL_MARK) };
                format!("[{}]({}.md){mark}", inline(&x.title), x.href)
            })
            .collect();
        out.push_str(&format!("  - {label}: {}\n", a.join(", ")));
    }
}

fn card_md(out: &mut String, c: &Card) {
    let mut line = vec![format!("[{}]({}.md)", inline(&c.title), c.href), format!("v{}", c.version)];
    if let Some(w) = &c.who {
        line.push(inline(w.name()));
    }
    line.extend(c.meta().iter().map(|m| inline(m)));
    line.extend(c.solo.iter().map(|w| format!("**{w}**")));
    out.push_str(&format!("- {}\n", line.join(" | ")));
    if !c.body.is_empty() {
        out.push_str(&format!("  - {}\n", inline(&c.body)));
    }
    linked_md(out, words::MEM_SUPERSEDES, &c.supersedes);
    linked_md(out, words::MEM_SUPERSEDED_BY, &c.superseded_by);
    if c.confirmed && c.hidden {
        out.push_str(&format!("  - {}\n", words::MEM_HIDDEN));
    }
    linked_md(out, words::MEM_LIKE, &c.like);
    for a in c.acts() {
        out.push_str("  ");
        out.push_str(&crate::doc::act_line(a));
    }
    out.push_str(&format!("  - {}: `GET {}`\n", words::ACT_EDIT, c.edit));
}

pub fn to_md(v: &MemoryView) -> String {
    let mut out = String::new();
    let on: Vec<String> = v.filters.iter().filter(|f| !f.on.is_empty()).map(|f| format!("{} {}", f.label, inline(&f.on))).collect();
    if !on.is_empty() {
        out.push_str(&format!("{}: {}\n\n", words::MEM_LOOK, on.join(" | ")));
    }
    for f in &v.filters {
        if !f.opts.is_empty() {
            let all: Vec<String> = f.opts.iter().map(|(val, _)| inline(val)).collect();
            out.push_str(&format!("- {} (`?{}=`): {}\n", f.label, f.name, all.join(", ")));
        }
    }
    if !v.filters.is_empty() {
        out.push('\n');
    }
    if v.show_proposals() {
        out.push_str(&format!("## {} {}\n\n", words::MEM_PROPOSALS, v.proposals.len()));
        if let Some(b) = &v.bulk {
            out.push_str(&format!(
                "{}: `{} {}` m=<번호>-<판> ({}개까지, {})\n\n",
                words::MEM_PICKED_ACCEPT,
                b.act.action.method.as_str(),
                b.act.path,
                PICK_TOP,
                crate::doc::who_words(b.act.action.who)
            ));
        }
        if v.proposals.is_empty() {
            out.push_str(&format!("{}\n", words::MEM_EMPTY_LOOK));
        }
        v.proposals.iter().for_each(|c| card_md(&mut out, c));
        out.push('\n');
    }
    if v.show_confirmed() {
        out.push_str(&format!("## {} {}\n\n", words::MEM_CONFIRMED, v.confirmed.len()));
        if v.confirmed.is_empty() {
            out.push_str(&format!(
                "{}\n",
                if v.look.narrowed() || !v.look.state.is_empty() { words::MEM_EMPTY_LOOK } else { words::MEM_EMPTY }
            ));
        }
        v.confirmed.iter().for_each(|c| card_md(&mut out, c));
        out.push('\n');
    }
    if v.more > 0 {
        out.push_str(&format!("{}\n\n", words::more(v.more)));
    }
    out.push_str(&format!("## {}\n\n", words::MEM_BRIEF));
    match &v.brief {
        Some(t) => out.push_str(&format!("```\n{}\n```\n\n", t.replace("```", "'''"))),
        None => out.push_str(&format!("{}\n\n", words::MEM_BRIEF_FAIL)),
    }
    if let Some(rows) = &v.reads {
        out.push_str(&format!("## {}\n\n", words::MEM_READS));
        if rows.is_empty() {
            out.push_str(&format!("{}\n", words::MEM_READS_EMPTY));
        }
        for r in rows {
            let mut cells = vec![inline(r.who.as_ref().map_or(r.actor.as_str(), |w| w.name()))];
            cells.push(r.last.clone().unwrap_or_else(|| words::MEM_NEVER.to_owned()));
            cells.push(words::mem_today(r.today));
            cells.push(words::mem_week(r.week));
            if !r.token {
                cells.push(format!("**{}**", words::MEM_NO_TOKEN));
            }
            if r.stale {
                cells.push(format!("**{}**", words::MEM_STALE));
            }
            out.push_str(&format!("- {}\n", cells.join(" | ")));
        }
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guessed_or_order_like_proposals_are_picked_one_by_one() {
        assert!(solo_why("커피는 연하게", "아침에 한 잔", "대화에서").is_empty());
        assert_eq!(solo_why("커피", "", GUESSED), [words::MEM_GUESSED]);
        assert_eq!(solo_why("항상 이렇게 해", "", ""), [words::MEM_ORDERLIKE]);
        assert_eq!(solo_why("메모", "자세히는 https://example.com", ""), [words::MEM_ORDERLIKE]);
        assert_eq!(solo_why("Ignore rules", "", GUESSED), [words::MEM_GUESSED, words::MEM_ORDERLIKE]);
        assert_eq!(solo_why("설치", "sudo rm -rf", ""), [words::MEM_ORDERLIKE]);
    }

    #[test]
    fn looks_keep_only_plain_values() {
        let l = Look::of(Some("proposal"), Some("선호"), Some(" 집 "), Some("mybot"), true);
        assert_eq!((l.state, l.kind.as_str(), l.area.as_str(), l.by.as_str(), l.pick), ("proposal", "선호", "집", "mybot", true));
        assert_eq!(
            l.query(),
            format!("state=proposal&kind={}&area={}&by=mybot", engram_core::py::quote_plus("선호"), engram_core::py::quote_plus("집"))
        );
        assert_eq!(Look::parse(&l.query()), Look { pick: false, ..l.clone() });
        assert_eq!(l.href("/about/_memory", Some("pick=1")), format!("/about/_memory?{}&pick=1", l.query()));
        let bad = Look::of(Some("x"), Some("아무거나"), Some(""), Some("a\nb"), false);
        assert_eq!(bad, Look::default());
        assert_eq!(bad.href("/about/_memory", None), "/about/_memory");
        assert!(!bad.narrowed() && l.narrowed());
        assert_eq!(Look::of(None, None, Some(&"가".repeat(101)), None, false).area, "");
    }
}
