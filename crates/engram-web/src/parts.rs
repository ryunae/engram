//! 공용 부품. 모든 화면은 이 함수들로만 그린다. 새 모양이 필요하면 화면 쪽이 아니라 여기와 `assets/parts.css` 에 더한다.
//! 인라인 style 속성은 쓰지 않는다(CSP `style-src 'self'`). 색은 뜻이 있을 때만: 강조색은 지금 선과 기다림 수뿐이다. 목록이나 카드 왼쪽에 굵은 색 선을 두지 않는다.

use maud::{DOCTYPE, Html, html};

use crate::Web;
use crate::actions::{Method, find};
use crate::assets;
use crate::capture::{self, Line};
use crate::doc::{
    Act, Block, BotCard, Change, Chip, Doc, Edit, FailKind, FailView, FindBar, Fix, FixForm, Go, ItemView, Kind, Lane, Later, Level, Link,
    LinkForm, LinkView, MapView, Mark, MergeForm, ModTab, ModuleLine, Notice, NowBar, Pair, Pick, PlanLine, ProposalView, RenameForm, Row,
    Score, SeatBox, Section, SendDiff, SendView, SetView, SplitCard, SplitForm, StarGroup, StarHead, Style, Tab, Toast, Tri, Turn, Who,
    You,
};
use crate::icons::{Icon, Size, badge, icon, sprite, star_icon};
use crate::role;
use crate::views::now;
use crate::words;

/// 원고 화면(`/write`). 이 파일의 공용 부품을 쓴다.
mod ledger_accounts;
mod ms;
mod ms_more;
mod ms_snap;
mod note_import;
mod note_types;
mod people;
mod projects;
mod review;
mod routines;

/// 폴링 htmx 설정. 표시 CSS 를 스스로 넣지 않게 한다(CSP).
const HTMX_CONFIG: &str = r#"{"includeIndicatorCSS":false}"#;

pub fn kind_icon(k: Kind) -> Icon {
    match k {
        Kind::Task => Icon::Task,
        Kind::TaskDone => Icon::TaskDone,
        Kind::Note | Kind::Log => Icon::Note,
        Kind::Event => Icon::Event,
        Kind::Proposal => Icon::Memory,
        Kind::Changes | Kind::History => Icon::Edit,
        Kind::Star => Icon::Stars,
        Kind::Screen => Icon::Open,
        Kind::Person => Icon::Person,
        Kind::Place => Icon::Pin,
        Kind::Project => Icon::Folder,
    }
}

/// 줄 앞 아이콘. 별 줄은 지도와 같은 별 그림을 쓴다.
fn row_icon(r: &Row) -> Icon {
    match r.kind {
        Kind::Star => star_icon(&r.title).unwrap_or(Icon::Stars),
        k => kind_icon(k),
    }
}

fn action_icon(name: &str) -> Option<Icon> {
    Some(match name {
        "accept" => Icon::Accept,
        "reject" => Icon::Reject,
        "later" => Icon::Later,
        "revert_change" | "revert_set" => Icon::Revert,
        "delegate" => Icon::Delegate,
        "edit" => Icon::Edit,
        "write" => Icon::Add,
        "task_done" => Icon::TaskDone,
        "task_drop" => Icon::Reject,
        "task_reopen" | "item_restore" => Icon::Revert,
        "item_trash" => Icon::Trash,
        "link_add" => Icon::Add,
        "link_remove" => Icon::Reject,
        // 반복 일정의 한 회차와 일정에 할 일 달기
        "event_detach" => Icon::Edit,
        "event_skip" => Icon::Reject,
        "event_unskip" => Icon::Revert,
        "task_attach" => Icon::Add,
        "star_split" => Icon::Layers,
        "star_skip" => Icon::Reject,
        "star_fix" | "star_move" | "star_rename" => Icon::Edit,
        // 노트 손보기
        "note_new" | "item_file" | "file_add" => Icon::Add,
        "version_restore" | "tag_undo" => Icon::Revert,
        "tag_change" => Icon::Edit,
        _ => return None,
    })
}

pub fn who_badge(w: &Who, size: Size) -> Html {
    match w {
        Who::Me => badge(None, size, words::ME),
        Who::Bot { name, badge: b, .. } => badge(Some(*b), size, name),
    }
}

pub(crate) fn hidden(a: &Act) -> Html {
    html! { @for (k, v) in &a.fields { input type="hidden" name=(k) value=(v); } }
}

/// 동작 단추. 글자와 아이콘을 함께 쓴다. POST 는 양식이라 스크립트 없이도 된다.
pub fn act_button(a: &Act) -> Html {
    let ic = action_icon(a.action.name);
    let inner = html! {
        @if let Some(i) = ic { (icon(i, Size::Row)) }
        span { (a.label()) }
    };
    html! {
        @match a.action.method {
            Method::Post => {
                form.act method="post" action=(a.path) {
                    (hidden(a))
                    button.b.p[a.primary] type="submit" data-role=(role::ACTION) data-action=(a.action.name) { (inner) }
                }
            }
            Method::Delete => {
                button.b.p[a.primary] type="button" hx-delete=(a.path) data-role=(role::ACTION) data-action=(a.action.name) { (inner) }
            }
        }
    }
}

fn meta_line(r: &Row) -> Html {
    let bot = r.who.as_ref().filter(|w| matches!(w, Who::Bot { .. }));
    html! {
        @if bot.is_some() || !r.meta.is_empty() {
            span.m {
                @if let Some(w) = bot {
                    (who_badge(w, Size::Small))
                    span.nm { (w.name()) }
                }
                @for (i, m) in r.meta.iter().enumerate() {
                    @if i > 0 || bot.is_some() { span.sep aria-hidden="true" { " | " } }
                    span.due[r.kind == Kind::Star && words::is_star_today(m)] { (m) }
                }
            }
        }
    }
}

/// 할 일 줄 앞의 끝내기 단추. 종류 아이콘 자리에 둥근 칸으로 앉고, 누르는 칸은 44 이다.
fn check(r: &Row, a: &Act) -> Html {
    html! {
        form.act method="post" action=(a.path) {
            (hidden(a))
            button.ck type="submit" data-role=(role::ACTION) data-action=(a.action.name) {
                // 지난 날짜·막힘이어도 같은 둥근 칸이다(누르는 것임을 알게). 표시는 색과 둘째 줄 글자(4일 지남, 막힘)로 한다
                span.off { (icon(Icon::Task, Size::Row)) }
                span.on { (icon(Icon::TaskDone, Size::Row)) }
                span.vh { (words::CK_DONE) ": " (r.title) }
            }
        }
    }
}

/// 줄 하나. 시각 | 종류 아이콘(할 일이면 끝내기 단추) | 제목과 둘째 줄 | 동작. 동작은 보는 사람이 할 수 있는 것만 그린다.
/// 갈 곳이 있는 줄은 줄 전체를 누른다(`.go`). 동작 단추가 없으면 그 자리에 화살표만 둔다.
pub fn row(r: &Row, you: &You) -> Html {
    let acts: Vec<&Act> = r.acts.iter().filter(|a| you.can_write() && you.can(a.action)).collect();
    let ck = acts.iter().find(|a| a.action.name == "task_done").copied();
    let go = r.href.is_some();
    html! {
        div.row.done[r.done].flag[r.flagged].sel[r.sel].go[go] data-role=(role::ROW) data-id=[r.id.as_deref()] data-kind=(r.kind.code())
            aria-current=[r.sel.then_some("true")] {
            span.tm { @if let Some(t) = &r.time { time { (t) } } }
            span.ki title=(r.kind.word()) {
                @if let Some(a) = ck { (check(r, a)) }
                @else if r.flagged { (icon(Icon::Warn, Size::Row)) } @else { (icon(row_icon(r), Size::Row)) }
            }
            span.tx {
                @if let Some(h) = &r.href {
                    a.t href=(h) target=[r.away.then_some("_blank")] rel=[r.away.then_some("noopener noreferrer")] { (r.title) }
                } @else { span.t { (r.title) } }
                (meta_line(r))
                @if let Some(b) = &r.body { span.w { (b) } }
            }
            @if acts.iter().any(|a| a.action.name != "task_done") {
                span.acts { @for a in acts.iter().filter(|a| a.action.name != "task_done") { (act_button(a)) } }
            } @else if go {
                span.gt aria-hidden="true" { (icon(Icon::Chev, Size::Small)) }
            }
        }
    }
}

/// 묻는 카드. 누가 남겼는지, 본문, 동작 단추. 갈 곳이 있으면 카드 전체를 누른다(`.go`).
pub fn ask(r: &Row, you: &You) -> Html {
    let acts: Vec<&Act> = r.acts.iter().filter(|a| you.can_write() && you.can(a.action)).collect();
    html! {
        article.ask.sel[r.sel].go[r.href.is_some()] data-role=(role::ROW) data-id=[r.id.as_deref()] data-kind=(r.kind.code())
            aria-current=[r.sel.then_some("true")] {
            div.hd {
                @if let Some(w) = &r.who { (who_badge(w, Size::Row)) } @else { (icon(kind_icon(r.kind), Size::Row)) }
                div {
                    p.who {
                        @if let Some(w) = &r.who { b { (w.name()) } }
                        @if let Some(t) = &r.time { @if r.who.is_some() { span.sep aria-hidden="true" { " | " } } time { (t) } }
                        // 사이에만 가름 줄(누가도 때도 없는 카드가 「|」로 시작하지 않게)
                        @for (i, m) in r.meta.iter().enumerate() {
                            @if i > 0 || r.who.is_some() || r.time.is_some() { span.sep aria-hidden="true" { " | " } }
                            span { (m) }
                        }
                    }
                    @if let Some(h) = &r.href { a.q href=(h) { (r.title) } } @else { p.q { (r.title) } }
                }
            }
            @if let Some(b) = &r.body { p.w { (b) } }
            @if !acts.is_empty() {
                div.acts { @for a in acts { (act_button(a)) } }
            }
        }
    }
}

pub fn section(s: &Section, you: &You) -> Html {
    let head_id = format!("h-{}", s.role);
    let empty = s.rows().next().is_none();
    html! {
        section.sec.past[s.style == Style::Past] id=(s.role) data-role=(role::SECTION) data-section=(s.role) aria-labelledby=(head_id) {
            h2 id=(head_id) { (s.title) @if let Some(n) = s.note { small { (n) } } }
            @if empty {
                p.empty { (s.empty) }
            }
            @for g in &s.groups {
                @if !g.rows.is_empty() {
                    @if let Some(l) = &g.label { h3 data-role=(role::GROUP) { (l) } }
                    div.rows {
                        @for r in &g.rows {
                            @if s.style == Style::Ask { (ask(r, you)) } @else { (row(r, you)) }
                        }
                    }
                }
            }
            @if let Some(h) = &s.more_href {
                p.more data-role=(role::MORE) { a.b href=(h) { (icon(Icon::Chev, Size::Row)) span { (words::more_link(s.more)) } } }
            } @else if s.more > 0 {
                p.more data-role=(role::MORE) { (words::more(s.more)) }
            }
            @if let Some(n) = &s.next {
                p.more data-role=(role::MORE) { a.b href=(n) rel="next" { (icon(Icon::Chev, Size::Row)) span { (words::NEXT_PAGE) } } }
            }
        }
    }
}

/// 지금 선. 위아래로 붙어 다니는 막대(sticky). 강조색은 여기 시각과 기다림 수에만 쓴다.
pub fn nowbar(n: &NowBar) -> Html {
    html! {
        div.nowbar id="now" data-role=(role::NOWBAR) {
            time.big datetime=(n.at) { (n.time) }
            span.when {
                span.l { (icon(Icon::Now, Size::Small)) span { (words::NOW_LABEL) } }
                span.d { (n.date) }
            }
            @if n.waiting > 0 {
                a.pill href={ "#" (role::SEC_WAITING) } { (words::waiting_pill(n.waiting)) }
            }
        }
    }
}

fn lane(l: &Lane, now: u16) -> Html {
    html! {
        div.lane data-role=(role::LANE) {
            (who_badge(&l.who, Size::Small))
            svg.track viewBox="0 0 1000 24" preserveAspectRatio="none" aria-hidden="true" focusable="false" {
                line.base x1="0" y1="12" x2="1000" y2="12" {}
                @for m in &l.marks { line.mk x1=(m) y1="5" x2=(m) y2="19" {} }
                line.nl x1=(now) y1="0" x2=(now) y2="24" {}
            }
        }
    }
}

/// 하루 흐름. 나와 봇마다 한 줄, 한 일마다 눈금 하나. 눈금 자리는 SVG 속성으로 준다(인라인 style 없이).
pub fn score(s: &Score) -> Html {
    html! {
        section.score data-role=(role::SCORE) aria-labelledby="h-score" {
            h2 id="h-score" { (words::SEC_SCORE) }
            @for l in &s.lanes { (lane(l, s.now)) }
            div.ax aria-hidden="true" { @for a in words::SCORE_AXIS { span { (a) } } }
        }
    }
}

pub fn notice(n: &Notice) -> Html {
    let warn = n.level == Level::Warn;
    html! {
        div.notice.warn[warn] data-role=(role::NOTICE) data-code=(n.code) role=(if warn { "alert" } else { "status" }) {
            @if warn { (icon(Icon::Warn, Size::Row)) }
            div {
                p { (n.text) }
                // 코드는 경고에만 보인다(봇에게 그대로 전할 때 쓴다). 알림은 data-code 와 .md/.json 에만
                @if warn { p.code { (n.code) } }
                @if let Some((text, href)) = &n.link { a.b href=(href) { (icon(Icon::Open, Size::Row)) span { (text) } } }
            }
        }
    }
}

/// 장애 띠(「시스템 확인 필요」, 공용 부품). 옛 화면 띠와 같은 줄을 같은 차례로 보인다(`band`). 첫 줄을 적고 나머지는 수로 줄인다.
/// 줄이 둘 이상이면 모든 줄을 마우스 올림(`title`)과 화면 읽기 글(`aria-label`)에 싣는다. `href` 가 있으면 누르면 옛 화면의 시스템 화면으로 간다.
pub fn band(lines: &[String], href: Option<&str>) -> Html {
    let Some(first) = lines.first() else { return html! {} };
    let more = lines.len() - 1;
    let all = (more > 0).then(|| lines.join("\n"));
    let label = (more > 0).then(|| format!("{}: {}", engram_band::TITLE, lines.join(", ")));
    let inner = html! {
        (icon(Icon::Warn, Size::Row))
        span.bt {
            b { (engram_band::TITLE) }
            span { (first) @if more > 0 { " " (words::BAND_MORE_A) (more) (words::BAND_MORE_B) } }
        }
        @if href.is_some() { (icon(Icon::Open, Size::Row)) }
    };
    html! {
        div.bandw role="status" {
            @if let Some(h) = href {
                a.band href=(h) data-role=(role::BAND) data-count=(lines.len()) title=[all] aria-label=[label] { (inner) }
            } @else {
                div.band data-role=(role::BAND) data-count=(lines.len()) title=[all] aria-label=[label] { (inner) }
            }
        }
    }
}

/// 잠금·오류·오프라인(화면 31). 큰 표지, 제목, 까닭, 코드, 갈 곳. 첫째 갈 곳이 주 단추다.
pub fn fail(f: &FailView) -> Html {
    let (mark, alert) = match f.kind {
        FailKind::Lock => (Icon::Open, false),
        FailKind::Missing => (Icon::Search, false),
        _ => (Icon::Warn, true),
    };
    let go_icon = |g: Go| match g {
        Go::Retry => Icon::Revert,
        Go::Seat => Icon::Accept,
        Go::NewItem | Go::Old => Icon::Open,
        Go::Now => Icon::Now,
        Go::Find => Icon::Search,
    };
    html! {
        section.fail data-role=(role::FAIL) data-kind=(f.kind.code()) data-code=(f.code) role=(if alert { "alert" } else { "status" }) {
            span.mk { (icon(mark, Size::Card)) }
            h1 { (f.kind.title()) }
            p.why { (f.text) }
            p.code { (f.code) }
            @if let Some(secs) = f.retry { p.hint { (words::fail_retry(secs)) } }
            @if !f.go.is_empty() {
                div.acts {
                    @for (i, (g, href)) in f.go.iter().enumerate() {
                        a.b.p[i == 0 && f.kept.is_none()] href=(href) data-go=(g.code()) { (icon(go_icon(*g), Size::Row)) span { (g.label()) } }
                    }
                }
            }
            @if let Some(k) = &f.kept { (kept_form(k)) }
        }
    }
}

/// 받지 못한 쓰기의 친 글(공용 부품). 같은 곳으로 다시 보내는 양식이고 칸 모양은 고치기 양식과 같다(`.fld`, `textarea.area`).
fn kept_form(k: &crate::doc::Kept) -> Html {
    html! {
        form.edit method="post" action=(k.action) data-role=(role::KEPT) {
            p.hint { (words::KEPT_NOTE) }
            @for x in &k.fields {
                @match (x.label, x.long) {
                    (None, _) => input type="hidden" name=(x.name) value=(x.value);,
                    (Some(l), true) => label.fld { span.lb { (l) } textarea.area name=(x.name) rows="10" { (x.value) } },
                    (Some(l), false) => label.fld { span.lb { (l) } span.in { input type="text" name=(x.name) value=(x.value) autocomplete="off"; } },
                }
            }
            div.acts {
                button.b.p type="submit" { (icon(Icon::Accept, Size::Row)) span { (words::KEPT_SEND) } }
            }
        }
    }
}

/// 서버에 닿지 않을 때의 줄. 처음엔 숨겨 두고 스크립트(web.js)가 켜고 끈다. 그동안 화면의 내용은 그대로 둔다.
fn offline() -> Html {
    html! {
        div.offline data-role=(role::OFFLINE) role="status" aria-live="polite" hidden {
            (icon(Icon::Warn, Size::Row))
            p {
                b.net { (words::OFFLINE_NET) }
                b.api { (words::OFFLINE_API) }
                span.sep aria-hidden="true" { " | " }
                span { (words::OFFLINE_LAST) " " span data-role="offline-when" {} }
                span.hint { (words::OFFLINE_HINT) }
                span.held { (words::OFFLINE_HELD) }
            }
        }
    }
}

/// 기기 승인 칸. 승인받을 화면에는 숫자와 「승인 확인」, 사람 기기에는 숫자 넣는 칸.
pub fn seat_box(b: &SeatBox) -> Html {
    html! {
        div.seat data-role=(role::SEAT) data-state=(match b {
            SeatBox::Start => "start",
            SeatBox::Waiting { approved: true, .. } => "approved",
            SeatBox::Waiting { .. } => "waiting",
            SeatBox::Approve { .. } => "approve",
            SeatBox::Off { .. } => "off",
        }) {
            @match b {
                SeatBox::Start => {
                    p { (words::SEAT_START) }
                    form method="post" action=(crate::seat::PATH) {
                        button.b.p type="submit" { (icon(Icon::Open, Size::Row)) span { (words::SEAT_ASK) } }
                    }
                }
                SeatBox::Waiting { code, approved, again } => {
                    p { (if *approved { words::SEAT_APPROVED } else { words::SEAT_WAITING }) }
                    p.code-big aria-label=(words::SEAT_CODE_LABEL) { (words::seat_code(code)) }
                    @if *again && !*approved { p.hint.warn { (words::SEAT_AGAIN) } }
                    form method="post" action="/pair/finish" {
                        button.b.p type="submit" { (icon(Icon::Accept, Size::Row)) span { (words::SEAT_FINISH) } }
                    }
                }
                SeatBox::Approve { .. } => {
                    p { (words::SEAT_APPROVE_NOTE) }
                    form.bar method="post" action="/pair/approve" {
                        label.in {
                            input type="text" name="code" inputmode="numeric" autocomplete="off" maxlength="7" pattern="[0-9 ]{6,7}" required
                                aria-label=(words::SEAT_CODE_LABEL) placeholder="000 000";
                        }
                        button.b.p type="submit" { (icon(Icon::Accept, Size::Row)) span { (words::SEAT_APPROVE) } }
                    }
                }
                SeatBox::Off { why } => { p { (words::reason(why)) } p.code { (why) } }
            }
        }
    }
}

/// 입력 칸 하나(이름표, 칸, 도움말). 고치는 양식의 모든 칸이 같은 폭과 높이를 쓴다(입력 칸과 같은 `.in`).
pub(crate) fn field(label: &str, name: &str, value: &str, max: usize, hint: Option<&str>, required: bool) -> Html {
    field_in(label, name, value, max, hint, required, None)
}

/// 입력 칸(공용 부품). `mode` 는 폰 자판(`numeric` 등)이다. 칸 모양은 어디서나 같은 `.fld .in` 이다.
pub(crate) fn field_in(label: &str, name: &str, value: &str, max: usize, hint: Option<&str>, required: bool, mode: Option<&str>) -> Html {
    html! {
        label.fld {
            span.lb { (label) }
            span.in { input type="text" name=(name) value=(value) maxlength=(max) autocomplete="off" inputmode=[mode] required[required]; }
            @if let Some(h) = hint { span.hint { (h) } }
        }
    }
}

/// 파일 고르기 칸(공용 부품, 입력 칸과 같은 `.fld .in`). 하나만 고른다. `accept` 가 비면 아무 파일이나 받는다.
pub(crate) fn file_field(label: &str, name: &str, accept: &str, hint: Option<&str>) -> Html {
    file_input(label, name, accept, hint, false)
}

/// 여러 파일 고르기 칸(공용 부품, `file_field` 와 같은 칸에 `multiple`). 노트 파일 가져오기가 처음 쓴다.
pub(crate) fn files_field(label: &str, name: &str, accept: &str, hint: Option<&str>) -> Html {
    file_input(label, name, accept, hint, true)
}

fn file_input(label: &str, name: &str, accept: &str, hint: Option<&str>, many: bool) -> Html {
    html! {
        label.fld.file {
            span.lb { (label) }
            span.in { input type="file" name=(name) accept=[(!accept.is_empty()).then_some(accept)] multiple[many] required; }
            @if let Some(h) = hint { span.hint { (h) } }
        }
    }
}

/// 본문 칸(공용 부품). 항목 고치기와 새 노트가 같은 칸이다. `up` 이 있으면 그림과 파일을 붙여넣거나 끌어다 놓거나 「파일 넣기」로
/// 골라 올리고 커서 자리에 그 링크 글을 넣는다(스크립트가 맡는다. 스크립트가 없으면 단추 줄이 숨은 채로 남는다).
pub fn body_area(value: &str, up: Option<&Act>) -> Html {
    html! {
        label.fld {
            span.lb { (words::ITEM_BODY_LABEL) }
            textarea.area name="body" rows="14" maxlength=(crate::views::item::NOTE_EDIT_MAX) data-up=[up.map(|a| a.path.as_str())] { (value) }
        }
        @if let Some(a) = up {
            div.upbar data-role=(role::BODY_UP) data-busy=(words::UPLOAD_BUSY) data-fail=(words::UPLOAD_FAIL) data-big=(words::reason("file_big")) {
                input type="file" multiple hidden;
                button.b type="button" data-action=(a.action.name) { (icon(Icon::Add, Size::Row)) span { (a.label()) } }
                span.said role="status" aria-live="polite" {}
            }
        }
    }
}

fn edit_form(it: &ItemView, e: &Edit) -> Html {
    use crate::views::item::{FIELD_MAX, TITLE_MAX};
    html! {
        form.edit method="post" action=(e.act.path) data-role=(role::ITEM_EDIT) {
            (hidden(&e.act))
            (field(words::ITEM_TITLE_LABEL, "title", &e.title, TITLE_MAX, None, true))
            @if let Some(d) = &e.day { (field(words::ITEM_DAY_LABEL, "day", d, 20, Some(words::ITEM_DAY_HINT), false)) }
            @if let Some(d) = &e.end_day { (field(words::ITEM_END_DAY_LABEL, "end_day", d, 20, Some(words::ITEM_END_DAY_HINT), false)) }
            @if let Some(t) = &e.start { (field(words::ITEM_START_LABEL, "start", t, 5, Some(words::ITEM_START_HINT), false)) }
            @if let Some(t) = &e.end { (field(words::ITEM_END_LABEL, "end", t, 5, Some(words::ITEM_END_HINT), false)) }
            @if let Some(r) = &e.repeat {
                (field(words::ITEM_REPEAT_LABEL, "repeat", r, engram_ics::repeat::TEXT_MAX, Some(words::ITEM_REPEAT_HINT), false))
            }
            @if let Some(p) = &e.project { (field(words::ITEM_PROJECT_LABEL, "project", p, TITLE_MAX, None, false)) }
            @for (k, v) in &e.fields { (field(k, &format!("f.{k}"), v, FIELD_MAX, None, false)) }
            @if let Some(b) = &e.body { (body_area(b, e.up.as_ref())) }
            @if let Some(why) = e.body_off { p.hint.warn { (icon(Icon::Warn, Size::Small)) span { (words::reason(why)) } } }
            @if let Some(t) = &e.tags { (field(words::ITEM_TAGS_LABEL, "tags", t, crate::views::item::TAGS_TEXT_MAX, Some(words::ITEM_TAGS_HINT), false)) }
            div.acts {
                button.b.p type="submit" data-role=(role::ACTION) data-action=(e.act.action.name) { (icon(Icon::Accept, Size::Row)) span { (words::ITEM_SAVE) } }
                a.b href={ (crate::views::item::PREFIX) (it.id) } { (icon(Icon::Reject, Size::Row)) span { (words::ITEM_CANCEL) } }
            }
        }
    }
}

/// 할 일·일정 자세히(화면 14). 틀 칸과 같은 이름·값 목록이고, 앞일·뒷일은 그 항목으로 가는 링크다.
/// 이어진 항목은 그 항목으로 가는 링크(이 화면에 없는 사람, 장소는 글자)이고, 쓸 수 있으면 줄마다 떼기 단추와 「더 잇기」가 붙는다.
fn plan(lines: &[PlanLine], you: &You) -> Html {
    let can = |a: &Act| you.can_write() && you.can(a.action);
    html! {
        dl.flds.plan data-role=(role::PLAN) {
            @for p in lines {
                div data-key=(p.key) {
                    dt { (p.label) }
                    dd {
                        @if !p.value.is_empty() { span { (p.value) } }
                        @if !p.links.is_empty() {
                            ul.links {
                                @for l in &p.links {
                                    li.done[l.done].go[l.href.is_some()] data-role=(role::LINKED) {
                                        @if let Some(h) = &l.href { a href=(h) { (l.title) } } @else { span.t { (l.title) } }
                                        @if l.done { span.m { (words::PLAN_DONE) } }
                                        @if let Some(a) = l.remove.as_ref().filter(|a| can(a)) { (act_button(a)) }
                                    }
                                }
                            }
                        }
                        @if let Some(h) = &p.add {
                            a.b.add href=(h) data-role=(role::LINK_OPEN) data-key=(p.key) { (icon(Icon::Add, Size::Row)) span { (words::LINK_MORE) } }
                        }
                        @let acts: Vec<&Act> = p.acts.iter().filter(|a| can(a)).collect();
                        @if !acts.is_empty() { div.acts { @for a in acts { (act_button(a)) } } }
                        @if let Some(u) = p.put.as_ref().filter(|u| can(&u.act)) {
                            (add_line(&u.act, u.key.as_deref(), role::PLAN_PUT, u.label, &u.placeholder))
                        }
                    }
                }
            }
        }
    }
}

/// 잇기 양식(공용 부품). 위는 찾는 칸(GET, 쓰지 않는다), 아래는 고를 줄(공용 줄, 줄마다 잇기 단추), 남은 수, 그만두기.
pub fn link_form(f: &LinkForm, you: &You) -> Html {
    html! {
        section.fixf.linkf aria-labelledby="h-link" data-role=(role::LINK_FORM) data-code=(f.code) {
            h2 id="h-link" { (icon(Icon::Add, Size::Row)) span { (f.title) } }
            @if let Some(n) = f.note { p.hint { span { (n) } } }
            form.edit method="get" action=(f.find) role="search" {
                input type="hidden" name="link" value=(f.code);
                (search_field("link-q", words::LINK_FIND_LABEL, true, &f.q, None, 100, words::LINK_FIND))
            }
            @if f.rows.is_empty() {
                p.empty { (f.empty) }
            } @else {
                div.rows { @for r in &f.rows { (row(r, you)) } }
            }
            @if f.more > 0 { p.more data-role=(role::MORE) { (words::more(f.more)) } }
            div.acts { a.b href=(f.cancel) { (icon(Icon::Reject, Size::Row)) span { (words::LINK_CLOSE) } } }
        }
    }
}

/// 찾는 말 칸 한 줄(공용 부품): 칸 이름, 찾는 말 칸, 찾기 단추. 잇기 양식(`link_form`), 찾기 칸(`find_bar`), 회계 찾기가 같은 부품이다.
/// 칸 이름을 숨기면(`show_label` 거짓) 읽는 사람에게만 들리고 보이는 이름은 칸 안의 흐린 글이다.
pub(crate) fn search_field(id: &str, label: &str, show_label: bool, q: &str, placeholder: Option<&str>, max: usize, button: &str) -> Html {
    html! {
        div.fld {
            label.lb.vh[!show_label] for=(id) { (label) }
            div.bar {
                span.in { input id=(id) type="search" name="q" value=(q) maxlength=(max) autocomplete="off" placeholder=[placeholder]; }
                button.b.p type="submit" { (icon(Icon::Search, Size::Row)) span { (button) } }
            }
        }
    }
}

/// 찾기 칸(공용 부품): 찾는 말 칸 하나와 찾기 단추(GET 양식), 그 아래 거르기 칩 줄. 찾기 화면과 식단 표가 쓴다.
/// 주소의 찾는 말(`q`), 보인 수(`n`), 고른 칩 값은 알림 뒤에도 주소에 남긴다(web.js 의 `data-keep-query`): 새로 열어도 같은 결과다.
pub fn find_bar(b: &FindBar) -> Html {
    let id = format!("q-{}", b.action.trim_start_matches('/').replace('/', "-"));
    let keep = std::iter::once("q n").chain(b.keep.iter().map(|(k, _)| *k)).collect::<Vec<_>>().join(" ");
    html! {
        div.findb data-role=(role::FIND_BAR) data-keep-query=(keep) {
            form method="get" action=(b.action) role="search" {
                @for (k, v) in &b.keep { input type="hidden" name=(k) value=(v); }
                (search_field(&id, b.label, false, &b.q, Some(b.placeholder), crate::views::find::QUERY_MAX, words::FIND_BUTTON))
            }
            (chip_links(&b.chips, role::FIND_KINDS))
        }
    }
}

/// 쪽이 뜬 뒤 읽어 그 자리를 바꾸는 칸(공용 부품). 쪽 맨 아래에만 두어 읽은 뒤에도 위 내용이 밀리지 않는다.
/// 받은 조각이 비면 칸이 없어진다(htmx `swapEmpty`). 스크립트가 없으면 그냥 빈 칸이다.
pub fn later(l: &Later) -> Html {
    html! { div data-role=(l.role) hx-get=(l.href) hx-trigger="load" hx-swap="outerHTML swapEmpty:true" {} }
}

/// 줄 전체가 링크인 표의 한 줄(`link_table`).
pub struct TableLine<'a> {
    pub href: &'a str,
    /// 첫 칸(날짜 같은 줄 이름)과 그 옆 흐린 글(오늘, 어제).
    pub lead: &'a str,
    pub sub: Option<&'a str>,
    /// 나머지 칸(`head` 와 같은 차례). 빈 글은 빈 칸이다.
    pub cells: &'a [String],
}

/// 줄 전체가 링크인 표(공용 부품, 식단 표가 처음 씀). 768 부터 머리 줄과 칸이 줄을 맞추고, 폰은 칸 이름을 앞에 단 쌓은 줄이며
/// 빈 칸은 감춘다. 줄 끝에 화살표만 있고, 올리면 줄 전체가 밝아진다(UI 규칙 8). 칸 이름은 넓은 화면에서도 읽는 사람에게 들린다.
pub fn link_table(what: &'static str, lead_head: &str, head: &[String], lines: &[TableLine<'_>]) -> Html {
    html! {
        div.ltab data-role=(what) {
            div.thd aria-hidden="true" {
                span { (lead_head) }
                @for h in head { span { (h) } }
            }
            @for l in lines {
                a.tr href=(l.href) data-role=(role::TABLE_ROW) {
                    span.tl0 { b { (l.lead) } @if let Some(s) = l.sub { small { (s) } } }
                    @for (h, c) in head.iter().zip(l.cells) {
                        span.tc.nil[c.is_empty()] data-role=(role::TABLE_CELL) { span.tk { (h) } span.tv { (c) } }
                    }
                    (icon(Icon::Chev, Size::Small))
                }
            }
        }
    }
}

/// 식단 표(`/about/_meals`): 식단 적기 칸, 식단에서 찾기, 날마다 끼니 칸 표, 더보기.
pub fn meals(v: &crate::meals::MealsView, you: &You) -> Html {
    let add = v.add.as_ref().filter(|a| you.can_write() && you.can(a.action));
    let lines: Vec<TableLine<'_>> =
        v.days.iter().map(|d| TableLine { href: &d.href, lead: &d.label, sub: d.near, cells: &d.cells }).collect();
    html! {
        section.meals data-role=(role::MEALS) aria-label=(words::STARS_MEALS) {
            @if let Some(a) = add { (add_line(a, v.key.as_deref(), role::MEAL_ADD, words::MEAL_ADD_LABEL, words::MEAL_ADD_PLACEHOLDER)) }
            (find_bar(&v.find))
            @if v.days.is_empty() {
                p.empty { (v.empty) }
            } @else {
                (link_table(role::LINK_TABLE, words::MEALS_DAY, &v.slots, &lines))
            }
            @if let Some(h) = &v.more_href {
                p.more data-role=(role::MORE) { a.b href=(h) { (icon(Icon::Chev, Size::Row)) span { (words::more_link(v.more)) } } }
            } @else if v.more > 0 {
                p.more data-role=(role::MORE) { (words::more(v.more)) }
            }
        }
    }
}

/// 항목 화면의 봇 제안 여백. 묻는 카드와 같은 부품이다.
fn margin(it: &ItemView, you: &You) -> Html {
    html! {
        aside.margin data-role=(role::MARGIN) aria-labelledby="h-margin" {
            h2 id="h-margin" { (words::MARGIN_TITLE) small { (it.margin.len()) } }
            @for r in &it.margin { (ask(r, you)) }
        }
    }
}

pub fn item(it: &ItemView, you: &You) -> Html {
    html! {
        @if it.margin.is_empty() {
            (item_body(it, you))
        } @else {
            div.iwrap { (item_body(it, you)) (margin(it, you)) }
        }
    }
}

fn item_body(it: &ItemView, you: &You) -> Html {
    let editing = it.edit.as_ref().filter(|e| e.open);
    let acts: Vec<&Act> = it.acts.iter().filter(|a| you.can_write() && you.can(a.action)).collect();
    html! {
        // 반복 일정의 한 회차를 연 화면은 알림을 닫아도 그 날(`on`)을 남긴다
        article.item data-role=(role::ITEM) data-id=(it.id) data-kind=(it.kind.code()) data-version=(it.version) data-keep-query=[it.occ.as_ref().map(|_| "on")] {
            header.ihd {
                span.ki title=(it.kind.word()) { (icon(kind_icon(it.kind), Size::Row)) }
                div {
                    h1 { (it.title) }
                    @if it.who.is_some() || !it.meta.is_empty() || it.type_name.is_some() {
                        p.m {
                            @if let Some(w) = &it.who { (who_badge(w, Size::Small)) span.nm { (w.name()) } }
                            @if let Some(t) = &it.type_name { @if it.who.is_some() { span.sep aria-hidden="true" { " | " } } span { (t) } }
                            @for (i, m) in it.meta.iter().enumerate() {
                                @if i > 0 || it.who.is_some() || it.type_name.is_some() { span.sep aria-hidden="true" { " | " } }
                                span { (m) }
                            }
                        }
                    }
                    // 붙은 별은 읽을 때만(고칠 때는 저장 단추가 첫 화면에 남게)
                    @if !it.stars.is_empty() && editing.is_none() && it.stars_form.is_none() {
                        @let chips: Vec<Chip> = it.stars.iter().map(|(n, h)| Chip { code: "star", label: n.clone(), count: None, href: h.clone(), here: false }).collect();
                        (chip_links(&chips, role::ITEM_STARS))
                    }
                }
            }
            @if let Some(e) = editing {
                (edit_form(it, e))
            } @else if let Some(f) = &it.stars_form {
                (star_fix_form(f))
            } @else if let Some(f) = &it.link_form {
                (plan(&it.plan, you))
                (link_form(f, you))
            } @else {
                @if !it.plan.is_empty() { (plan(&it.plan, you)) }
                @if !it.fields.is_empty() {
                    dl.flds { @for (k, v) in &it.fields { div { dt { (k) } dd { (v) } } } }
                }
                @if !it.body_html.is_empty() {
                    div.md data-role=(role::ITEM_BODY) { (Html::from_already_escaped(it.body_html.clone())) }
                } @else if it.fields.is_empty() && it.plan.is_empty() {
                    p.empty { (words::ITEM_EMPTY_BODY) }
                }
                @if it.seam_fail { p.hint.warn data-role=(role::SEAM_FAIL) { (icon(Icon::Warn, Size::Small)) span { (words::SEAM_FAIL) } } }
                // 긴 본문을 고치지 않는다는 알림은 고치는 양식이 한다(읽을 때는 본문 전부가 보인다)
                @if let Some(t) = &it.turn { (turn(t)) }
                // 파일 올리기 양식은 본문 아래에 펼친다(단추 줄 대신)
                @if let Some((u, f)) = it.upload.as_ref().and_then(|u| u.form.as_ref().map(|f| (u, f))) {
                    (upload_form(f, &u.back))
                } @else {
                @if let Some(sd) = &it.send {
                    @if let Some(l) = &sd.line {
                        p.hint.warn[sd.warn] data-role=(role::LIBRETTO_SIDE) data-state=(sd.code) {
                            (icon(if sd.warn { Icon::Warn } else { Icon::Book }, Size::Small)) span { (l) }
                        }
                    }
                }
                div.acts data-role=(role::ITEM_ACTS) {
                    // 되풀이 일정의 한 날을 연 화면에서 고치기는 모든 날을 고친다. 위 「이 날만 수정」보다 눈에 띄지 않게 보통 단추로 둔다
                    @if let Some(e) = &it.edit {
                        a.b.p[it.occ.is_none()] href={ (crate::views::item::PREFIX) (it.id) "?edit=1" } data-role=(role::ACTION) data-action=(e.act.action.name) {
                            (icon(Icon::Edit, Size::Row)) span { @if it.occ.is_some() { (words::ACT_EDIT_ALL_DAYS) } @else { (e.act.action.label) } }
                        }
                    }
                    @if let Some(u) = &it.upload {
                        a.b href=(u.href) data-role=(role::UPLOAD_OPEN) { (icon(Icon::Add, Size::Row)) span { (words::UPLOAD_OPEN) } }
                    }
                    // 차례는 보통 앱을 따른다: 고치기, 끝내기 같은 일, 옮겨 가는 길, 맨 끝에 그만두기와 휴지통
                    @for a in acts.iter().filter(|a| !retires(a)) { (act_button(a)) }
                    @if let Some(f) = &it.stars_fix {
                        a.b href=(f) data-role=(role::FIX_OPEN) { (icon(Icon::Stars, Size::Row)) span { (words::FIX_ITEM_OPEN) } }
                    }
                    @if let Some(sd) = &it.send {
                        @if let Some((label, href)) = &sd.go {
                            a.b href=(href) data-role=(role::LIBRETTO_GO) data-state=(sd.code) { (icon(Icon::Book, Size::Row)) span { (label) } }
                        }
                        @if let Some(u) = &sd.open { (away_link(u)) }
                    }
                    @if let Some(v) = &it.versions {
                        a.b href=(v) data-role=(role::VERSIONS_OPEN) { (icon(Icon::Later, Size::Row)) span { (words::VERSIONS) } }
                    }
                    @if let Some(o) = &it.old_href { a.b href=(o) { (icon(Icon::Open, Size::Row)) span { (words::ITEM_OPEN_OLD) } } }
                    @for a in acts.iter().filter(|a| retires(a)) { (act_button(a)) }
                }
                }
            }
        }
    }
}

/// 항목 화면의 파일 올리기(본문 끝에 넣는다). 스크립트 없이 되는 양식이다.
fn upload_form(f: &Act, back: &str) -> Html {
    html! {
        section.fixf aria-labelledby="h-up" data-role=(role::ITEM_UPLOAD) {
            h2 id="h-up" { (icon(Icon::Add, Size::Row)) span { (words::UPLOAD_OPEN) } }
            form.edit method="post" action=(f.path) enctype="multipart/form-data" data-shrink="" {
                (hidden(f))
                (file_field(words::UPLOAD_LABEL, "file", "", Some(words::UPLOAD_HINT)))
                div.acts {
                    button.b.p type="submit" data-role=(role::ACTION) data-action=(f.action.name) { (icon(Icon::Add, Size::Row)) span { (f.label()) } }
                    a.b href=(back) { (icon(Icon::Reject, Size::Row)) span { (words::UPLOAD_CANCEL) } }
                }
            }
        }
    }
}

/// 항목을 치우는 동작(그만두기, 휴지통). 항목 화면에서는 단추 줄 맨 끝에 둔다.
fn retires(a: &Act) -> bool {
    matches!(a.action.name, "task_drop" | "item_trash")
}

/// 쪽 넘기기(공용 부품 `nav.turn`). 앞 쪽, 지금 쪽, 다음 쪽. 긴 본문(`?part=`)이 쓴다.
pub fn turn(t: &Turn) -> Html {
    html! {
        nav.turn aria-label=(words::page_of(t.page, t.pages)) data-role=(role::TURN) data-page=(t.page) data-pages=(t.pages) {
            @if let Some(n) = t.prev() {
                a.b.prev href=(t.href(n, "")) rel="prev" { (icon(Icon::Chev, Size::Row)) span { (words::PREV_PAGE) } }
            }
            span.at { (words::page_of(t.page, t.pages)) }
            @if let Some(n) = t.next() {
                a.b.next href=(t.href(n, "")) rel="next" { span { (words::NEXT_PAGE) } (icon(Icon::Chev, Size::Row)) }
            }
        }
    }
}

fn fix_form(p: &ProposalView, f: &Fix) -> Html {
    html! {
        form.edit method="post" action=(f.act.path) data-role=(role::PROPOSAL_FIX) {
            (hidden(&f.act))
            @for x in &f.fields {
                @if x.area {
                    label.fld {
                        span.lb { (x.label) }
                        textarea.area name=(x.name) rows="8" maxlength=(x.max) { (x.value) }
                    }
                } @else {
                    (field(&x.label, &x.name, &x.value, x.max, x.hint, false))
                }
            }
            div.acts {
                button.b.p type="submit" data-role=(role::ACTION) data-action=(f.act.action.name) {
                    (icon(Icon::Accept, Size::Row)) span { (words::PROPOSAL_FIX_SAVE) }
                }
                a.b href={ (crate::views::proposal::PREFIX) (p.id) } { (icon(Icon::Reject, Size::Row)) span { (words::PROPOSAL_FIX_CANCEL) } }
            }
        }
    }
}

fn change_part(c: &Change) -> Html {
    html! {
        @match c {
            Change::Memory { title, body } => {
                p.q { (title) }
                @if !body.trim().is_empty() { p.pre { (body) } }
            }
            Change::Tags { add, remove } => {
                div.chips {
                    @for t in add { span.c data-role=(role::CHIP) data-change="add" { (icon(Icon::Add, Size::Small)) span { (words::tag_add(t)) } } }
                    @for t in remove { span.c.del data-role=(role::CHIP) data-change="remove" { (icon(Icon::Reject, Size::Small)) span { (words::tag_remove(t)) } } }
                }
            }
            Change::Text { before, find, replace, after } => {
                p.diff {
                    @if !before.is_empty() { span.cx { (before) } }
                    del { span.vh { (words::PROPOSAL_DEL) } (find) }
                    ins { span.vh { (words::PROPOSAL_INS) } (replace) }
                    @if !after.is_empty() { span.cx { (after) } }
                }
            }
            Change::Split { name, count, titles } => {
                p.q { (words::SPLIT_NAME_LABEL) " " b { (name) } }
                p.m { (words::split_count(*count)) }
                (titles_list(titles))
            }
            Change::Fields(f) => {
                div.scroll {
                    table.tbl {
                        thead { tr { th scope="col" { (words::PROPOSAL_FIELD) } th scope="col" { (words::PROPOSAL_NOW) } th scope="col" { (words::PROPOSAL_NEXT) } } }
                        tbody { @for (k, now, next) in f { tr { th scope="row" { (k) } td { (now) } td { b { (next) } } } } }
                    }
                }
            }
        }
    }
}

/// 제안 하나. 묻는 것, 누가 언제, 대상과 까닭, 바뀔 값, 고르기(또는 끝난 상태 한 줄).
pub fn proposal(p: &ProposalView, you: &You) -> Html {
    let fixing = p.fix.as_ref().filter(|f| f.open);
    let acts: Vec<&Act> = p.acts.iter().filter(|a| you.can_write() && you.can(a.action)).collect();
    let closed = p.status != "open" || !p.live;
    html! {
        article.prop data-role=(role::PROPOSAL) data-id=(p.id) data-kind=(p.kind) data-status=(p.status) data-live=(p.live) {
            header.ihd {
                @if let Some(w) = &p.who { (who_badge(w, Size::Row)) } @else { span.ki { (icon(Icon::Memory, Size::Row)) } }
                div {
                    h1 { (p.ask) }
                    @if p.who.is_some() || p.time.is_some() {
                        p.m {
                            @if let Some(w) = &p.who { span.nm { (w.name()) } }
                            @if let Some(t) = &p.time { @if p.who.is_some() { span.sep aria-hidden="true" { " | " } } time { (t) } }
                        }
                    }
                }
            }
            dl.flds {
                div { dt { (words::PROPOSAL_ITEM) } dd { a.tl href=(p.item.href) { (p.item.title) } } }
                @if let Some(w) = &p.why { div { dt { (words::PROPOSAL_WHY) } dd { (w) } } }
            }
            section.chg data-role=(role::PROPOSAL_CHANGE) aria-labelledby="h-chg" {
                h2 id="h-chg" { (words::PROPOSAL_CHANGE) }
                (change_part(&p.change))
            }
            @if let Some(w) = p.warn { p.hint.warn { (icon(Icon::Warn, Size::Small)) span { (words::reason(w)) } } }
            @if closed {
                p.state { (icon(Icon::Accept, Size::Small)) span { (words::proposal_state(&p.status)) } }
            } @else if p.later {
                p.hint { (icon(Icon::Later, Size::Small)) span { (words::PROPOSAL_LATER_UNTIL) } }
            }
            @if let Some(f) = fixing {
                (fix_form(p, f))
            } @else if !acts.is_empty() {
                div.acts {
                    @for a in acts.iter().filter(|a| a.primary) { (act_button(a)) }
                    @if p.fix.is_some() {
                        a.b href={ (crate::views::proposal::PREFIX) (p.id) "?edit=1" } data-role=(role::PROPOSAL_FIX_OPEN) {
                            (icon(Icon::Edit, Size::Row)) span { (words::PROPOSAL_FIX) }
                        }
                    }
                    @for a in acts.iter().filter(|a| !a.primary) { (act_button(a)) }
                }
            }
        }
    }
}

/// 봇 카드 하나. 머리(배지, 이름, 하는 일, 상태 칩), 오늘 한 일, 최근 묶음 줄, 더 보기, 지키는 규칙 한 줄.
pub fn bot_card(b: &BotCard, you: &You) -> Html {
    let head = format!("h-bot-{}", b.actor.bytes().map(|c| format!("{c:02x}")).collect::<String>());
    html! {
        article.botc data-role=(role::BOT) data-actor=(b.actor) data-state=(b.state.code()) aria-labelledby=(head) {
            header.bhd {
                (who_badge(&b.who, Size::Card))
                div {
                    h2 id=(head) {
                        @if let Some(h) = &b.href { a href=(h) { (b.who.name()) } } @else { (b.who.name()) }
                    }
                    @if let Some(r) = &b.role { p.role { (r) } }
                }
                // 배지는 사람이 볼 일(나를 기다림)에만 단다. 하는 중, 쉬는 중은 묶음 줄과 오늘 수가 이미 보인다
                @if b.state == crate::doc::BotState::Waiting {
                    span.st data-role=(role::BOT_STATE) data-state=(b.state.code()) { (b.state.word()) }
                }
            }
            p.m {
                span { (words::bot_today(b.today)) }
                @if let Some(t) = &b.last { span.sep aria-hidden="true" { " | " } span { (words::bot_last(t)) } }
                @if b.asks > 0 { span.sep aria-hidden="true" { " | " } a href={ "/now#" (role::SEC_WAITING) } { (words::bot_asks(b.asks)) } }
            }
            h3 { (words::BOT_SETS) }
            @if b.sets.is_empty() {
                p.empty { (words::EMPTY_SETS) }
            } @else {
                div.rows { @for r in &b.sets { (row(r, you)) } }
            }
            @if let Some(h) = b.href.as_ref().filter(|_| b.more > 0) {
                p.more data-role=(role::MORE) { a.b href=(h) { (icon(Icon::Open, Size::Row)) span { (words::more(b.more)) } } }
            }
        }
    }
}

/// 묶음 하나. 누가 언제 왜 어디서, 상태 한 줄, 되돌리기, 바뀐 항목과 연결, 되돌리지 않고 둔 것.
pub fn set_view(v: &SetView, you: &You) -> Html {
    let acts: Vec<&Act> = v.acts.iter().filter(|a| you.can_write() && you.can(a.action)).collect();
    let part = |id: &str, title: &str, note: Option<&str>, rows: &[Row]| {
        html! {
            @if !rows.is_empty() {
                section.sec data-role=(role::SET_PART) data-part=(id) aria-labelledby={ "h-" (id) } {
                    h2 id={ "h-" (id) } { (title) @if let Some(n) = note { small { (n) } } }
                    div.rows { @for r in rows { (row(r, you)) } }
                }
            }
        }
    };
    html! {
        article.set data-role=(role::SET) data-id=(v.id) data-actor=(v.actor) data-live=(v.live) data-reverted=(v.reverted) {
            header.ihd {
                @if let Some(w) = &v.who { (who_badge(w, Size::Row)) } @else { span.ki { (icon(Icon::Edit, Size::Row)) } }
                div {
                    h1 { (v.title) }
                    p.m {
                        @if let Some(w) = &v.who { a.nm href=(v.bot_href) { (w.name()) } span.sep aria-hidden="true" { " | " } }
                        time { (v.when) }
                    }
                }
            }
            @if v.why.is_some() || v.source.is_some() {
                dl.flds {
                    @if let Some(w) = &v.why { div { dt { (words::SET_WHY) } dd { (w) } } }
                    @if let Some(s) = &v.source { div { dt { (words::SET_FROM) } dd { (s) } } }
                }
            }
            @if let Some(s) = &v.state {
                p.state { (icon(if v.reverted { Icon::Revert } else { Icon::Later }, Size::Small)) span { (s) } }
            }
            @if !acts.is_empty() {
                div.acts { @for a in acts { (act_button(a)) } }
            }
            (part("kept", words::SET_KEPT, Some(words::SET_KEPT_NOTE), &v.kept))
            (part("items", words::SET_ITEMS, None, &v.items))
            (part("links", words::SET_LINKS, None, &v.links))
            @if v.items.is_empty() && v.links.is_empty() { p.empty { (words::EMPTY_SETS) } }
        }
    }
}

/// 켜고 끄는 스위치(공용 부품). 누르면 양식이 반대 값을 보낸다(스크립트 없이 된다). `aria-checked` 가 지금 상태다.
/// 동작이 없으면(보기만) 누를 수 없는 같은 모양을 그린다. 상태는 손잡이 자리만이 아니라 글자로도 보인다.
pub fn switch(label: &str, on: bool, state: &str, act: Option<&Act>, describe: Option<&str>) -> Html {
    let inner = html! {
        span.tr aria-hidden="true" {}
        span.sl { (label) }
        span.sv { (state) }
    };
    html! {
        @match act {
            Some(a) => {
                form.act method="post" action=(a.path) {
                    (hidden(a))
                    button.sw type="submit" role="switch" aria-checked=(on) aria-describedby=[describe]
                        data-role=(role::SWITCH) data-action=(a.action.name) { (inner) }
                }
            }
            None => {
                span.sw.ro role="switch" aria-checked=(on) aria-disabled="true" aria-describedby=[describe] data-role=(role::SWITCH) { (inner) }
            }
        }
    }
}

/// 안쪽 모듈 줄(「연결」 화면 아래). 있는지는 설정 파일이 정한다. 바깥 모듈은 위의 카드(`module_card`)다.
pub fn modules(list: &[ModuleLine], you: &You) -> Html {
    // 새 화면이 있는 켜진 안쪽 모듈은 그 화면으로 간다(폰에서 메뉴 칸이 접혀도 여기서 연다). 회계는 주인 쪽만 본다
    let href = |l: &ModuleLine| match l.name {
        _ if !l.on => None,
        crate::views::ledger::MODULE if crate::views::ledger::owner_side(you.code) => Some(crate::views::ledger::INBOX),
        crate::views::ms::MODULE => Some(crate::views::ms::PATH),
        _ => None,
    };
    html! {
        section.sec.mods data-role=(role::MODULES) aria-labelledby="h-mods" {
            h2 id="h-mods" { (words::MODULES_TITLE) }
            ul {
                @for l in list {
                    li data-module=(l.name) data-on=(l.on) {
                        @if let Some(h) = href(l) {
                            (link_row(h, html! { span { (l.title) } }))
                        } @else {
                            span.mt {
                                span { (l.title) }
                                // 켜짐은 당연한 상태라 배지를 달지 않는다
                                @if !l.on { span.st data-state="off" { (words::MODULE_OFF) } }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// 바깥 모듈 하나(공용 부품). 「연결」 화면에서는 카드(이름, 상태, 스위치, 칸 줄, 그 화면 열기, 규칙),
/// 모듈 화면에서는 머리(스위치 대신 「연결 설정」)다. 스위치는 받는 문이 있고 상태를 읽었을 때만 그린다.
pub fn module_card(m: &LinkView) -> Html {
    let rule_id = format!("rule-{}", m.name);
    html! {
        article.botc.modc.head[m.head] data-role=(role::MODULE) data-module=(m.name) data-state=(m.link.code()) {
            div.bhd {
                (icon(m.icon, Size::Card))
                div {
                    // 그 화면으로 가는 길은 아래 「화면 열기」 하나다(이름 줄 높이가 카드마다 같게)
                    @if m.head { h1 { (m.title) } } @else { h2 { (m.title) } }
                    p.role { (m.role) }
                }
                // 켜짐, 꺼짐은 아래 스위치(모듈 화면은 알림)가 보인다. 배지는 연결 전, 준비 중, 모름에만 단다
                @if !matches!(m.link, Link::On | Link::Off) { span.st data-state=(m.link.code()) { (m.link.word()) } }
            }
            @if let Some(d) = m.door.as_ref().filter(|_| !m.head) {
                div.dr data-role=(role::DOOR) data-state=(if d.open { "open" } else { "shut" }) {
                    (switch(&words::link_switch(m.title), d.open, if d.open { words::LINK_ON } else { words::LINK_OFF }, d.act.as_ref(), Some(&rule_id)))
                }
            }
            @if let Link::Hidden(code) = m.link {
                p.dm data-code=(code) { (words::reason(code)) }
            }
            @if !m.fields.is_empty() {
                dl.flds { @for (k, v) in &m.fields { div { dt { (k) } dd { (v) } } } }
            }
            @if m.head {
                div.acts {
                    a.b href=(crate::outer::PATH) data-role=(role::LINK_SETTINGS) { (icon(Icon::Link, Size::Row)) span { (words::LINK_SETTINGS) } }
                }
            } @else if m.link.in_menu() {
                div.acts {
                    a.b href=(m.href) data-role=(role::MODULE_OPEN) { (icon(m.icon, Size::Row)) span { (words::module_open(m.title)) } }
                }
            }
            // 규칙 풀이는 「연결」 화면(스위치 옆)에서 펼쳐 두고, 모듈 화면 머리에서는 접는다(목록이 먼저 보이게)
            details.vfold.rulef open[!m.head] {
                summary { (icon(Icon::Chev, Size::Small)) span { (words::LINK_RULE) } }
                p.rule id=(rule_id) { (m.rule) }
            }
        }
    }
}

/// 「리베레토에서 열기」. 엔그램 밖 주소라 새 창으로 열고 이 화면의 주소를 넘기지 않는다.
fn away_link(url: &str) -> Html {
    html! {
        a.b href=(url) target="_blank" rel="noopener noreferrer" data-role=(role::LIBRETTO_OPEN) {
            (icon(Icon::Open, Size::Row)) span { (words::LIB_OPEN) }
        }
    }
}

/// 리베레토로 보낼 글(공용 부품). 보내기 전 확인, 고친 글 다시 보내기, 보낸 줄 하나가 같다: 나갈 제목, 노트, 알림(막는 까닭,
/// 상태), 달라진 곳(고친 글만, 글 전체로 바꿔 봄), 칸 줄, 나갈 본문 그대로(글자 그대로, 그리지 않는다), 동작 위 풀이, 동작,
/// 리베레토에서 열기, 돌아가기.
pub fn send_view(v: &SendView, you: &You) -> Html {
    let acts: Vec<&Act> = v.acts.iter().filter(|a| you.can_write() && you.can(a.action)).collect();
    html! {
        article.prop.send data-role=(role::SEND) data-code=(v.code) data-id=[v.id.as_deref()] data-state=[v.state.as_deref()] {
            header.ihd {
                span.ki { (icon(Icon::Book, Size::Row)) }
                div {
                    h1 { (v.title) }
                    @if let Some((_, t)) = &v.note {
                        p.m { span { (words::F_NOTE) } span.sep aria-hidden="true" { " | " } span { (t) } }
                    }
                }
            }
            @for n in &v.notes { (notice(n)) }
            // 고친 글은 달라진 곳이 먼저다(무엇이 바뀌었는지가 고를 거리). 칸 줄과 나갈 본문은 그 뒤
            @if let Some(d) = &v.diff {
                section.chg data-role=(role::SEND_DIFF) aria-labelledby="h-send-diff" {
                    h2 id="h-send-diff" { (words::LIB_DIFF) small { (d.note) } }
                    (chip_links(&d.chips, role::SEND_VIEW))
                    @if d.all { pre.diff data-role=(role::SEND_BODY) { (v.body) } } @else { (diff_flow(d)) }
                }
            }
            @if !v.fields.is_empty() {
                dl.flds { @for (k, val) in &v.fields { div { dt { (k) } dd { (val) } } } }
            }
            @if v.diff.is_none() {
                section.chg aria-labelledby="h-send-body" {
                    h2 id="h-send-body" { (words::LIB_BODY) }
                    pre.diff data-role=(role::SEND_BODY) { (v.body) }
                }
            }
            @if let Some(h) = v.hint.as_deref().filter(|_| !acts.is_empty()) { p.hint { (h) } }
            div.acts {
                @for a in &acts { (act_button(a)) }
                @if let Some(u) = &v.open { (away_link(u)) }
                // 노트로 가는 길은 단추 하나(누르는 칸 44). 확인 화면은 돌아가기가 곧 노트다
                @if let Some((id, _)) = &v.note {
                    @let note = format!("{}{id}", crate::views::item::PREFIX);
                    @if note != v.back.1 { a.b href=(note) { (icon(Icon::Note, Size::Row)) span { (words::LIB_NOTE_OPEN) } } }
                }
                a.b href=(v.back.1) { (icon(Icon::Chev, Size::Row)) span { (v.back.0) } }
            }
        }
    }
}

/// 달라진 곳(공용 부품). 달라진 곳 하나가 한 문단이고, 그대로인 글은 흐리게, 빠진 글은 지운 줄, 들어간 글은 밑줄이다
/// (제안의 고칠 글과 같은 `.diff` 모양). 빠짐과 들어감은 화면 읽기에도 들리게 숨은 말을 단다. 제목이 바뀌었으면 맨 앞이다.
pub fn diff_flow(d: &SendDiff) -> Html {
    html! {
        div.diff.flow {
            @if let Some((before, after)) = &d.title {
                p data-role=(role::SEND_PIECE) data-code="title" {
                    span.cx { (words::LIB_DIFF_TITLE) " " }
                    del { span.vh { (words::PROPOSAL_DEL) } (before) }
                    ins { span.vh { (words::PROPOSAL_INS) } (after) }
                }
            }
            @for p in &d.pieces {
                p data-role=(role::SEND_PIECE) {
                    @for (m, t) in p {
                        @match m {
                            Mark::Same => span.cx { (t) },
                            Mark::Del => del { span.vh { (words::PROPOSAL_DEL) } (t) },
                            Mark::Ins => ins { span.vh { (words::PROPOSAL_INS) } (t) },
                        }
                    }
                }
            }
            @if d.pieces.is_empty() && d.title.is_none() { p.cx { (words::LIB_DIFF_NONE) } }
            @if d.more > 0 { p.cx { (words::lib_diff_more(d.more)) } }
        }
    }
}

pub fn block(b: &Block, you: &You) -> Html {
    match b {
        Block::Item(it) => item(it, you),
        Block::Proposal(p) => proposal(p, you),
        Block::Seat(s) => seat_box(s),
        Block::Fail(f) => fail(f),
        Block::Notice(n) => notice(n),
        Block::NowBar(n) => nowbar(n),
        Block::Score(s) => score(s),
        Block::Section(s) => section(s, you),
        Block::Bot(c) => bot_card(c, you),
        Block::Set(v) => set_view(v, you),
        Block::Modules(m) => modules(m, you),
        Block::Module(m) => module_card(m),
        Block::Map(m) => star_map(m),
        Block::Star(h) => star_head(h, you),
        Block::Split(f) => split_form(f),
        Block::Fix(f) => star_fix_form(f),
        Block::Rename(f) => rename_form(f),
        Block::Merge(f) => merge_form(f, you),
        Block::Send(v) => send_view(v, you),
        Block::Notes(v) => crate::notes::html(v, you),
        Block::NoteList(v) => crate::note_list::html(v, you),
        Block::Ledger(v) => ledger(v, you),
        Block::Memory(v) => memory(v, you),
        Block::Cal(v) => cal(v, you),
        Block::FindBar(b) => find_bar(b),
        Block::Later(l) => later(l),
        Block::Meals(v) => meals(v, you),
        Block::Ms(v) => ms::view(v, you),
        Block::Types(v) => note_types::view(v, you),
        Block::Routines(v) => routines::view(v, you),
        Block::Review(h) => review::view(h),
        Block::Links(l) => link_rows(l),
        Block::NoteImport(v) => note_import::view(v, you),
        Block::Projects(v) => projects::list(v, you),
        Block::Project(v) => projects::page(v, you),
        Block::People(v) => people::list(v, you),
        Block::Person(v) => people::page(v, you),
    }
}

/// 칩 줄(공용 부품). 지도 아래(떠 있는 것, 작은 별, 기억), 별 머리의 아래 별, 항목의 붙은 별이 같은 부품이다.
/// 칩은 링크이고 누르는 칸은 44 다. 지금 화면인 칩은 채워 그리고 `aria-current` 를 단다.
pub fn chip_links(chips: &[Chip], what: &'static str) -> Html {
    html! {
        @if !chips.is_empty() {
            div.chips.links data-role=(what) {
                @for c in chips {
                    a.c href=(c.href) data-role=(role::CHIP) data-code=(c.code) aria-current=[c.here.then_some("page")] {
                        span { (c.label) }
                        @if let Some(n) = c.count { b { (n) } }
                    }
                }
            }
        }
    }
}

/// 지도의 가운데(viewBox 360 x 412).
const MAP_CENTER: (f64, f64) = (180.0, 185.0);
/// 원(오늘 고리가 있으면 고리)의 바깥 끝에서 이름 글줄까지, 이름 글줄에서 둘째 줄까지. 고리가 있어도 없어도 보이는 틈이 같다.
const NAME_DROP: f64 = 21.0;
const COUNT_DROP: f64 = 17.0;

/// 지도 둘레의 자리(가운데에서 가로 134, 세로 162 의 타원, 맨 위 조금 왼쪽부터 시계 방향)와 원 반지름(수의 로그 눈금, 14~28).
/// 세로를 더 길게 둬서 둘째 줄이 아래 별에 닿지 않는다.
fn map_spot(k: usize, n: usize, total: usize) -> (f64, f64, f64) {
    let a = (-112.0 + 360.0 * k as f64 / n.max(1) as f64).to_radians();
    let t = (total.clamp(1, 1300) as f64).log10() / 1300f64.log10();
    (MAP_CENTER.0 + 134.0 * a.cos(), MAP_CENTER.1 + 162.0 * a.sin(), 14.0 + 14.0 * t)
}

fn first_char(name: &str) -> String {
    name.trim().chars().next().map(String::from).unwrap_or_default()
}

/// 지도 원 안: 별 그림, 없으면 이름 첫 글자. 그림 크기는 원 반지름을 따른다.
fn disc_mark(name: &str, x: f64, y: f64, r: f64) -> Html {
    let size = (r * 1.1).clamp(18.0, 26.0);
    html! {
        @if let Some(i) = star_icon(name) {
            use.pic href={ "#" (i.id()) } x=(format!("{:.1}", x - size / 2.0)) y=(format!("{:.1}", y - size / 2.0))
                width=(format!("{size:.1}")) height=(format!("{size:.1}")) aria-hidden="true" {}
        } @else {
            text.ch x=(format!("{x:.1}")) y=(format!("{:.1}", y + 5.5)) text-anchor="middle" { (first_char(name)) }
        }
    }
}

/// 별자리 지도. 가운데 나(큰 별 안이면 그 별), 둘레에 별. 원 크기는 수, 고리(강조색)는 오늘 걸린 것이 있는 별이고 글로도 적는다.
/// 별마다 링크이고 누르는 칸(투명 원)은 반지름 26 이상이다. 글은 13 아래로 줄지 않게 지도 폭을 정했다(parts.css).
pub fn star_map(m: &MapView) -> Html {
    let n = m.stars.len();
    let (cx, cy) = MAP_CENTER;
    let label = |x: &crate::doc::MapStar| {
        let mut l = format!("{} | {}", x.name, words::star_total(x.total));
        if x.today > 0 {
            l.push_str(&format!(" | {}", words::star_today(x.today)));
        }
        l
    };
    let me = m.center.1 == crate::views::now::PATH;
    html! {
        div.map data-role=(role::STAR_MAP) {
            svg viewBox="0 0 360 412" aria-label=(words::STARS_MAP) {
                @for (k, _) in m.stars.iter().enumerate() {
                    @let (x, y, _) = map_spot(k, n, 1);
                    line.ln x1=(cx) y1=(cy) x2=(format!("{x:.1}")) y2=(format!("{y:.1}")) {}
                }
                a.ctr.me[me].here[m.center_here] href=(m.center.1) aria-label=(m.center.0) aria-current=[m.center_here.then_some("page")] {
                    circle.hit cx=(cx) cy=(cy) r="34" {}
                    circle.disc cx=(cx) cy=(cy) r="28" {}
                    // 가운데 「나」는 글자 그대로 둬 같은 이름의 별과 구별한다
                    @if me { text.ch x=(cx) y=(cy + 6.0) text-anchor="middle" { (m.center.0) } }
                    @else { (disc_mark(&m.center.0, cx, cy, 28.0)) }
                    @if !me { text.nm x=(cx) y=(cy + 28.0 + NAME_DROP) text-anchor="middle" { (words::clip(&m.center.0, 8)) } }
                }
                @for (k, x) in m.stars.iter().enumerate() {
                    @let (px, py, r) = map_spot(k, n, x.total);
                    @let (fx, fy) = (format!("{px:.1}"), format!("{py:.1}"));
                    // 눈에 보이는 바깥 끝: 고리는 원에서 4 밖에 2.5 굵기, 고리가 없으면 원 테두리의 반
                    @let name_y = py + r + if x.today > 0 { 5.25 } else { 0.75 } + NAME_DROP;
                    a.st.here[x.here].due[x.today > 0] href=(x.href) aria-label=(label(x)) aria-current=[x.here.then_some("page")]
                        data-role=(role::MAP_STAR) data-id=(x.id) {
                        circle.hit cx=(fx) cy=(fy) r=(format!("{:.1}", r.max(26.0))) {}
                        @if x.today > 0 { circle.lit cx=(fx) cy=(fy) r=(format!("{:.1}", r + 4.0)) {} }
                        circle.disc cx=(fx) cy=(fy) r=(format!("{r:.1}")) {}
                        (disc_mark(&x.name, px, py, r))
                        text.nm x=(fx) y=(format!("{name_y:.1}")) text-anchor="middle" { (words::clip(&x.name, 6)) }
                        text.ct.td[x.today > 0] x=(fx) y=(format!("{:.1}", name_y + COUNT_DROP)) text-anchor="middle" {
                            // 오늘 걸린 것이 있으면 총수 대신 그것을 적는다(총수는 원 크기와 목록에 있고, 둘을 이으면 옆 별에 가린다)
                            @if x.today > 0 { (words::star_today(x.today)) } @else { (words::star_total(x.total)) }
                        }
                    }
                }
            }
            @if m.stars.is_empty() { p.empty { (words::STARS_EMPTY) } }
            (chip_links(&m.chips, role::CHIPS))
        }
    }
}

/// 넓은 화면 별 판의 곁 지도 조각(`/about?part=map`). 읽지 못하면 까닭 한 줄.
pub fn side_map(m: &Result<MapView, &'static str>) -> Html {
    match m {
        Ok(m) => star_map(m),
        Err(why) => html! { p.empty { (words::reason(why)) } },
    }
}

/// 옮길 노트 제목 몇 개(나누기 카드, 나누기 제안).
fn titles_list(titles: &[String]) -> Html {
    html! {
        @if !titles.is_empty() {
            ul.ttl { @for t in titles { li { (t) } } }
        }
    }
}

/// 나누기 권하기 카드(묻는 카드 `.ask` 와 같은 부품). 봇 제안이면 그 봇, 아니면 깃발. 쓸 수 있는 사람에게만 단추를 그린다.
fn split_card(c: &SplitCard, you: &You) -> Html {
    let acts: Vec<&Act> = c.acts.iter().filter(|a| you.can_write() && you.can(a.action)).collect();
    let fix = c.fix.as_deref().filter(|_| you.can_write() && you.can(find("star_split")));
    let fix_label = if c.code == "proposal" { words::PROPOSAL_FIX } else { words::SPLIT_FIX };
    html! {
        section.ask.split.go[c.href.is_some()] data-role=(role::SPLIT_CARD) data-code=(c.code) {
            div.hd {
                @if let Some(w) = &c.who { (who_badge(w, Size::Row)) } @else { (icon(Icon::Flag, Size::Row)) }
                div {
                    @if let Some(w) = &c.who { p.who { b { (w.name()) } } }
                    @if let Some(h) = &c.href { a.q href=(h) { (c.ask) } } @else { p.q { (c.ask) } }
                }
            }
            @if let Some(n) = &c.note { p.w { (n) } }
            (titles_list(&c.titles))
            @if !acts.is_empty() || fix.is_some() {
                div.acts {
                    @for a in acts.iter().filter(|a| a.primary) { (act_button(a)) }
                    @if let Some(f) = fix { a.b href=(f) data-role=(role::SPLIT_OPEN) { (icon(Icon::Edit, Size::Row)) span { (fix_label) } } }
                    @for a in acts.iter().filter(|a| !a.primary) { (act_button(a)) }
                }
            }
        }
    }
}

/// 고르기 목록(공용 부품). 한 줄 전체가 누르는 칸(44 이상)이다: 진짜 네모 칸은 줄을 덮고 보이지 않으며, 보이는 네모는
/// 그 옆의 `.box` 가 그린다. 고른 것은 `name=value` 로 함께 간다.
pub fn pick_list(title: &str, note: Option<&str>, picks: &[Pick], empty: &str) -> Html {
    html! {
        fieldset.picks data-role=(role::PICKS) {
            legend { (title) }
            @if let Some(n) = note { p.hint { (n) } }
            @if picks.is_empty() { p.hint { (empty) } }
            @for p in picks {
                label.pk data-role=(role::PICK) {
                    input type="checkbox" name=(p.name) value=(p.value) checked[p.on];
                    span.box aria-hidden="true" { (icon(Icon::Accept, Size::Small)) }
                    span {
                        span.t { (p.label) }
                        @if !p.meta.is_empty() {
                            span.m {
                                @for (i, m) in p.meta.iter().enumerate() {
                                    @if i > 0 { span.sep aria-hidden="true" { " | " } }
                                    span { (m) }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// 별 나누기 양식. 새 아래 별 이름(입력 칸과 같은 `.in`), 묶음과 노트 고르기, 나누기와 그만 나누기.
pub fn split_form(f: &SplitForm) -> Html {
    html! {
        section.splitf aria-labelledby="h-split" {
            h2 id="h-split" { (icon(Icon::Layers, Size::Row)) span { (words::SPLIT_TITLE) } }
            form.edit method="post" action=(f.act.path) data-role=(role::STAR_SPLIT) {
                (hidden(&f.act))
                (field(words::SPLIT_NAME_LABEL, "name", &f.name, 100, Some(words::SPLIT_NAME_HINT), true))
                @if !f.groups.is_empty() {
                    (pick_list(words::SPLIT_GROUPS, Some(words::SPLIT_GROUPS_NOTE), &f.groups, ""))
                }
                (pick_list(words::SPLIT_NOTES, Some(words::SPLIT_NOTES_NOTE), &f.notes, words::SPLIT_NOTES_EMPTY))
                @if f.more > 0 { p.hint { (words::split_more(f.more)) } }
                p.hint { (icon(Icon::Revert, Size::Small)) span { (words::SPLIT_KEEP) } }
                div.acts {
                    button.b.p type="submit" data-role=(role::ACTION) data-action=(f.act.action.name) {
                        (icon(Icon::Layers, Size::Row)) span { (f.act.action.label) }
                    }
                    a.b href=(f.cancel) { (icon(Icon::Reject, Size::Row)) span { (words::SPLIT_CANCEL) } }
                }
            }
        }
    }
}

/// 옮길 별 고르기(공용 부품). 입력 칸과 같은 `.fld .in` 안의 고르기 칸(높이 44)이고 큰 별마다 묶는다.
/// 기기의 고르기 화면(폰은 아래에서 올라오는 목록)을 쓴다. 별이 수십 개라 고르기 목록(`.picks`)보다 짧다.
pub(crate) fn star_choice(label: &str, name: &str, none: &str, groups: &[StarGroup], on: Option<&str>, hint: Option<&str>) -> Html {
    html! {
        label.fld data-role=(role::STAR_TO) {
            span.lb { (label) }
            span.in.sel {
                select name=(name) {
                    option value="" selected[on.is_none()] { (none) }
                    @for g in groups {
                        optgroup label=(g.label.as_deref().unwrap_or(words::FIX_TO_TOP)) {
                            @for (id, n) in &g.stars { option value=(id) selected[on == Some(id.as_str())] { (n) } }
                        }
                    }
                }
                (icon(Icon::Chev, Size::Small))
            }
            @if let Some(h) = hint { span.hint { (h) } }
        }
    }
}

/// 별 고치기 양식(공용 부품). 별 판은 노트를, 항목 화면은 붙은 별을 고르고(`.picks`), 옮길 별을 고른다.
/// 옮기기(주 단추)와 떼기가 같은 양식의 두 단추다(`do`). 항목 화면에서는 본문 자리에 앉는다.
pub fn star_fix_form(f: &FixForm) -> Html {
    let title = if f.code == "item" { words::FIX_ITEM_TITLE } else { words::FIX_TITLE };
    html! {
        section.fixf aria-labelledby="h-fix" data-code=(f.code) {
            h2 id="h-fix" { (icon(Icon::Edit, Size::Row)) span { (title) } }
            form.edit method="post" action=(f.act.path) data-role=(role::STAR_FIX) {
                (hidden(&f.act))
                (pick_list(f.picks_title, f.picks_note, &f.picks, f.picks_empty))
                @if let Some(n) = &f.next {
                    p.more data-role=(role::MORE) { a.b href=(n) rel="next" { (icon(Icon::Chev, Size::Row)) span { (words::NEXT_PAGE) } } }
                }
                @if let Some(h) = &f.hint { p.hint { (icon(Icon::Warn, Size::Small)) span { (h) } } }
                (star_choice(words::FIX_TO_LABEL, "to", words::FIX_TO_NONE, &f.to, f.to_on.as_deref(), Some(words::FIX_TO_HINT)))
                p.hint { (icon(Icon::Revert, Size::Small)) span { (words::FIX_KEEP) } }
                div.acts {
                    button.b.p type="submit" name="do" value="move" data-role=(role::ACTION) data-action=(f.act.action.name) data-do="move" {
                        (icon(Icon::Delegate, Size::Row)) span { (words::FIX_MOVE) }
                    }
                    button.b type="submit" name="do" value="remove" data-role=(role::ACTION) data-action=(f.act.action.name) data-do="remove" {
                        (icon(Icon::Reject, Size::Row)) span { (words::FIX_REMOVE) }
                    }
                    a.b href=(f.cancel) { span { (words::FIX_CANCEL) } }
                }
            }
        }
    }
}

/// 별 이름 바꾸기 양식. 칸은 고치는 양식과 같은 `.fld .in` 이다.
pub fn rename_form(f: &RenameForm) -> Html {
    html! {
        section.fixf aria-labelledby="h-rename" {
            h2 id="h-rename" { (icon(Icon::Edit, Size::Row)) span { (words::RENAME_TITLE) } }
            form.edit method="post" action=(f.act.path) data-role=(role::STAR_RENAME) {
                (hidden(&f.act))
                (field(words::RENAME_LABEL, "name", &f.name, 100, Some(words::RENAME_HINT), true))
                div.acts {
                    button.b.p type="submit" data-role=(role::ACTION) data-action=(f.act.action.name) {
                        (icon(Icon::Edit, Size::Row)) span { (f.act.action.label) }
                    }
                    a.b href=(f.cancel) { span { (words::FIX_CANCEL) } }
                }
            }
        }
    }
}

/// 별 합치기 양식(공용 부품). 위는 합칠 별 고르기(옮길 별 고르기와 같은 칸, 쓰지 않는 GET 양식이라 미리 보기만 연다),
/// 고르면 아래에 미리 보기: 한 줄 요약, 수, 풀이, 따라갈 아래 별(칩 줄), 옮겨 갈 노트(줄 부품), 거절 까닭, 합치기 단추.
pub fn merge_form(f: &MergeForm, you: &You) -> Html {
    html! {
        section.fixf.mergef aria-labelledby="h-merge" data-role=(role::STAR_MERGE) {
            h2 id="h-merge" { (icon(Icon::Layers, Size::Row)) span { (words::MERGE_TITLE) } }
            form.edit method="get" action=(f.base) {
                input type="hidden" name="merge" value="1";
                (star_choice(words::MERGE_TO_LABEL, "into", words::MERGE_TO_NONE, &f.to, f.to_on.as_deref(), f.hint))
                div.acts {
                    button.b.p[f.plan.is_none()] type="submit" data-role=(role::MERGE_LOOK) {
                        (icon(Icon::Search, Size::Row)) span { (words::MERGE_LOOK) }
                    }
                    @if f.plan.is_none() { a.b href=(f.cancel) { span { (words::MERGE_CANCEL) } } }
                }
            }
            @if let Some(p) = &f.plan {
                div.plan data-code=[p.refuse.as_ref().map(|r| r.0)] {
                    h3 { span { (words::MERGE_PLAN) } span.sep aria-hidden="true" { "|" } a.lk href=(p.into.1) { (icon(Icon::Stars, Size::Small)) span { (p.into.0) } } }
                    @if !p.ask.is_empty() { p.q { (p.ask) } }
                    @if !p.counts.is_empty() {
                        p.m {
                            @for (i, c) in p.counts.iter().enumerate() {
                                @if i > 0 { span.sep aria-hidden="true" { " | " } }
                                span { (c) }
                            }
                        }
                    }
                    @for n in &p.notes { p.hint { (icon(Icon::Stars, Size::Small)) span { (n) } } }
                    @if !p.subs.is_empty() {
                        div.subs { p.lb { (words::MERGE_SUBS) } (chip_links(&p.subs, role::MERGE_SUBS)) }
                    }
                    @if let Some((code, text)) = &p.refuse {
                        (notice(&Notice { code, level: Level::Warn, text: text.clone(), link: None }))
                    }
                    @if p.refuse.is_none() {
                        div.rows data-role=(role::MERGE_NOTES) {
                            p.lb { (words::MERGE_NOTES) " " small { (words::MERGE_NOTES_NOTE) } }
                            @if p.rows.is_empty() { p.empty { (words::MERGE_NOTES_EMPTY) } }
                            @for r in &p.rows { (row(r, you)) }
                            @if p.more > 0 { p.more data-role=(role::MORE) { (words::merge_more(p.more)) } }
                        }
                    }
                    @if p.act.is_some() { p.hint { (icon(Icon::Revert, Size::Small)) span { (words::MERGE_KEEP) } } }
                    @let act = p.act.as_ref().filter(|a| you.can_write() && you.can(a.action));
                    div.acts {
                        @if let Some(a) = act {
                            form.act method="post" action=(a.path) {
                                (hidden(a))
                                button.b.p type="submit" data-role=(role::ACTION) data-action=(a.action.name) {
                                    (icon(Icon::Layers, Size::Row)) span { (a.action.label) }
                                }
                            }
                        }
                        @if let Some(r) = &p.reverse {
                            a.b href=(r) data-role=(role::MERGE_OPEN) { (icon(Icon::Revert, Size::Row)) span { (words::MERGE_REVERSE) } }
                        }
                        a.b href=(f.cancel) { span { (words::MERGE_CANCEL) } }
                    }
                }
            }
        }
    }
}

/// 별 하나의 머리. 위 길(별자리, 큰 별), 이름(명조), 수 한 줄, 알림, 나누기 권하기, 나누기 여는 길, 아래 별 칩.
pub fn star_head(h: &StarHead, you: &You) -> Html {
    html! {
        header.shd data-role=(role::STAR) data-id=[h.id.as_deref()] {
            @if !h.crumbs.is_empty() {
                nav.crumbs aria-label=(words::STARS_CRUMBS) {
                    @for (i, (n, href)) in h.crumbs.iter().enumerate() {
                        @if i > 0 { span.sep aria-hidden="true" { " | " } }
                        a.lk href=(href) { @if i == 0 { (icon(Icon::Stars, Size::Small)) } span { (n) } }
                    }
                }
            }
            h1 { (h.name) }
            @if !h.counts.is_empty() {
                p.m {
                    @for (i, c) in h.counts.iter().enumerate() {
                        @if i > 0 { span.sep aria-hidden="true" { " | " } }
                        span { (c) }
                    }
                }
            }
            @if let Some(n) = &h.note { p.note { (n) } }
            @if let Some((t, href)) = &h.merged {
                p.note { span { (t) } }
                div.acts { a.b href=(href) data-role=(role::STAR_MERGED) { (icon(Icon::Open, Size::Row)) span { (words::MERGED_GO) } } }
            }
            @if let Some(c) = &h.split { (split_card(c, you)) }
            (chip_links(&h.chips, role::CHIPS))
            @let open = |o: &Option<String>, name: &str| o.clone().filter(|_| you.can_write() && you.can(find(name)));
            @let (fix, split, rename) = (open(&h.fix_open, "star_fix"), open(&h.split_open, "star_split"), open(&h.rename_open, "star_rename"));
            @let merge = open(&h.merge_open, "star_merge");
            @if fix.is_some() || split.is_some() || rename.is_some() || merge.is_some() {
                div.acts {
                    @if let Some(o) = fix { a.b href=(o) data-role=(role::FIX_OPEN) { (icon(Icon::Edit, Size::Row)) span { (words::FIX_OPEN) } } }
                    @if let Some(o) = split { a.b href=(o) data-role=(role::SPLIT_OPEN) { (icon(Icon::Layers, Size::Row)) span { (words::SPLIT_OPEN) } } }
                    @if let Some(o) = merge { a.b href=(o) data-role=(role::MERGE_OPEN) { (icon(Icon::Layers, Size::Row)) span { (words::MERGE_OPEN) } } }
                    @if let Some(o) = rename { a.b href=(o) data-role=(role::RENAME_OPEN) { (icon(Icon::Edit, Size::Row)) span { (words::RENAME_OPEN) } } }
                }
            }
        }
    }
}

/// 한 줄 풀이 조각(`/say`). 입력 칸 아래에 종류, 날짜, 태그를 작은 칩으로 보인다.
pub fn say(line: &Line) -> Html {
    let chip = |ic: Option<Icon>, text: String| {
        html! { span.c data-role=(role::CHIP) { @if let Some(i) = ic { (icon(i, Size::Small)) } span { (text) } } }
    };
    html! {
        @match line {
            Line::Empty => {}
            Line::Find(_) => {
                (chip(Some(Icon::Search), words::CAP_FIND.to_owned()))
            }
            Line::Write(p) => {
                @let (ic, kind) = match p.kind {
                    capture::Kind::Task => (Icon::Task, words::KIND_TASK),
                    capture::Kind::Event => (Icon::Event, words::KIND_EVENT),
                    capture::Kind::Memory => (Icon::Memory, words::KIND_MEMORY),
                    capture::Kind::Meal => (Icon::Note, words::KIND_MEAL),
                };
                @if let Some(to) = &p.to {
                    (chip(Some(Icon::Delegate), format!("{} @{to}", words::CAP_DELEGATE)))
                    span.hint { (words::CAP_NOT_YET) }
                } @else {
                    (chip(Some(ic), kind.to_owned()))
                    @if let Some(sub) = p.sub { (chip(None, sub.to_owned())) }
                    @if p.kind != capture::Kind::Memory {
                        @let day = match p.day {
                            None => words::CAP_NO_DAY,
                            Some(-1) => words::YESTERDAY,
                            Some(0) => words::TODAY,
                            Some(1) => words::TOMORROW,
                            Some(_) => words::DAY_AFTER,
                        };
                        // 식단은 날짜가 없으면 오늘이다
                        (chip(Some(Icon::Event), if p.kind == capture::Kind::Meal && p.day.is_none() { words::TODAY } else { day }.to_owned()))
                    }
                    @if let (capture::Kind::Event, Some((h, m))) = (p.kind, p.at) {
                        (chip(None, match p.end { Some((eh, em)) => format!("{h:02}:{m:02}~{eh:02}:{em:02}"), None => format!("{h:02}:{m:02}") }))
                    }
                    @for t in &p.tags { (chip(None, format!("#{t}"))) }
                    @match p.problem() {
                        None => {},
                        Some("empty_text") => {},
                        Some(why) => span.hint.warn { (words::reason(why)) },
                    }
                }
            }
        }
    }
}

/// 입력 칸의 안내 글: 프로젝트 화면은 그 프로젝트에, 사람(장소) 화면은 그 사람(장소)과 이은 할 일이다.
fn capture_hint(d: &Doc) -> &'static str {
    match (&d.capture_project, &d.capture_with) {
        (Some(_), _) => words::CAP_PROJECT_PLACEHOLDER,
        (None, Some((_, hint))) => hint,
        (None, None) => words::CAP_PLACEHOLDER,
    }
}

/// 입력 칸. 쓸 수 없는 사람에게는 같은 자리에 「보기만」 띠를 둔다. 폴링이 다시 그리지 않게 `main` 밖에 둔다.
pub fn capture_bar(d: &Doc, seats: bool) -> Html {
    let write = find("write");
    html! {
        @if let (Some(key), true) = (&d.capture_key, d.you.can_write() && d.you.can(write)) {
            form.cap method="post" action=(write.path) data-role=(role::CAPTURE) {
                input type="hidden" name="key" value=(key);
                // 프로젝트 화면의 입력 칸은 그 프로젝트에 넣는다
                @if let Some(p) = &d.capture_project { input type="hidden" name="project" value=(p); }
                // 사람(장소) 화면의 입력 칸은 그 사람(장소)과 잇는다
                @if let Some((w, _)) = &d.capture_with { input type="hidden" name="with" value=(w); }
                div.bar {
                    label.in {
                        (icon(Icon::Add, Size::Row))
                        input #cap type="text" name="text" autocomplete="off" enterkeyhint="done" maxlength=(capture::TITLE_MAX * 2)
                            placeholder=(capture_hint(d)) aria-label=(words::CAP_LABEL) aria-describedby="say" required
                            hx-get="/say" hx-trigger="input delay:150ms" hx-target="#say" hx-swap="innerHTML";
                    }
                    button.b.p type="submit" data-role=(role::ACTION) data-action=(write.name) { (icon(Icon::Add, Size::Row)) span { (write.label) } }
                }
                div.say #say data-role=(role::SAY) aria-live="polite" {}
            }
        } @else if let Some(code) = d.you.read_only.filter(|_| d.path.is_some()) {
            div.cap.ro data-role=(role::CAPTURE) data-read-only=(code) {
                (icon(Icon::Open, Size::Row))
                p {
                    b { (words::READ_ONLY) }
                    span.sep aria-hidden="true" { " | " }
                    span { (if code == "local_read_only" { words::LOCAL_READ_ONLY } else { words::DEVICE_READ_ONLY }) }
                    @if let Some(n) = d.you.note { " " span.code { "(" (n) ")" } }
                }
                // 맥미니 같은 보기만 기기는 사람 기기에서 승인받는다(승인이 켜져 있고 승인 화면이 아닐 때)
                @if seats && d.path.as_deref() != Some(crate::seat::PATH) {
                    a.b href=(crate::seat::PATH) { (icon(Icon::Accept, Size::Row)) span { (words::SEAT_LINK) } }
                }
            }
        }
    }
}

/// 쓰고 난 뒤의 알림. 입력 칸 위에 잠깐 뜬다. 되돌릴 수 있으면 되돌리기 단추를 함께 둔다.
pub fn toast(t: &Toast, you: &You) -> Html {
    html! {
        div.toast.warn[t.warn] data-role=(role::TOAST) data-code=(t.code) role=(if t.warn { "alert" } else { "status" }) {
            @if t.warn { (icon(Icon::Warn, Size::Row)) }
            p { (t.text) }
            @if let Some(u) = t.undo.as_ref().filter(|u| you.can_write() && you.can(u.action)) {
                form.act method="post" action=(u.path) {
                    (hidden(u))
                    button.lk type="submit" data-role=(role::ACTION) data-action=(u.action.name) { (icon(Icon::Revert, Size::Row)) span { (u.action.label) } }
                }
            }
        }
    }
}

/// 폰 아래 막대에 그대로 두는 바깥 모듈 칸 수. 넘으면 첫 칸 뒤는 접고 「모듈」 칸(연결 화면)으로 간다.
const PHONE_MODS: usize = 2;
/// 768~1199 위 막대에 두는 모듈 칸 수. 위 막대가 쪽 폭(760)이라 기본 칸 다섯과 함께 한 줄에 드는 수다(칸이 폰보다
/// 많으면 칸 안 여백을 줄인다). 넘는 칸(`.tfold`)은 접고 위 막대의 「연결」로 간다. 1200 부터는 위 막대를 넓혀 모두 보인다(parts.css).
const TOP_MODS: usize = 3;

/// 탭. 폰은 아래 막대, 768 부터는 위 막대 안. 아직 없는 화면은 누르지 못하게 「준비 중」으로 둔다.
/// 켜진 바깥 모듈은 기본 탭 뒤에 그 이름으로 칸이 생긴다(끄면 사라진다). 연결 전이면 그림이 경고로 바뀐다.
/// `wide` 는 1200 위 세 칸에서 켜 보이는 탭이다(`Doc::tab_wide`). `current` 와 다르면 그 칸에 `.wh`, 지금 칸에 `.nwh` 를 단다.
pub fn tabs(current: Option<Tab>, wide: Option<Tab>, mods: &[ModTab]) -> Html {
    let split = wide.is_some() && wide != current;
    let item = |tab: Tab, href: Option<&str>, ic: Icon, label: &str| {
        let here = current == Some(tab);
        let wh = split && wide == Some(tab);
        html! {
            @if let Some(h) = href {
                a.tab.wh[wh].nwh[split && here] href=(h) data-role=(role::TAB) aria-current=[here.then_some("page")] { (icon(ic, Size::Menu)) span { (label) } }
            } @else {
                span.tab.soon data-role=(role::TAB) aria-disabled="true" { (icon(ic, Size::Menu)) span { (label) small { (words::SOON) } } }
            }
        }
    };
    let fold = mods.len() > PHONE_MODS;
    // 지금 연 모듈이 폰에서 접혔으면 「모듈」 칸이 열린 칸이다
    let folded_here = fold && mods.iter().skip(1).any(|m| current == Some(Tab::Module(m.name)));
    html! {
        nav.tabs.many[fold] data-role=(role::TABS) aria-label=(words::MAIN_NAV) {
            (item(Tab::Now, Some("/now"), Icon::Now, words::TAB_NOW))
            (item(Tab::Events, Some(crate::events::PATH), Icon::Event, words::TAB_EVENTS))
            (item(Tab::Notes, Some(crate::note_list::PATH), Icon::Note, words::TAB_NOTES))
            (item(Tab::Stars, Some(crate::views::stars::PATH), Icon::Stars, words::TAB_STARS))
            (item(Tab::Bots, Some(crate::views::bots::PATH), Icon::Bots, words::TAB_BOTS))
            @for (i, m) in mods.iter().enumerate() {
                @let here = current == Some(Tab::Module(m.name));
                a.tab.wn[m.warn].fold[fold && i > 0].tfold[i >= TOP_MODS] href=(m.href) data-role=(role::TAB) data-module=(m.name) aria-current=[here.then_some("page")] {
                    (icon(if m.warn { Icon::Warn } else { m.icon }, Size::Menu))
                    span { (m.title) @if m.warn { span.vh { ", " (words::LINK_WAITING) } } }
                }
            }
            @if fold {
                a.tab.more href=(crate::outer::PATH) data-role=(role::TAB) aria-current=[(current == Some(Tab::Links) || folded_here).then_some("page")] {
                    (icon(Icon::Layers, Size::Menu)) span { (words::MENU_MORE) }
                }
            }
        }
    }
}

/// 페이지 껍데기. 머리, 아이콘 묶음, 위 막대, 본문, 탭.
/// 다시 읽는(폴링) 페이지에서 본문이 아니라 아래 칸(dock)에 두는 것. 치는 중에 다시 그려져 지워지지 않게.
fn docked(d: &Doc, b: &Block) -> bool {
    d.poll.is_some() && matches!(b, Block::Seat(SeatBox::Approve { .. }))
}

/// 쪽 모양: wide(항목 여백 칸), tri(넓은 화면 세 칸), cards(카드 여러 줄). 넓은 화면에서만 뜻이 있다
fn body_class(d: &Doc) -> Option<String> {
    let on: Vec<&str> = [
        (d.wide, "wide"),
        (d.tri.is_some(), "tri"),
        (d.tri.as_ref().is_some_and(|t| t.wide_edit), "triedit"),
        (d.tri.as_ref().is_some_and(|t| t.pair.is_some()), "pair"),
        (d.tri.as_ref().is_some_and(|t| t.pair == Some(Pair::List)), "pairl"),
        (d.cards, "cards"),
        (d.stars.is_some(), "stars"),
        (d.blocks.iter().any(|b| matches!(b, Block::Cal(_))), "calp"),
        (!d.band.is_empty(), "banded"),
    ]
    .into_iter()
    .filter(|(on, _)| *on)
    .map(|(_, c)| c)
    .collect();
    (!on.is_empty()).then(|| on.join(" "))
}

/// 세 칸의 쪽: 항목 화면(`item`, 곁을 싣는다), 지금 화면(`now`), 두 칸 목록 화면(`list`, 오른쪽에 고른 것을 연다).
fn tri_kind(d: &Doc) -> Option<&'static str> {
    d.tri.as_ref().map(|t| match (t.hosts(), t.pair.is_some()) {
        (true, _) => "item",
        (false, true) => "list",
        (false, false) => "now",
    })
}

/// 별자리 화면의 배치: 지도(`map`)는 본문에 지도가, 별 판(`board`)은 곁 지도 칸이 있다.
fn stars_kind(d: &Doc) -> Option<&'static str> {
    d.stars.as_ref().map(|s| if s.side.is_some() { "board" } else { "map" })
}

/// 가운데 칸 머리. 1200 이상에서만 보인다. 항목 화면이면 왼쪽 칸 화면(지금, 노트는 그 목록)으로 돌아가는 닫기를 둔다.
fn detail_head(t: &Tri) -> Html {
    html! {
        div.dhd {
            p.dl { (t.label) }
            @if let Some(c) = &t.close {
                a.b href=(c.href) data-role=(role::DETAIL_CLOSE) { (icon(c.icon, Size::Row)) span { (c.label) } }
            }
        }
    }
}

/// 본문 블록들. 넓은 화면 세 칸이면 칸마다 묶는다. 폰에서 읽는 순서는 그대로 두고, 칸 자리는 parts.css 가 1200 이상에서 정한다.
/// 지금 화면: 지난 것, 지금, 오늘 흐름, [기다림과 봇], 오늘 안에, 앞으로, [가운데]. 1199 이하는 가운데를 감춘다.
/// 항목·제안 화면: [가운데 = 이 화면 본문], [지금 선], [기다림과 봇]. 1199 이하는 곁 둘을 감춘다.
fn content(d: &Doc) -> Html {
    let shown: Vec<&Block> = d.blocks.iter().filter(|b| !docked(d, b)).collect();
    // 별 판: 넓은 화면의 왼쪽 지도는 그 칸이 보일 때 읽는다(그 폭 밖에서는 감춰져 읽지 않는다)
    if let Some(side) = d.stars.as_ref().and_then(|s| s.side.as_deref()) {
        return html! {
            div.mapcol data-col="map" hx-get=(side) hx-trigger="revealed" hx-swap="innerHTML" {}
            @for b in &shown { (block(b, &d.you)) }
        };
    }
    let Some(t) = &d.tri else {
        return html! { @for b in &shown { (block(b, &d.you)) } };
    };
    if t.hosts() {
        return html! {
            div.detail data-col="detail" {
                (detail_head(t))
                @for b in &shown { (block(b, &d.you)) }
            }
            div.line data-col="line" { @for b in t.line.iter().filter(|b| !now::side(b)) { (block(b, &d.you)) } }
            // 두 칸은 오른쪽 칸(기다림과 봇)이 없다
            @if t.pair.is_none() {
                div.side data-col="side" { @for b in t.line.iter().filter(|b| now::side(b)) { (block(b, &d.you)) } }
            }
        };
    }
    let first = shown.iter().position(|b| now::side(b));
    html! {
        @for (i, b) in shown.iter().enumerate() {
            @if Some(i) == first {
                div.side data-col="side" { @for s in shown.iter().filter(|b| now::side(b)) { (block(s, &d.you)) } }
            }
            @if !now::side(b) { (block(b, &d.you)) }
        }
        div.detail data-col="detail" {
            (detail_head(t))
            @if t.detail.is_empty() { p.dempty data-role=(role::DETAIL_EMPTY) { (words::DETAIL_EMPTY) } }
            @for b in &t.detail { (block(b, &d.you)) }
        }
    }
}

pub fn page(web: &Web, d: &Doc) -> Html {
    let poll = d.poll.zip(d.path.as_deref());
    html! {
        (DOCTYPE)
        html lang=(words::LANG) {
            head {
                meta charset="utf-8";
                meta name="viewport" content="width=device-width,initial-scale=1,viewport-fit=cover";
                meta name="color-scheme" content="light dark";
                meta name="htmx-config" content=(HTMX_CONFIG);
                title { (d.title) " | " (words::APP) }
                // 홈 화면 앱. 이름과 아이콘이 옛 화면 앱과 다르다(`app`)
                link rel="manifest" href=(crate::app::MANIFEST);
                link rel="icon" type="image/png" href=(assets::url("icons/icon-32.png"));
                link rel="apple-touch-icon" href=(assets::url("icons/apple-touch-icon.png"));
                meta name="application-name" content=(words::APP_HOME);
                meta name="apple-mobile-web-app-title" content=(words::APP_HOME);
                meta name="mobile-web-app-capable" content="yes";
                meta name="apple-mobile-web-app-capable" content="yes";
                meta name="theme-color" media="(prefers-color-scheme: light)" content=(crate::app::THEME_LIGHT);
                meta name="theme-color" media="(prefers-color-scheme: dark)" content=(crate::app::THEME_DARK);
                // API 에 닿지 않은 화면은 스크립트 없이도 조금 뒤 다시 열어 본다
                @if let Some(secs) = d.retry() { meta http-equiv="refresh" content=(secs); }
                link rel="stylesheet" href=(assets::url("tokens.css"));
                link rel="stylesheet" href=(assets::url("parts.css"));
                @if let Some(p) = &d.path {
                    link rel="alternate" type="text/markdown" href={ (p) ".md" };
                    link rel="alternate" type="application/json" href={ (p) ".json" };
                }
                script src=(assets::url("htmx.min.js")) defer {}
                // defer 가 아니다: 문서 사이 전환의 pagereveal 은 첫 그림 전에 오니 그 앞에 듣고 있어야 한다. 나머지는 DOMContentLoaded 에 시작한다
                script src=(assets::url("web.js")) {}
                @if d.used_actions().iter().any(|a| matches!(a.name, "file_add" | "item_file")) {
                    script src=(assets::url("up.js")) defer {}
                }
            }
            body class=[body_class(d)] {
                (sprite())
                a.skip href="#main" { (words::SKIP) }
                header.top {
                    a.mark href="/now" { (words::APP) }
                    // 회계 칸(안쪽 모듈)은 주인 쪽에만, 바깥 모듈 칸 앞에 둔다
                    (tabs(d.tab, d.tab_wide, &crate::views::ledger::menu(web, &d.you, d.mods.as_deref().unwrap_or_default())))
                    a.lk.cn href=(crate::outer::PATH) data-role=(role::LINKS) aria-current=[(d.tab == Some(Tab::Links)).then_some("page")] {
                        (icon(Icon::Link, Size::Row)) span { (words::LINKS_TITLE) }
                    }
                    @if web.cfg.old_url.is_some() {
                        a.lk.old href=(crate::views::old::PATH) data-role=(role::OLD) aria-current=[(d.tab == Some(Tab::Old)).then_some("page")] {
                            (icon(Icon::Open, Size::Row)) span { (words::OLD_SCREEN) }
                        }
                    }
                }
                @if let Some((secs, path)) = poll {
                    // 다시 읽기가 실패하면(API 가 꺼짐, 기기 문제) 받은 거절 페이지로 덮지 않고 지금 내용을 둔다. 알림 줄은 web.js
                    main id="main" data-role=(role::PAGE) data-path=(path) data-tri=[tri_kind(d)] hx-get=(path) hx-trigger={ "every " (secs) "s" }
                        hx-select="#main" hx-swap="outerMorph" hx-status:4xx="swap:none" hx-status:5xx="swap:none" data-stars=[stars_kind(d)] {
                        (content(d))
                    }
                } @else {
                    main id="main" data-role=(role::PAGE) data-path=[d.path.as_deref()] data-tri=[tri_kind(d)] data-stars=[stars_kind(d)] {
                        (content(d))
                    }
                }
                div.dock {
                    // 숫자 넣는 칸은 다시 읽기(폴링)가 지우지 않게 본문 밖에 둔다
                    @for b in d.blocks.iter().filter(|b| docked(d, b)) { (block(b, &d.you)) }
                    @if d.path.is_some() { (offline()) }
                    @if let Some(t) = &d.toast { (toast(t, &d.you)) }
                    // 장애 띠는 늘 보이는 아래 칸에, 다시 읽기(htmx)가 바꾸는 본문 밖에 둔다. 띠 줄은 쪽을 새로 열 때 읽는다
                    @if let Some(first) = d.band.first() {
                        (band(&d.band, crate::band::href(web.cfg.old_url.as_deref(), first).as_deref()))
                    }
                    (capture_bar(d, web.seats.on()))
                }
            }
        }
    }
}

// --- 공용 부품: 요약 한 줄, 금액, 접는 묶음, 펼치는 줄, 고르기 칸, 옛 화면 링크 줄 (회계가 처음 씀, 2026-12-28) ---

/// 금액 칸(공용 부품). 색만으로 알리지 않고 부호(+, -)를 함께 쓴다. 숫자는 같은 폭이다.
pub fn amount(x: i128) -> Html {
    html! { span class={ "amt " (crate::ledger::amount_class(x)) } { (crate::ledger::signed(x)) } }
}

/// 요약 한 줄(공용 부품). 칸마다 작은 이름과 값이고 끝에 단추 하나(있으면). 폰에서는 칸이 줄을 바꿔 쌓인다.
pub fn sum_line(cells: &[(&str, String)], act: Option<Html>) -> Html {
    html! {
        div.sum data-role=(role::SUM) {
            @if !cells.is_empty() {
                dl { @for (k, v) in cells { div { dt { (k) } dd { (v) } } } }
            }
            @if let Some(a) = act { div.acts { (a) } }
        }
    }
}

/// 접는 묶음(공용 부품). 머리 줄은 이름, 수, 합계(있으면)이고 누르면 펼친다. 선은 바깥(묶음)이 안쪽(줄)보다 진하다.
pub fn bunch(code: &str, title: &str, count: &str, total: Option<i128>, open: bool, body: Html) -> Html {
    html! {
        details.grp data-role=(role::BUNCH) data-code=(code) open[open] {
            summary {
                span.gt { (title) }
                span.gn { (count) }
                @if let Some(t) = total { (amount(t)) }
                (icon(Icon::Chev, Size::Small))
            }
            div.gb { (body) }
        }
    }
}

/// 누르면 그 아래에 양식이 펼쳐지는 줄(공용 부품, 아래 패널은 줄 아래 펼침). 머리는 날짜 | 제목과 둘째 줄 | 금액 | 화살표이고 줄 전체를 누른다.
#[allow(clippy::too_many_arguments)]
pub fn fold_row(id: &str, code: &str, date: &str, title: &str, meta: &[String], amt: i128, body: Html) -> Html {
    fold(id, code, Some(date), title, meta, Some(amount(amt)), body)
}

/// 금액 없는 펼치는 줄(공용 부품, 기억이 처음 씀). 머리는 제목과 둘째 줄 | 화살표다. 앞 칸(날짜)이 없으면 제목이 왼쪽 끝에 붙는다.
pub fn fold_line(id: &str, code: &str, title: &str, meta: &[String], body: Html) -> Html {
    fold(id, code, None, title, meta, None, body)
}

fn fold(id: &str, code: &str, date: Option<&str>, title: &str, meta: &[String], tail: Option<Html>, body: Html) -> Html {
    html! {
        details.frow.bare[date.is_none()] data-role=(role::FOLD_ROW) data-id=(id) data-code=(code) {
            summary {
                @if let Some(d) = date { span.tm { (d) } }
                span.tx {
                    span.t { (title) }
                    @if !meta.is_empty() {
                        span.m {
                            @for (i, m) in meta.iter().enumerate() {
                                @if i > 0 { span.sep aria-hidden="true" { " | " } }
                                span { (m) }
                            }
                        }
                    }
                }
                @if let Some(t) = tail { (t) }
                (icon(Icon::Chev, Size::Small))
            }
            div.fb { (body) }
        }
    }
}

/// 고르기 칸(공용 부품). 입력 칸과 같은 `.fld .in` 테두리와 높이에 선 아이콘 화살표. 묶음 이름이 비면 묶지 않는다.
/// 빈 값 이름(`none`)이 비면 빈 값을 고를 수 없다(늘 값이 있는 칸, 원고가 처음 씀).
pub fn choice(label: &str, name: &str, none: &str, groups: &[crate::ledger::Choice], on: &str, required: bool) -> Html {
    html! {
        label.fld {
            span.lb { (label) }
            span.in.sel {
                select name=(name) required[required] {
                    @if !none.is_empty() { option value="" selected[on.is_empty()] { (none) } }
                    @for g in groups {
                        @if g.label.is_empty() {
                            @for (v, t) in &g.opts { option value=(v) selected[on == v.as_str()] { (t) } }
                        } @else {
                            optgroup label=(g.label) {
                                @for (v, t) in &g.opts { option value=(v) selected[on == v.as_str()] { (t) } }
                            }
                        }
                    }
                }
                (icon(Icon::Chev, Size::Small))
            }
        }
    }
}

/// 켜고 끄는 칸 하나(공용 부품, 고르기 목록의 `.pk` 와 같은 모양). 누르는 칸은 줄 전체(44 이상)다.
pub fn check_box(name: &str, label: &str, on: bool) -> Html {
    html! {
        label.pk.one {
            input type="checkbox" name=(name) value="1" checked[on];
            span.box aria-hidden="true" { (icon(Icon::Accept, Size::Small)) }
            span.t { (label) }
        }
    }
}

/// 옛 화면 링크 줄(공용 부품). 새 화면에 아직 없는 화면을 옛 화면의 그 화면으로 잇는다(같은 창).
pub fn old_links(label: &str, links: &[(&'static str, String)]) -> Html {
    html! {
        @if !links.is_empty() {
            nav.chips.links.oldl data-role=(role::OLD_LINKS) aria-label=(label) {
                span.lb { (label) }
                @for (t, h) in links { a.c href=(h) { (icon(Icon::Open, Size::Small)) span { (t) } } }
            }
        }
    }
}

/// 동작 단추 하나를 양식의 한 단추로(같은 양식의 여러 단추가 저마다 주소로 간다, `formaction`). `alone` 은 칸 검사를 건너뛴다.
fn form_button(a: &Act, label: &str, ic: Icon, alone: bool) -> Html {
    html! {
        button.b.p[a.primary] type="submit" formaction=(a.path) formnovalidate[alone] data-role=(role::ACTION) data-action=(a.action.name) {
            (icon(ic, Size::Row)) span { (label) }
        }
    }
}

/// 이름과 값 줄(공용 부품). 거래 내용처럼 짧은 칸 몇 개를 줄마다 하나씩 보인다. 값에 링크가 있으면 링크다.
pub fn facts(rows: &[(&str, String, Option<String>)]) -> Html {
    html! {
        @if !rows.is_empty() {
            dl.facts data-role=(role::FACTS) {
                @for (k, v, h) in rows {
                    div { dt { (k) } dd { @if let Some(h) = h { a.tl href=(h) { (v) } } @else { (v) } } }
                }
            }
        }
    }
}

/// 누르면 다른 화면으로 가는 줄(공용 부품). 줄 전체가 링크이고 오른쪽 끝에 화살표만 있다. 마우스를 올리면 줄 전체가 밝아진다.
pub fn link_row(href: &str, body: Html) -> Html {
    html! { a.lrow href=(href) { span.lt { (body) } (icon(Icon::Chev, Size::Small)) } }
}

/// 누르는 줄 묶음(공용 부품, 화면 아래 「회고 쓰기」, 「인박스」 같은 다른 화면으로 가는 줄).
pub fn link_rows(l: &crate::doc::LinkRows) -> Html {
    html! {
        section.sec data-role=(l.role) aria-label=(l.label) {
            div.plines {
                @for (t, u) in &l.rows {
                    div.pline.run { (link_row(u, html! { span { (t) } })) }
                }
            }
        }
    }
}

// --- 공용 부품: 앞뒤로 넘기는 줄, 돈이 오간 줄, 두 값 막대 그림, 비중 막대, 표 (회계 셋째 묶음이 처음 씀, 2026-12-28) ---

/// 앞뒤로 넘기는 줄(공용 부품, 달이나 해). 가운데가 지금 보는 것(구역 제목)이고 양쪽은 화살표 단추(44)다. 칸은 (이름, 주소).
pub fn stepper(title: &str, prev: &(String, String), next: &(String, String)) -> Html {
    html! {
        div.step data-role=(role::STEP) {
            a.b.ico.prev href=(prev.1) rel="prev" aria-label=(prev.0) { (icon(Icon::Chev, Size::Row)) }
            h2 { (title) }
            a.b.ico href=(next.1) rel="next" aria-label=(next.0) { (icon(Icon::Chev, Size::Row)) }
        }
    }
}

/// 손이 덜 가는 예외 상태 배지(공용 부품, 임시 저장이나 취소처럼). 손이 가야 하는 것은 [`warn_badge`] 다.
pub fn note_badge(text: &str) -> Html {
    html! { span.st data-state="note" { (text) } }
}

/// 돈이 오간 한 줄(공용 부품). 줄 전체가 그 거래 링크이고 앞 칸(날짜, 있으면), 이름과 둘째 줄(분류와 통장, 예외 배지), 금액,
/// 화살표 차례다. 금액은 부호를 함께 쓰고 이체(부호 없는 금액)는 흐리게, 취소한 거래는 금액에 줄을 긋는다.
pub fn money_row(r: &crate::ledger::ListRow) -> Html {
    html! {
        a.lrow.mrow href=(r.href) data-role=(role::LEDGER_ROW) data-id=(r.id) data-transfer=[r.transfer.then_some("1")] data-void=[r.void.then_some("1")] {
            @if let Some(d) = &r.date { span.tm { (d) } }
            span.tx {
                span.t { (r.title) }
                @if !r.meta.is_empty() || !r.flags.is_empty() {
                    span.m {
                        @for (i, m) in r.meta.iter().enumerate() {
                            @if i > 0 { span.sep aria-hidden="true" { " | " } }
                            span { (m) }
                        }
                        @for (t, warn) in &r.flags { @if *warn { (warn_badge(t)) } @else { (note_badge(t)) } }
                    }
                }
            }
            @if r.transfer { span.amt.zero { (crate::ledger::won(r.amount)) } } @else { (amount(r.amount)) }
            (icon(Icon::Chev, Size::Small))
        }
    }
}

/// 막대 그림 위끝: 가장 큰 값을 1, 2, 4, 5, 10 x 10^k 로 올린다.
fn nice_top(top: i128) -> i128 {
    let mut p = 10;
    while p * 10 <= top {
        p *= 10;
    }
    [1, 2, 4, 5, 10].into_iter().map(|k| k * p).find(|v| *v >= top).unwrap_or(top)
}

/// 눈금 글자. 만 단위로 떨어지면 `250만` 처럼 줄인다.
fn tick(v: i128) -> String {
    let man = v >= 10_000 && v % 10_000 == 0;
    words::lg_tick(&crate::ledger::won(if man { v / 10_000 } else { v }), man)
}

/// 두 값 묶음 막대 그림(공용 부품). 칸마다 (아래 이름, 풀이 이름, 앞 값, 뒤 값)이고 앞은 진하게, 뒤는 흐리게 그린다. 그림은 견주는
/// 데만 쓰고 값은 그림 아래 표에 그대로 둔다. 화면 정책이 인라인 style 을 막아 길이는 SVG 속성으로 넣는다. 값이 없으면 그리지 않는다.
pub fn pair_bars(label: &str, names: (&str, &str), slots: &[(String, String, i128, i128)]) -> Html {
    let top = slots.iter().map(|x| x.2.max(x.3)).max().unwrap_or(0);
    if top <= 0 {
        return html! {};
    }
    let top = nice_top(top);
    let width = slots.len() * 20;
    html! {
        figure.bars data-role=(role::BARS) {
            figcaption { span.k.ka {} span { (names.0) } span.k.kb {} span { (names.1) } }
            div.plot {
                div.ly aria-hidden="true" { span { (tick(top)) } span { (tick(top / 2)) } span { "0" } }
                svg viewBox=(format!("0 0 {width} 100")) preserveAspectRatio="none" role="img" aria-label=(label) {
                    path.grid d=(format!("M0 0H{width}M0 50H{width}")) {}
                    @for (i, (_, name, a, b)) in slots.iter().enumerate() {
                        @for (cls, what, v, dx) in [("ba", names.0, *a, 2.5), ("bb", names.1, *b, 10.5)] {
                            @if v > 0 {
                                @let h = (v * 100 / top).clamp(1, 100);
                                rect class=(cls) x=(format!("{}", i as f64 * 20.0 + dx)) y=(100 - h) width="7" height=(h) {
                                    title { (name) " " (what) " " (crate::ledger::won(v)) }
                                }
                            }
                        }
                    }
                    path.base d=(format!("M0 100H{width}")) {}
                }
                ol.lx aria-hidden="true" { @for (x, ..) in slots { li { (x) } } }
            }
        }
    }
}

/// 비중 막대(공용 부품). `v` 를 `top` 에 견준 길이이고 칸 폭을 다 쓴다. 값 글은 옆 칸에 따로 둔다.
pub fn gauge(v: i128, top: i128) -> Html {
    let w = if top > 0 { (v.max(0) * 100 / top).clamp(0, 100) } else { 0 };
    html! {
        svg.gauge data-role=(role::GAUGE) viewBox="0 0 100 4" preserveAspectRatio="none" aria-hidden="true" focusable="false" {
            rect.track width="100" height="4" {}
            @if w > 0 { rect.fill width=(w) height="4" {} }
        }
    }
}

// --- 회계 화면(받은 내역, 마감) ---

fn usable<'a>(a: Option<&'a Act>, you: &You) -> Option<&'a Act> {
    a.filter(|a| you.can_write() && you.can(a.action))
}

fn name_of<'a>(groups: &'a [crate::ledger::Choice], code: &str) -> Option<&'a str> {
    groups.iter().flat_map(|g| &g.opts).find(|(v, _)| v == code).map(|(_, t)| t.as_str())
}

/// 받은 줄 하나의 펼친 칸: 같은 금액 거래 안내, 분류와 개인/사업 고르기, 다음에도 같은 분류, 확정, 같은 거래, 제외.
fn in_row_form(r: &crate::ledger::InRow, i: &crate::ledger::Inbox, you: &You) -> Html {
    let accept = usable(r.accept.as_ref(), you);
    let same = usable(r.same_act.as_ref(), you);
    let skip = usable(r.skip.as_ref(), you);
    let first = accept.or(same).or(skip);
    let ents = [crate::ledger::Choice { label: "", opts: i.ents.clone() }];
    html! {
        @if let Some((_, href)) = &r.same {
            // 「장부에 같은 금액」 묶음은 머리 풀이가 같은 말을 하므로 줄마다 다시 쓰지 않는다
            @if r.wait != "same" { p.hint { (icon(Icon::Warn, Size::Small)) span { (words::LG_SAME_HINT) } } }
            @if let Some(h) = href {
                div.acts { a.b href=(h) { (icon(Icon::Open, Size::Row)) span { (words::LG_SAME_OPEN) } } }
            }
        }
        @if let Some(f) = first {
            form.edit.lform method="post" action=(f.path) {
                @for a in [accept, same, skip].into_iter().flatten() { (hidden(a)) }
                @if accept.is_some() {
                    div.two {
                        (choice(words::LG_F_CATEGORY, "category", words::LG_PICK, &i.cats, &r.account, true))
                        (choice(words::LG_F_ENTITY, "entity", words::LG_PICK_NONE, &ents, &r.entity, false))
                    }
                    (check_box("save", words::LG_SAVE, r.save))
                    (field(words::LG_PATTERN, "pattern", &r.pattern, 100, None, false))
                }
                div.acts {
                    @if let Some(a) = same { (form_button(a, words::LG_ACT_SAME, Icon::Link, true)) }
                    @if let Some(a) = accept {
                        (form_button(a, if same.is_some() { words::LG_ACCEPT_ALONE } else { words::LG_ACT_ACCEPT }, Icon::Accept, false))
                    }
                    @if let Some(a) = skip { (form_button(a, words::LG_ACT_SKIP, Icon::Reject, true)) }
                }
            }
        } @else {
            // 보기만: 미리 고른 분류만 보인다
            p.m {
                span { (words::LG_F_CATEGORY) " " (name_of(&i.cats, &r.account).unwrap_or(words::LG_NONE)) }
                @if let Some(e) = i.ents.iter().find(|(v, _)| *v == r.entity) {
                    span.sep aria-hidden="true" { " | " } span { (words::LG_F_ENTITY) " " (e.1) }
                }
            }
        }
    }
}

fn bunches(list: &[crate::ledger::Bunch], i: &crate::ledger::Inbox, you: &You) -> Html {
    html! {
        @for b in list {
            (bunch(&b.code, &b.title, &words::lg_count(b.rows.len()), Some(b.total), b.open, html! {
                @if let Some(h) = &b.hint { p.hint { (h) } }
                div.frows {
                    @for r in &b.rows {
                        (fold_row(&r.key, if r.wait.is_empty() { "auto" } else { &r.wait }, &r.date, &r.title, &r.meta, r.amount, in_row_form(r, i, you)))
                    }
                }
            }))
        }
    }
}

/// 이름 하나를 계정 하나에 잇는 줄(결제수단 연결, 분류 짝짓기). 칸은 고르기 하나와 연결 단추다.
#[allow(clippy::too_many_arguments)]
fn pick_line(code: &str, title: &str, sub: &str, act: Option<&Act>, label: &str, groups: &[crate::ledger::Choice], you: &You) -> Html {
    let act = usable(act, you);
    html! {
        div.pline data-role=(role::PICK_LINE) data-code=(code) {
            p.lw { b { (title) } small { (sub) } }
            @if let Some(a) = act {
                form.edit.lform method="post" action=(a.path) {
                    (hidden(a))
                    div.bar {
                        (choice(label, "account", words::LG_PICK, groups, "", true))
                        button.b.p type="submit" data-role=(role::ACTION) data-action=(a.action.name) {
                            (icon(Icon::Link, Size::Row)) span { (a.action.label) }
                        }
                    }
                }
            }
        }
    }
}

fn ledger_sec(code: &str, title: &str, note: Option<&str>, body: Html) -> Html {
    let head = format!("h-{code}");
    html! {
        section.sec data-role=(role::SECTION) data-section=(code) aria-labelledby=(head) {
            h2 id=(head) { (title) @if let Some(n) = note { small { (n) } } }
            (body)
        }
    }
}

fn inbox_view(i: &crate::ledger::Inbox, you: &You) -> Html {
    let auto = usable(i.auto.as_ref(), you);
    let empty = i.links.is_empty() && i.maps.is_empty() && i.check.is_empty() && i.sorted.is_empty() && i.runs.is_empty();
    html! {
        @if !i.sum.is_empty() {
            section.sec.lsum aria-label=(words::LG_INBOX) {
                (sum_line(&i.sum, auto.map(|a| html! {
                    form.act method="post" action=(a.path) {
                        (hidden(a))
                        button.b.p type="submit" data-role=(role::ACTION) data-action=(a.action.name) {
                            (icon(Icon::Accept, Size::Row)) span { (words::lg_auto_button(i.auto_n)) }
                        }
                    }
                })))
                p.hint { (words::LG_AUTO_NOTE) }
            }
        }
        @if !i.links.is_empty() {
            (ledger_sec(role::SEC_LEDGER_LINKS, words::LG_LINKS, Some(words::LG_LINKS_NOTE), html! {
                div.plines {
                    @for l in &i.links {
                        (pick_line(&l.label, &l.label, &words::lg_count(l.count), l.act.as_ref(), words::LG_F_MONEY, &i.money, you))
                    }
                }
            }))
        }
        @if !i.maps.is_empty() {
            (ledger_sec(role::SEC_LEDGER_MAPS, words::LG_MAPS, Some(words::LG_MAPS_NOTE), html! {
                div.plines {
                    @for m in &i.maps {
                        @let sub = format!("{} {}", words::lg_side(&m.side), words::lg_count(m.count));
                        (pick_line(&format!("{}-{}", m.side, m.label), &m.label, &sub, m.act.as_ref(), words::LG_F_CATEGORY, &i.cats, you))
                    }
                }
            }))
        }
        @if !i.check.is_empty() {
            (ledger_sec(role::SEC_LEDGER_CHECK, words::LG_CHECK, None, bunches(&i.check, i, you)))
        }
        @if !i.sorted.is_empty() {
            (ledger_sec(role::SEC_LEDGER_SORTED, words::LG_SORTED, None, bunches(&i.sorted, i, you)))
        }
        @if !i.runs.is_empty() {
            (ledger_sec(role::SEC_LEDGER_RUNS, words::LG_RUNS, Some(words::LG_RUNS_NOTE), html! {
                div.plines {
                    @for r in &i.runs {
                        div.pline.run data-role=(role::PICK_LINE) data-code=(r.id) {
                            p.lw {
                                b { (words::lg_run(r.n)) }
                                small { (r.at) }
                                @if r.locked { small { (words::LG_RUN_LOCKED) } }
                            }
                            (amount(r.total))
                            @if let Some(a) = usable(r.undo.as_ref(), you) {
                                div.acts {
                                    form.act method="post" action=(a.path) {
                                        (hidden(a))
                                        button.b type="submit" data-role=(role::ACTION) data-action=(a.action.name) {
                                            (icon(Icon::Revert, Size::Row)) span { (a.action.label) }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }))
        }
        @if empty { section.sec { p.empty data-role=(role::MORE) { (words::LG_INBOX_EMPTY) } } }
    }
}

/// 점검 한 줄. `note` 는 막지 않는 알아 둘 것이라 경고도 끝남 표시도 아닌 시계 아이콘이다.
fn check_line(c: &crate::ledger::Check, note: bool) -> Html {
    let ic = match (note, c.bad) {
        (true, _) => Icon::Later,
        (false, true) => Icon::Warn,
        (false, false) => Icon::Accept,
    };
    html! {
        li.ckl.bad[c.bad && !note] data-role=(role::LEDGER_CHECK) data-code=(c.code) data-count=(c.count) {
            p.ckh {
                (icon(ic, Size::Row))
                span.t { (c.title) }
                // 배지는 마감을 막는 것에만 단다. 알아 둘 것은 수만 글로, 막지 않는 줄(없음, 일치)은 아무것도 달지 않는다
                @if c.bad && !note { span.st { (c.state) } } @else if note { span.n { (c.state) } }
            }
            @if let Some(h) = c.hint { p.hint { (h) } }
            @if !c.lines.is_empty() {
                ul.cls {
                    @for (t, h) in &c.lines {
                        li { @if let Some(h) = h { (link_row(h, html! { (t) })) } @else { span { (t) } } }
                    }
                }
            }
            @if c.more > 0 { p.more { (words::more(c.more)) } }
            @if let Some((t, h)) = &c.fix { div.acts { a.b href=(h) { (icon(Icon::Open, Size::Row)) span { (t) } } } }
        }
    }
}

fn close_view(c: &crate::ledger::Close, you: &You) -> Html {
    let act = usable(c.act.as_ref(), you);
    html! {
        section.sec.lsum aria-labelledby="h-ledger-month" {
            h2 id="h-ledger-month" { (c.label) small { (if c.locked { words::LG_MONTH_LOCKED } else { words::LG_MONTH_OPEN }) } }
            // 회계 검사는 어긋났을 때만 보인다. 요약 수는 아래 막는 것과 알아 둘 것이 이미 보여서 그리지 않는다(.json, .md 에는 있다)
            @if c.integrity == Some(false) {
                p.hint.lint data-role=(role::LEDGER_INTEGRITY) data-ok="false" {
                    (icon(Icon::Warn, Size::Small)) span { (words::LG_INTEGRITY_BAD) }
                }
            }
        }
        (ledger_sec(role::SEC_LEDGER_BLOCKS, words::LG_BLOCKS, None, html! {
            ul.cks { @for ch in &c.checks { (check_line(ch, false)) } }
        }))
        @if !c.notes.is_empty() {
            (ledger_sec(role::SEC_LEDGER_NOTES, words::LG_NOTES, None, html! {
                ul.cks { @for ch in &c.notes { (check_line(ch, true)) } }
            }))
        }
        section.sec.llock data-role=(role::LEDGER_LOCK) data-month=(c.month) data-locked=(c.locked) {
            @if c.locked {
                p { (words::lg_locked_note(&c.label)) }
                @if let Some(a) = act {
                    form.edit method="post" action=(a.path) {
                        (hidden(a))
                        (field(words::LG_REASON, "reason", "", 200, Some(words::LG_REASON_HINT), true))
                        div.acts {
                            button.b type="submit" data-role=(role::ACTION) data-action=(a.action.name) {
                                (icon(Icon::Revert, Size::Row)) span { (a.action.label) }
                            }
                        }
                    }
                }
            } @else {
                @if let Some(w) = c.why { p.hint { (icon(Icon::Warn, Size::Small)) span { (w) } } }
                @if let Some(a) = act {
                    div.acts {
                        form.act method="post" action=(a.path) {
                            (hidden(a))
                            button.b.p type="submit" data-role=(role::ACTION) data-action=(a.action.name) {
                                (icon(Icon::Flag, Size::Row)) span { (words::lg_lock_button(&c.label)) }
                            }
                        }
                    }
                } @else if you.can_write() {
                    div.acts {
                        button.b.p type="button" disabled data-role=(role::ACTION) data-action="ledger_lock" {
                            (icon(Icon::Flag, Size::Row)) span { (words::lg_lock_button(&c.label)) }
                        }
                    }
                }
            }
        }
        (ledger_sec(role::SEC_LEDGER_MONTHS, words::LG_MONTHS, None, html! {
            (chip_links(&c.months, role::LEDGER_MONTHS))
            @if !c.older.is_empty() {
                (bunch("older", words::LG_MONTHS_OLDER, &words::lg_months(c.older.len()), None, c.older.iter().any(|m| m.here),
                    chip_links(&c.older, role::LEDGER_MONTHS)))
            }
        }))
    }
}

// --- 회계 둘째 묶음(검토, 거래 하나, 잔액) ---

fn ledger_icon(name: &str) -> Icon {
    match name {
        "ledger_discard" | "ledger_rule_drop" | "ledger_receipt_drop" => Icon::Trash,
        "ledger_unverified" | "ledger_void" => Icon::Reject,
        "ledger_reclass" | "ledger_redo" => Icon::Edit,
        "ledger_receipt" => Icon::Receipt,
        "ledger_review" => Icon::Accept,
        _ => Icon::Accept,
    }
}

/// 동작 하나를 단추 하나짜리 양식으로(칸은 숨은 칸). 검토 필요로 표시와 확인 못 함은 같은 동작의 다른 값이라 아이콘을 글로 가른다.
fn one_button(a: &Act, label: &str) -> Html {
    let ic = match (a.action.name, a.named) {
        ("ledger_review", Some(n)) if n == words::LG_ACT_RECHECK => Icon::Flag,
        ("ledger_review", Some(n)) if n == words::LG_ACT_UNVERIFIED => Icon::Reject,
        (name, _) => ledger_icon(name),
    };
    html! {
        form.act method="post" action=(a.path) {
            (hidden(a))
            button.b.p[a.primary] type="submit" data-role=(role::ACTION) data-action=(a.action.name) { (icon(ic, Size::Row)) span { (label) } }
        }
    }
}

/// 거래 한 줄의 펼친 칸: 분류 설명, 동작 단추, 거래 보기.
fn txn_body(t: &crate::ledger::TxnRow, you: &You) -> Html {
    html! {
        @if !t.note.is_empty() {
            p.m { @for (i, n) in t.note.iter().enumerate() { @if i > 0 { span.sep aria-hidden="true" { " | " } } span { (n) } } }
        }
        div.acts {
            @for a in t.acts.iter().filter(|a| usable(Some(a), you).is_some()) { (one_button(a, a.label())) }
            a.b href=(t.href) { (icon(Icon::Open, Size::Row)) span { (words::LG_ACT_OPEN_TXN) } }
        }
    }
}

fn txn_rows(rows: &[crate::ledger::TxnRow], code: &str, you: &You) -> Html {
    html! {
        div.frows { @for t in rows { (fold_row(&t.id, code, &t.date, &t.title, &t.meta, t.amount, txn_body(t, you))) } }
    }
}

fn group_view(g: &crate::ledger::Group, r: &crate::ledger::Review, you: &You) -> Html {
    let fix = usable(g.fix.as_ref(), you);
    let ok = usable(g.ok.as_ref(), you);
    let unv = usable(g.unv.as_ref(), you);
    let ents = [
        crate::ledger::Choice { label: "", opts: vec![("=".to_owned(), words::LG_KEEP.to_owned())] },
        crate::ledger::Choice { label: "", opts: r.ents.clone() },
    ];
    let count = if g.now.is_empty() { words::lg_count(g.items.len()) } else { format!("{} | {}", words::lg_count(g.items.len()), g.now) };
    bunch(
        &g.code,
        &g.title,
        &count,
        Some(g.total),
        g.open,
        html! {
            @if let Some(h) = &g.hint { p.hint { (icon(Icon::Later, Size::Small)) span { (h) } } }
            @if let Some(first) = fix.or(ok) {
                form.edit.lform method="post" action=(first.path) data-role=(role::LEDGER_GROUP_FORM) data-side=(g.side) {
                    (hidden(first))
                    @if fix.is_some() {
                        div.two {
                            (choice(words::LG_F_CATEGORY, "category", words::LG_PICK, &r.cats, &g.account, true))
                            (choice(words::LG_F_ENTITY, "entity", words::LG_PICK_NONE, &ents, &g.entity, false))
                        }
                        (check_box("save", words::LG_SAVE_RULE, g.save))
                        (field(words::LG_PATTERN, "pattern", &g.pattern, 100, None, false))
                    }
                    div.acts {
                        @if let Some(a) = fix { (form_button(a, words::LG_ACT_RECLASS, Icon::Edit, false)) }
                        @if let Some(a) = ok { (form_button(a, &words::lg_confirm_all(g.items.len()), Icon::Accept, true)) }
                        @if let Some(a) = unv { (form_button(a, words::LG_ACT_UNVERIFIED, Icon::Reject, true)) }
                    }
                }
            }
            (txn_rows(&g.rows, "group", you))
        },
    )
}

fn review_page(r: &crate::ledger::Review, you: &You) -> Html {
    let empty = r.drafts.is_empty() && r.held.is_empty() && r.groups.is_empty() && r.singles.is_empty();
    let post_all = usable(r.post_all.as_ref(), you);
    // 요약 수는 위 칩(검토 n)과 갈래마다의 목록이 이미 보여서 그리지 않는다(.json, .md 에는 있다)
    html! {
        @if empty {
            section.sec.lsum aria-label=(words::LG_REVIEW) { p.hint { (words::LG_REVIEW_EMPTY) } }
        }
        @if !r.drafts.is_empty() {
            (ledger_sec(role::SEC_LEDGER_DRAFTS, words::LG_DRAFTS, None, html! {
                @if let Some(a) = post_all.filter(|_| r.drafts.len() > 1) {
                    div.acts { (one_button(a, &words::lg_post_all(r.drafts.len().min(crate::views::ledger::POST_TOP)))) }
                }
                (txn_rows(&r.drafts, "draft", you))
            }))
        }
        @if !r.held.is_empty() {
            (ledger_sec(role::SEC_LEDGER_HELD, words::LG_HELD, Some(words::LG_HELD_NOTE), txn_rows(&r.held, "held", you)))
        }
        @if !r.groups.is_empty() {
            (ledger_sec(role::SEC_LEDGER_GROUPS, words::LG_GROUPS, None, html! {
                @for g in &r.groups { (group_view(g, r, you)) }
            }))
        }
        @if !r.singles.is_empty() {
            (ledger_sec(role::SEC_LEDGER_SINGLES, words::LG_SINGLES, None, txn_rows(&r.singles, "single", you)))
        }
        (ledger_sec(role::SEC_LEDGER_RULES, words::LG_RULES, None, html! {
            @if r.rules.is_empty() { p.empty { (words::LG_RULES_EMPTY) } }
            div.plines {
                @for l in &r.rules {
                    div.pline.run data-role=(role::PICK_LINE) data-code=(format!("{}-{}", l.side, l.pattern)) {
                        p.lw {
                            b { (l.pattern) }
                            small { span { (words::lg_side(&l.side)) } @if !l.what.is_empty() { span.sep aria-hidden="true" { " | " } span { (l.what) } } }
                        }
                        @if let Some(a) = usable(l.drop.as_ref(), you) { div.acts { (one_button(a, a.label())) } }
                    }
                }
            }
        }))
    }
}

/// 고치기 양식의 줄 칸 하나. 원래 줄은 계정을 꼭 고르고, 더하는 빈 줄은 비워 두면 빠진다.
fn edit_line(i: usize, l: &crate::ledger::EditLine, e: &crate::ledger::Edit) -> Html {
    let sides = [crate::ledger::Choice {
        label: "",
        opts: vec![("debit".to_owned(), words::LG_DEBIT.to_owned()), ("credit".to_owned(), words::LG_CREDIT.to_owned())],
    }];
    let ents = [crate::ledger::Choice { label: "", opts: e.ents.clone() }];
    let old = !l.n.is_empty();
    let side = if l.side.is_empty() { "debit" } else { l.side.as_str() };
    html! {
        fieldset.eline data-role=(role::LEDGER_EDIT_LINE) data-n=(l.n) {
            legend { (words::lg_line(i + 1)) }
            input type="hidden" name=(format!("l{i}.n")) value=(l.n);
            div.fline {
                div.wide { (choice(words::LG_F_ACCOUNT, &format!("l{i}.account"), words::LG_PICK, &e.accounts, &l.account, old)) }
                (choice(words::LG_F_SIDE, &format!("l{i}.side"), words::LG_PICK, &sides, side, false))
                (field_in(words::LG_F_AMOUNT, &format!("l{i}.amount"), &l.amount, 20, None, false, Some("numeric")))
                div.wide { (choice(words::LG_F_ENTITY, &format!("l{i}.entity"), words::LG_PICK_NONE, &ents, &l.entity, false)) }
            }
        }
    }
}

fn txn_page(t: &crate::ledger::Txn, you: &You) -> Html {
    let mut rows: Vec<(&str, String, Option<String>)> = t.facts.iter().map(|(k, v)| (*k, v.clone(), None)).collect();
    if let Some((i, h)) = &t.adjusts {
        rows.push((words::LG_T_ADJUSTS, words::lg_txn_name(i), Some(h.clone())));
    }
    let acts: Vec<&Act> = t.acts.iter().filter(|a| usable(Some(a), you).is_some()).collect();
    let edit = t.edit.as_ref().filter(|e| usable(Some(&e.act), you).is_some());
    let void = usable(t.void.as_ref(), you);
    let upload = usable(t.upload.as_ref(), you);
    html! {
        section.sec.lsum data-role=(role::LEDGER_TXN) data-id=(t.id) data-state=(t.state) data-review=(t.review) aria-labelledby="h-ledger-txn" {
            h2 id="h-ledger-txn" { (t.title) }
            (sum_line(&t.sum, None))
            (facts(&rows))
            @if !acts.is_empty() { div.acts { @for a in acts { (one_button(a, a.label())) } } }
        }
        (ledger_sec(role::SEC_LEDGER_LINES, words::LG_LINES, None, html! {
            div.plines {
                @for l in &t.lines {
                    div.pline.run data-role=(role::LEDGER_LINE) data-n=(l.n) {
                        p.lw {
                            b { (l.name) }
                            small {
                                span { (if l.amount >= 0 { words::LG_DEBIT } else { words::LG_CREDIT }) }
                                @if !l.entity.is_empty() { span.sep aria-hidden="true" { " | " } span { (l.entity) } }
                                @if !l.memo.is_empty() { span.sep aria-hidden="true" { " | " } span { (l.memo) } }
                            }
                        }
                        span.amt { (crate::ledger::won(l.amount.abs())) }
                    }
                }
            }
        }))
        // 차례는 보통 거래 화면을 따른다: 내용, 줄, 영수증, 고치기, 맨 끝에 되돌릴 수 없는 취소
        @if !t.receipts.is_empty() || upload.is_some() {
        (ledger_sec(role::SEC_LEDGER_RECEIPTS, words::LG_RECEIPTS, upload.map(|_| words::LG_RECEIPTS_NOTE), html! {
            div.plines {
                @for r in &t.receipts {
                    div.pline.run data-role=(role::LEDGER_RECEIPT) data-file=(r.file) {
                        (link_row(&r.href, html! { (icon(Icon::Receipt, Size::Small)) span { (r.name) } }))
                        @if let Some(a) = usable(r.drop.as_ref(), you) { div.acts { (one_button(a, a.label())) } }
                    }
                }
            }
            @if let Some(a) = upload {
                form.edit method="post" action=(a.path) enctype="multipart/form-data" {
                    (hidden(a))
                    (file_field(words::LG_F_FILE, "file", "image/*,application/pdf", None))
                    div.acts {
                        button.b.p type="submit" data-role=(role::ACTION) data-action=(a.action.name) {
                            (icon(Icon::Receipt, Size::Row)) span { (a.label()) }
                        }
                    }
                }
            }
        }))
        }
        @if let Some(e) = edit {
            section.sec data-role=(role::SECTION) data-section=(role::SEC_LEDGER_EDIT) aria-label=(words::LG_EDIT) {
                (bunch("edit", words::LG_EDIT, "", None, e.again, html! {
                    p.hint { (words::LG_EDIT_NOTE) }
                    form.edit method="post" action=(e.act.path) {
                        (hidden(&e.act))
                        div.two {
                            (field_in(words::LG_F_DATE, "date", &e.date, 10, None, true, None))
                            (field(words::LG_T_COUNTERPARTY, "counterparty", &e.counterparty, 200, None, false))
                        }
                        (field(words::LG_T_MEMO, "memo", &e.memo, 500, None, false))
                        @for (i, l) in e.lines.iter().enumerate() { (edit_line(i, l, e)) }
                        (field(words::LG_F_REASON, "reason", &e.reason, 200, None, false))
                        div.acts {
                            button.b.p type="submit" data-role=(role::ACTION) data-action=(e.act.action.name) {
                                (icon(Icon::Edit, Size::Row)) span { (e.act.label()) }
                            }
                        }
                    }
                }))
            }
        }
        @if let Some(a) = void {
            section.sec data-role=(role::SECTION) data-section=(role::SEC_LEDGER_VOID) aria-label=(words::LG_VOID) {
                (bunch("void", words::LG_VOID, "", None, false, html! {
                    p.hint { (words::LG_VOID_NOTE) }
                    form.edit method="post" action=(a.path) {
                        (hidden(a))
                        (field(words::LG_T_VOID_REASON, "reason", "", 200, None, true))
                        div.acts {
                            button.b type="submit" data-role=(role::ACTION) data-action=(a.action.name) {
                                (icon(Icon::Reject, Size::Row)) span { (a.label()) }
                            }
                        }
                    }
                }))
            }
        }
    }
}

fn balances_page(b: &crate::ledger::Balances, you: &You) -> Html {
    html! {
        section.sec.lsum aria-label=(words::LG_BALANCES) {
            @if !b.sum.is_empty() { (sum_line(&b.sum, None)) }
            p.hint { (words::LG_BAL_NOTE) }
        }
        // 위 칩이 이미 「잔액」이라 제목을 다시 쓰지 않는다
        section.sec data-role=(role::SECTION) data-section=(role::SEC_LEDGER_BALANCES) aria-label=(words::LG_BALANCES) {
            @if b.cards.is_empty() { p.empty { (words::LG_BAL_EMPTY) } }
            @for c in &b.cards {
                @let owed = c.kind == "liability";
                @let count = format!("{} {}", if owed { words::LG_BAL_OWED } else { words::LG_BAL_NOW }, crate::ledger::won(c.now));
                div data-role=(role::LEDGER_BALANCE) data-code=(c.code) data-off=(c.off) data-warn=(c.warn) {
                    (bunch(&c.code, &c.name, &count, None, c.off || c.warn, html! {
                        p.m {
                            @if !c.institution.is_empty() { span { (c.institution) } span.sep aria-hidden="true" { " | " } }
                            span { (c.checked.as_deref().unwrap_or(words::LG_BAL_NONE)) }
                        }
                        @if c.warn { p.hint { (icon(Icon::Warn, Size::Small)) span { (words::LG_BAL_WARN) ". " (words::LG_BAL_NEG) } } }
                        @if let Some(a) = usable(c.act.as_ref(), you) {
                            form.edit method="post" action=(a.path) {
                                (hidden(a))
                                div.two {
                                    (field_in(words::LG_F_DATE, "as_of", &b.today, 10, None, true, None))
                                    (field_in(if owed { words::LG_F_OWED } else { words::LG_F_BALANCE }, "balance", "", 20, None, true, None))
                                }
                                div.acts {
                                    button.b.p type="submit" data-role=(role::ACTION) data-action=(a.action.name) {
                                        (icon(Icon::Accept, Size::Row)) span { (a.label()) }
                                    }
                                }
                            }
                        }
                    }))
                }
            }
        }
    }
}

// --- 회계 셋째 묶음(내역, 손으로 넣기, 통계, 찾기) ---

fn add_form(a: &crate::ledger::Add) -> Html {
    let ents = [crate::ledger::Choice { label: "", opts: a.ents.clone() }];
    html! {
        form.edit method="post" action=(a.act.path) data-role=(role::LEDGER_ADD) {
            (hidden(&a.act))
            div.two {
                (field_in(words::LG_F_AMOUNT, "amount", &a.amount, 20, None, true, Some("numeric")))
                (field_in(words::LG_F_DATE, "date", &a.date, 10, None, true, None))
            }
            div.two {
                (choice(words::LG_F_MONEY, "account", words::LG_PICK, &a.money, &a.account, true))
                (choice(words::LG_F_CATEGORY, "category", words::LG_PICK, &a.cats, &a.category, true))
            }
            div.two {
                (choice(words::LG_F_ENTITY, "entity", words::LG_PICK_NONE, &ents, &a.entity, false))
                (field(words::LG_T_COUNTERPARTY, "counterparty", &a.counterparty, 200, None, false))
            }
            (field(words::LG_T_MEMO, "memo", &a.memo, 500, None, false))
            @if a.vat_on {
                (field_in(words::LG_F_VAT_AMOUNT, "vat", &a.vat, 20, None, false, Some("numeric")))
                (check_box("vat10", words::LG_VAT10, a.vat10))
            }
            div.acts {
                button.b.p type="submit" data-role=(role::ACTION) data-action=(a.act.action.name) {
                    (icon(Icon::Accept, Size::Row)) span { (words::LG_ACT_ADD) }
                }
                button.b type="submit" name="draft" value="1" data-role=(role::ACTION) data-action=(a.act.action.name) {
                    (icon(Icon::Later, Size::Row)) span { (words::LG_ACT_ADD_DRAFT) }
                }
            }
        }
    }
}

fn month_page(m: &crate::ledger::Month, you: &You) -> Html {
    let add = m.add.as_ref().filter(|a| usable(Some(&a.act), you).is_some());
    html! {
        section.sec.lsum aria-label=(words::LG_TXNS) {
            (stepper(&m.label, &m.prev, &m.next))
            @if !m.sum.is_empty() { (sum_line(&m.sum, None)) }
            @if let Some(v) = &m.versus { p.hint { (v) } }
        }
        @if let Some(a) = add {
            section.sec data-role=(role::SECTION) data-section=(role::SEC_LEDGER_ADD) aria-label=(words::LG_ADD) {
                (bunch("add", words::LG_ADD, "", None, a.open, add_form(a)))
            }
        }
        section.sec data-role=(role::SECTION) data-section=(role::SEC_LEDGER_DAYS) aria-label=(m.label) {
            @if m.days.is_empty() { p.empty { (words::LG_TXNS_EMPTY) } }
            @for d in &m.days {
                // 그날 합계(확정한 돈만)가 0 이면(임시 저장이나 취소뿐) 금액 칸을 비운다
                (bunch(&d.date, &d.label, &words::lg_count(d.rows.len()), (d.total != 0).then_some(d.total), true, html! {
                    div.mrows { @for r in &d.rows { (money_row(r)) } }
                }))
            }
        }
    }
}

/// 분류별 표 하나(지출이나 수입). 이름 옆 막대는 가장 큰 분류에 견준 길이다.
fn cat_table(title: &str, rows: &[crate::ledger::CatLine]) -> Html {
    let sum: i128 = rows.iter().map(|r| r.amount).sum();
    let top = rows.iter().map(|r| r.amount).max().unwrap_or(0);
    html! {
        @if !rows.is_empty() {
            div.scroll {
                table.tbl.cat {
                    caption { (words::lg_cat_caption(title, &crate::ledger::won(sum))) }
                    thead { tr { th scope="col" { (words::LG_COL_CATEGORY) } th.num scope="col" { (words::LG_COL_AMOUNT) } th.num scope="col" { (words::LG_COL_SHARE) } } }
                    tbody {
                        @for r in rows {
                            tr { th scope="row" { span.n { (r.name) } (gauge(r.amount, top)) } td.num { (crate::ledger::won(r.amount)) } td.num { (r.share) } }
                        }
                    }
                }
            }
        }
    }
}

fn report_page(r: &crate::ledger::Report) -> Html {
    use crate::ledger::won;
    let slots: Vec<(String, String, i128, i128)> = (1..=12u8)
        .map(|k| {
            let m = r.months.iter().find(|m| m.n == k);
            (k.to_string(), words::lg_month_name(k), m.map_or(0, |m| m.income), m.map_or(0, |m| m.expense))
        })
        .collect();
    let best =
        |f: fn(&(String, String, i128, i128)) -> i128| slots.iter().max_by_key(|x| f(x)).map(|x| (x.0.clone(), f(x))).unwrap_or_default();
    let ((im, iv), (xm, xv)) = (best(|x| x.2), best(|x| x.3));
    let label = words::lg_chart_label(r.year, &im, &won(iv), &xm, &won(xv));
    html! {
        section.sec.lsum aria-label=(words::LG_REPORT) {
            (stepper(&r.label, &r.prev, &r.next))
            (chip_links(&r.ents, role::LEDGER_ENTITIES))
            @if !r.sum.is_empty() { (sum_line(&r.sum, None)) }
            @if r.drafts > 0 { p.hint { (icon(Icon::Warn, Size::Small)) span { (words::lg_drafts_out(r.drafts)) } } }
        }
        (ledger_sec(role::SEC_LEDGER_MONTHLY, words::LG_REPORT_MONTHS, None, html! {
            @if r.months.is_empty() {
                p.empty { (words::LG_REPORT_EMPTY) }
            } @else {
                (pair_bars(&label, (words::LG_SUM_INCOME, words::LG_SUM_EXPENSE), &slots))
                div.scroll {
                    table.tbl {
                        thead { tr {
                            th scope="col" { (words::LG_COL_MONTH) }
                            th.num scope="col" { (words::LG_SUM_INCOME) } th.num scope="col" { (words::LG_SUM_EXPENSE) } th.num scope="col" { (words::LG_SUM_NET) }
                        } }
                        tbody {
                            @for m in &r.months {
                                tr {
                                    th scope="row" { a.tl href=(m.href) { (m.label) } }
                                    td.num { (won(m.income)) } td.num { (won(m.expense)) } td.num { (won(m.income - m.expense)) }
                                }
                            }
                        }
                        tfoot { tr {
                            th scope="row" { (words::LG_COL_TOTAL) }
                            td.num { (won(r.total[0])) } td.num { (won(r.total[1])) } td.num { (won(r.total[2])) }
                        } }
                    }
                }
            }
        }))
        @if !r.spent.is_empty() || !r.earned.is_empty() {
            (ledger_sec(role::SEC_LEDGER_CATS, words::LG_REPORT_CATS, None, html! {
                (cat_table(words::LG_SUM_EXPENSE, &r.spent))
                (cat_table(words::LG_SUM_INCOME, &r.earned))
            }))
        }
        @if !r.projects.is_empty() {
            (ledger_sec(role::SEC_LEDGER_PROJECTS, words::LG_REPORT_PROJECTS, None, html! {
                div.scroll {
                    table.tbl {
                        thead { tr {
                            th scope="col" { (words::LG_COL_PROJECT) }
                            th.num scope="col" { (words::LG_SUM_INCOME) } th.num scope="col" { (words::LG_SUM_EXPENSE) } th.num scope="col" { (words::LG_SUM_NET) }
                        } }
                        tbody {
                            @for p in &r.projects {
                                tr { th scope="row" { (p.name) } td.num { (won(p.income)) } td.num { (won(p.expense)) } td.num { (won(p.net)) } }
                            }
                        }
                    }
                }
            }))
        }
        (ledger_sec(role::SEC_LEDGER_VAT, words::LG_REPORT_VAT, None, html! {
            p.hint { (words::LG_REPORT_VAT_NOTE) }
            @if r.vat_missing { p.hint { (icon(Icon::Warn, Size::Small)) span { (words::LG_REPORT_VAT_MISSING) } } }
            div.scroll {
                table.tbl {
                    thead { tr {
                        th scope="col" { (words::LG_COL_PERIOD) }
                        th.num scope="col" { (words::LG_COL_SALES) } th.num scope="col" { (words::LG_COL_OUTPUT) }
                        th.num scope="col" { (words::LG_COL_INPUT) } th.num scope="col" { (words::LG_COL_VAT_NET) }
                    } }
                    tbody {
                        @for v in &r.vat {
                            tr.half[v.half] {
                                th scope="row" { (v.label) }
                                td.num { (won(v.sales)) } td.num { (won(v.output)) } td.num { (won(v.input)) } td.num { (won(v.net)) }
                            }
                        }
                    }
                }
            }
        }))
    }
}

fn find_page(f: &crate::ledger::Find) -> Html {
    use crate::ledger::Found;
    html! {
        section.sec.lsum aria-label=(words::LG_FIND) {
            form.edit method="get" action=(crate::views::ledger::FIND) role="search" data-role=(role::LEDGER_FIND) {
                (search_field("ledger-q", words::LG_FIND_Q, true, &f.q, None, 100, words::LG_FIND))
                (bunch("more", words::LG_FIND_MORE, "", None, f.more, html! {
                    div.edit {
                        div.two {
                            (field_in(words::LG_F_FROM, "from", &f.from, 10, None, false, None))
                            (field_in(words::LG_F_TO, "to", &f.to, 10, None, false, None))
                        }
                        div.two {
                            (field_in(words::LG_F_MIN, "min", &f.min, 20, None, false, Some("numeric")))
                            (field_in(words::LG_F_MAX, "max", &f.max, 20, None, false, Some("numeric")))
                        }
                        div.two {
                            (choice(words::LG_F_ACCOUNT, "account", words::LG_ALL_ACCOUNTS, &f.accounts, &f.account, false))
                            (choice(words::LG_F_STATE, "state", words::LG_ALL_STATES, &f.states, &f.state, false))
                        }
                        div.acts {
                            button.b.p type="submit" { (icon(Icon::Search, Size::Row)) span { (words::LG_FIND) } }
                            @if f.any() { a.b href=(crate::views::ledger::FIND) { (icon(Icon::Reject, Size::Row)) span { (words::LG_FIND_CLEAR) } } }
                        }
                    }
                }))
            }
        }
        section.sec data-role=(role::SECTION) data-section=(role::SEC_LEDGER_FOUND) aria-label=(words::LG_FIND) {
            @match &f.found {
                Found::Intro => p.hint { (words::LG_FIND_INTRO) },
                Found::Bad => p.hint { (icon(Icon::Warn, Size::Small)) span { (words::LG_FIND_BAD) } },
                Found::Got(g) if g.count == 0 => p.empty { (words::LG_FIND_NONE) },
                Found::Got(g) => {
                    (sum_line(&g.sum, None))
                    @if g.cut { p.hint { (icon(Icon::Warn, Size::Small)) span { (words::lg_find_cut(g.count)) } } }
                    @for (i, (m, rows)) in g.months.iter().enumerate() {
                        (bunch(&format!("m{}", i + 1), m, &words::lg_count(rows.len()), None, true, html! {
                            div.mrows { @for r in rows { (money_row(r)) } }
                        }))
                    }
                }
            }
        }
    }
}

/// 회계 화면 하나. 위에 화면 칩(받은 내역, 검토, 잔액, 마감, 내역, 통계, 찾기), 그 아래 그 화면, 맨 아래 옛 화면 링크 줄.
/// 주소의 보기 칸(달, 해, 개인/사업, 찾기 칸)은 알림 칸을 지운 뒤에도 남긴다(새로 고침해도 같은 화면).
pub fn ledger(v: &crate::ledger::LedgerView, you: &You) -> Html {
    html! {
        div.ledger data-role=(role::LEDGER) data-code=(v.page.code()) data-keep-query="month year entity q from to account min max state" {
            header.lhd { (chip_links(&v.nav, role::LEDGER_NAV)) }
            @match &v.page {
                crate::ledger::Page::Inbox(i) => (inbox_view(i, you)),
                crate::ledger::Page::Close(c) => (close_view(c, you)),
                crate::ledger::Page::Review(r) => (review_page(r, you)),
                crate::ledger::Page::Txn(t) => (txn_page(t, you)),
                crate::ledger::Page::Balances(b) => (balances_page(b, you)),
                crate::ledger::Page::Month(m) => (month_page(m, you)),
                crate::ledger::Page::Report(r) => (report_page(r)),
                crate::ledger::Page::Find(f) => (find_page(f)),
                crate::ledger::Page::Accounts(a) => (ledger_accounts::page(a, you)),
            }
            // 새 화면에 아직 없는 회계 화면은 맨 아래(마감을 막는 것의 푸는 곳은 그 줄에 따로 있다)
            @if !v.old.is_empty() { footer.lhd { (old_links(words::LG_OLD, &v.old)) } }
        }
    }
}

// --- 공용 부품: 바깥 양식에 딸린 고르기 칸, 배지(예외 상태), 복사 단추 (기억이 처음 씀, 2026-12-28) ---

/// 바깥 양식(`form` 은 그 양식의 id)에 딸린 고르기 칸(공용 부품). 카드마다 제 단추 양식이 있어 양식을 겹치지 않고 HTML `form`
/// 속성으로 잇는다. 보이는 네모는 고르기 목록(`.pk`)과 같고 누르는 칸은 44 다.
pub fn pick_box(form: &str, name: &str, value: &str, label: &str, on: bool) -> Html {
    html! {
        label.pbx {
            input type="checkbox" form=(form) name=(name) value=(value) checked[on];
            span.box aria-hidden="true" { (icon(Icon::Accept, Size::Small)) }
            span.vh { (words::MEM_PICK) ": " (label) }
        }
    }
}

/// 예외 상태 배지(공용 부품). 정상 상태에는 달지 않는다.
pub fn warn_badge(text: &str) -> Html {
    html! { span.st data-state="warn" { (text) } }
}

/// 글 칸의 글을 복사하는 단추(공용 부품, 스크립트가 맡는다). `target` 은 그 칸의 id 다.
pub fn copy_button(target: &str) -> Html {
    html! {
        button.b type="button" data-role=(role::COPY) data-copy=(target) data-done=(words::MEM_COPIED) {
            (icon(Icon::Copy, Size::Row)) span { (words::MEM_COPY) }
        }
    }
}

// --- 기억 화면(`/about/_memory`) ---

/// 한꺼번에 받아들이는 양식의 id(고르기 칸이 `form` 속성으로 잇는다).
const MEM_PICK_FORM: &str = "mem-pick";
const MEM_BRIEF_TEXT: &str = "mem-brief-text";

fn mem_links(label: &str, l: &[crate::memory::Linked]) -> Html {
    html! {
        @if !l.is_empty() {
            p.ml {
                span.lb { (label) }
                @for (i, x) in l.iter().enumerate() {
                    @if i > 0 { span.sep aria-hidden="true" { ", " } }
                    a.tl href=(x.href) { (x.title) }
                    @if !x.confirmed { small { " " (words::MEM_PROPOSAL_MARK) } }
                }
            }
        }
    }
}

fn mem_body(c: &crate::memory::Card) -> Html {
    html! {
        @if let Some(cut) = c.cut() {
            details.mbody {
                summary { span.w.short { (cut) } span.mm { span.more { (words::MEM_BODY_MORE) } span.less { (words::MEM_BODY_LESS) } } }
                p.w { (c.body) }
            }
        } @else if !c.body.is_empty() {
            p.w { (c.body) }
        }
    }
}

fn mem_meta(c: &crate::memory::Card, with_who: bool) -> Html {
    html! {
        @if with_who { @if let Some(w) = &c.who { (who_badge(w, Size::Small)) b { (w.name()) } } }
        @for (i, m) in c.meta().iter().enumerate() {
            @if i > 0 || (with_who && c.who.is_some()) { span.sep aria-hidden="true" { " | " } }
            span { (m) }
        }
        @for w in &c.solo { (warn_badge(w)) }
    }
}

/// 제안 하나: 고르기 | 남긴 봇과 둘째 줄, 제목, 본문, 이어진 기억, 대체하며 받아들이기, 받아들이기 | 고치기 | 휴지통으로.
/// 카드 전체를 누르면 그 기억으로 간다(`.go`). 고르기 칸, 본문 펼치기, 이어진 기억 링크, 단추는 그 위에 올린다.
fn mem_card(c: &crate::memory::Card, pickable: bool, you: &You) -> Html {
    let accept = usable(c.accept.as_ref(), you);
    let trash = usable(c.trash.as_ref(), you);
    let replace: Vec<(&crate::memory::Linked, &Act)> =
        c.like.iter().filter_map(|l| usable(l.replace.as_ref(), you).map(|a| (l, a))).collect();
    let rest: Vec<crate::memory::Linked> = c.like.iter().filter(|l| usable(l.replace.as_ref(), you).is_none()).cloned().collect();
    html! {
        article.ask.mem.go data-role=(role::MEM_CARD) data-id=(c.id) data-state="proposal" {
            div.hd {
                @if pickable {
                    (pick_box(MEM_PICK_FORM, "m", &format!("{}-{}", c.id, c.version), &c.title, c.picked))
                } @else if let Some(w) = &c.who { (who_badge(w, Size::Row)) } @else { (icon(Icon::Memory, Size::Row)) }
                div {
                    p.who.mw { (mem_meta(c, true)) }
                    a.q href=(c.href) { (c.title) }
                }
            }
            (mem_body(c))
            (mem_links(words::MEM_SUPERSEDES, &c.supersedes))
            // 비슷한 확인한 기억은 그 줄에서 대체하며 받아들인다(나머지는 한 줄에 모은다)
            @for (l, a) in &replace {
                div.mrep {
                    p.ml { span.lb { (words::MEM_LIKE) } a.tl href=(l.href) { (l.title) } }
                    (act_button(a))
                }
            }
            (mem_links(words::MEM_LIKE, &rest))
            @if accept.is_some() || trash.is_some() {
                div.acts {
                    @if let Some(a) = accept { (act_button(a)) }
                    a.b href=(c.edit) { (icon(Icon::Edit, Size::Row)) span { (words::ACT_EDIT) } }
                    @if let Some(a) = trash { (act_button(a)) }
                }
            }
        }
    }
}

/// 확인한 기억 하나: 누르면 펼치는 줄. 펼치면 본문, 이어진 기억, 열기 | 고치기 | 휴지통으로.
fn mem_line(c: &crate::memory::Card, you: &You) -> Html {
    let mut meta: Vec<String> = c.who.iter().map(|w| w.name().to_owned()).collect();
    meta.extend(c.meta());
    let trash = usable(c.trash.as_ref(), you);
    html! {
        (fold_line(&c.id, "memory", &c.title, &meta, html! {
            @if !c.body.is_empty() { p.w.mtext { (c.body) } }
            (mem_links(words::MEM_SUPERSEDES, &c.supersedes))
            (mem_links(words::MEM_SUPERSEDED_BY, &c.superseded_by))
            @if c.hidden { p.ml { (words::MEM_HIDDEN) } }
            div.acts {
                a.b href=(c.href) { (icon(Icon::Open, Size::Row)) span { (words::MEM_OPEN) } }
                @if you.can_write() { a.b href=(c.edit) { (icon(Icon::Edit, Size::Row)) span { (words::ACT_EDIT) } } }
                @if let Some(a) = trash { (act_button(a)) }
            }
        }))
    }
}

fn mem_look(v: &crate::memory::MemoryView) -> Html {
    let on = v.filters.iter().filter(|f| !f.on.is_empty()).count();
    html! {
        details.mlook data-role=(role::MEM_LOOK) open[on > 0] {
            summary.b {
                (icon(Icon::Search, Size::Row))
                span { (words::MEM_LOOK) }
                @if on > 0 { b { (on) } }
            }
            form.edit method="get" action=(crate::views::memory::PATH) {
                @if !v.look.state.is_empty() { input type="hidden" name="state" value=(v.look.state); }
                div.flt {
                    @for f in &v.filters {
                        (choice(f.label, f.name, words::MEM_ALL, &[crate::ledger::Choice { label: "", opts: f.opts.clone() }], &f.on, false))
                    }
                }
                div.acts {
                    button.b.p type="submit" { (icon(Icon::Search, Size::Row)) span { (words::MEM_LOOK) } }
                    @if let Some(c) = &v.clear { a.b href=(c) { (icon(Icon::Reject, Size::Row)) span { (words::MEM_LOOK_CLEAR) } } }
                }
            }
        }
    }
}

fn mem_reads(rows: &[crate::memory::Read]) -> Html {
    let stale = rows.iter().filter(|r| r.stale).count();
    let count = if stale > 0 { words::mem_stale_n(stale) } else { rows.len().to_string() };
    bunch(
        "reads",
        words::MEM_READS,
        &count,
        None,
        false,
        html! {
            @if rows.is_empty() { p.empty { (words::MEM_READS_EMPTY) } }
            div.mreads {
                @for r in rows {
                    div data-role=(role::MEM_READ) data-actor=(r.actor) {
                        (link_row(&r.href, html! {
                            @if let Some(w) = &r.who { (who_badge(w, Size::Small)) }
                            span.rt {
                                b { (r.who.as_ref().map_or(r.actor.as_str(), |w| w.name())) }
                                span.m {
                                    span { (r.last.as_deref().map_or_else(|| words::MEM_NEVER.to_owned(), words::mem_last)) }
                                    span.sep aria-hidden="true" { " | " }
                                    span { (words::mem_today(r.today)) }
                                    span.sep aria-hidden="true" { " | " }
                                    span { (words::mem_week(r.week)) }
                                }
                            }
                            @if !r.token { (warn_badge(words::MEM_NO_TOKEN)) }
                            @if r.stale { (warn_badge(words::MEM_STALE)) }
                        }))
                    }
                }
            }
        },
    )
}

fn mem_sec(code: &str, title: &str, count: usize, body: Html) -> Html {
    let head = format!("h-{code}");
    html! {
        section.sec id=(code) data-role=(role::SECTION) data-section=(code) aria-labelledby=(head) {
            h2 id=(head) { (title) small { (count) } }
            (body)
        }
    }
}

pub fn memory(v: &crate::memory::MemoryView, you: &You) -> Html {
    let bulk = v.bulk.as_ref().filter(|b| usable(Some(&b.act), you).is_some());
    let empty = if v.look.narrowed() || !v.look.state.is_empty() { words::MEM_EMPTY_LOOK } else { words::MEM_EMPTY };
    html! {
        div.memory data-role=(role::MEMORY) data-state=(v.look.state) {
            div.mhd { (mem_look(v)) }
            @if v.show_proposals() {
                (mem_sec(role::SEC_MEM_PROPOSALS, words::MEM_PROPOSALS, v.proposals.len(), html! {
                    @if let Some(b) = bulk {
                        form.mbulk id=(MEM_PICK_FORM) method="post" action=(b.act.path) data-role=(role::MEM_BULK) {
                            (hidden(&b.act))
                            div.acts {
                                @if let Some(h) = &b.pick { a.b href=(h) { (icon(Icon::Accept, Size::Row)) span { (words::mem_pick_all(b.all)) } } }
                                @if let Some(h) = &b.unpick { a.b href=(h) { (icon(Icon::Reject, Size::Row)) span { (words::MEM_UNPICK) } } }
                                button.b.p type="submit" data-role=(role::ACTION) data-action=(b.act.action.name) {
                                    (icon(Icon::Accept, Size::Row)) span { (words::MEM_PICKED_ACCEPT) }
                                }
                            }
                            @if b.solo > 0 { p.hint { (icon(Icon::Warn, Size::Small)) span { (words::mem_solo(b.solo)) } } }
                        }
                    }
                    @if v.proposals.is_empty() { p.empty { (empty) } }
                    div.mcards { @for c in &v.proposals { (mem_card(c, bulk.is_some(), you)) } }
                }))
            }
            @if v.show_confirmed() {
                (mem_sec(role::SEC_MEM_CONFIRMED, words::MEM_CONFIRMED, v.confirmed.len(), html! {
                    @if v.confirmed.is_empty() { p.empty { (empty) } }
                    div.frows { @for c in &v.confirmed { (mem_line(c, you)) } }
                    @if v.more > 0 { p.more data-role=(role::MORE) { (words::more(v.more)) } }
                }))
            }
            section.sec.mbot data-role=(role::SECTION) data-section=(role::SEC_MEM_READS) aria-label=(words::MEM_BRIEF) {
                @match &v.brief {
                    // 복사 단추는 접힌 칸 밖에 있어 펼치지 않고 복사한다(옛 화면과 같다)
                    Some(t) => {
                        (bunch("brief", words::MEM_BRIEF, "", None, false, html! {
                            div.fld data-role=(role::MEM_BRIEF) {
                                p.hint { (words::MEM_BRIEF_NOTE) }
                                textarea.area id=(MEM_BRIEF_TEXT) readonly rows="12" aria-label=(words::MEM_BRIEF) { (t) }
                            }
                        }))
                        div.acts.mcopy { (copy_button(MEM_BRIEF_TEXT)) }
                    },
                    None => p.empty data-role=(role::MEM_BRIEF) { (words::MEM_BRIEF_FAIL) },
                }
                @if let Some(rows) = &v.reads { (mem_reads(rows)) }
            }
        }
    }
}

/// 한 줄 넣기 칸(공용 부품). 칸은 아래 입력 칸과 같은 모양(.in, 앞에 더하기 그림)이고 옆에 주 단추 하나다. 일정 화면의 고른 날에 쓴다.
pub fn add_line(a: &Act, key: Option<&str>, what: &'static str, label: &str, placeholder: &str) -> Html {
    html! {
        form.addl method="post" action=(a.path) data-role=(what) {
            (hidden(a))
            @if let Some(k) = key { input type="hidden" name="key" value=(k); }
            div.bar {
                label.in {
                    (icon(Icon::Add, Size::Row))
                    input type="text" name="text" autocomplete="off" enterkeyhint="done" maxlength=(capture::TITLE_MAX * 2)
                        placeholder=(placeholder) aria-label=(label) required;
                }
                button.b.p type="submit" data-role=(role::ACTION) data-action=(a.action.name) { span { (a.label()) } }
            }
        }
    }
}

/// 날 칸 하나(달 칸, 주 보기의 머리). 칸 전체가 그날을 고르는 링크이고 일정은 칸 안의 글이다(누르는 것은 칸 하나).
/// 폰 달 칸은 점과 수만, 768 부터 일정 줄이 보인다(CSS). 주 보기 머리는 어디서나 요일과 종일 줄을 보인다.
fn cal_cell(c: &crate::events::Cell, head: bool) -> Html {
    html! {
        a.cc.wh[head].out[c.out].we[c.weekend].today[c.today].sel[c.sel] href=(c.href) data-role=(role::CAL_CELL) data-day=(c.day.to_string())
            aria-label=(c.label()) aria-current=[c.today.then_some("date")] {
            @if head { span.wd { (words::weekday_short(c.day.weekday())) } }
            span.dn { (c.day.day()) }
            span.evs {
                @for ch in &c.chips {
                    span.ev.cl[ch.cl].cr[ch.cr] data-id=[ch.id.as_deref()] {
                        @if let Some(t) = &ch.lead { span.tm { (t) } " " }
                        (ch.title)
                    }
                }
                @if c.more > 0 { span.cmore { "+" (c.more) } }
            }
            @if !head && c.total > 0 {
                span.dots {
                    @for _ in 0..c.total.min(crate::events::DOTS) { i {} }
                    @if c.total > crate::events::DOTS { b { "+" (c.total - crate::events::DOTS) } }
                }
            }
        }
    }
}

/// 시간축(주, 사흘). 위는 날 머리와 종일 줄, 아래는 15분 칸 격자다. 일정의 자리는 칸 번호 class(`r`, `h`)와 나란히 놓는 줄
/// class(`l<쪽 수>-<몇째>`)로 정한다(CSP 가 style 속성을 막는다). 하루 칸 전체가 그날을 고르는 링크다.
fn cal_time(cols: &[crate::events::Col], from: u16, to: u16) -> Html {
    let n = cols.len();
    html! {
        div.calt.d3[n == 3] {
            div.calth {
                span.corner {}
                @for c in cols { (cal_cell(&c.cell, true)) }
            }
            div.caltb {
                div.hrs aria-hidden="true" { @for h in from..to { span { (h) } } }
                @for c in cols {
                    a.tcol.we[c.cell.weekend].today[c.cell.today].sel[c.cell.sel] href=(c.cell.href) tabindex="-1" aria-hidden="true"
                        data-day=(c.cell.day.to_string()) {
                        @for s in &c.slots {
                            span class=(format!("slot r{} h{} l{}-{}", s.r, s.h.min(96), s.lanes, s.lane)) data-role=(role::CAL_SLOT) data-id=[s.id.as_deref()] {
                                span.tm { (crate::events::hm(s.start)) } " " (s.title)
                            }
                        }
                    }
                }
            }
        }
    }
}

/// 목록의 하루. 고른 날에는 일정을 넣는 칸이 있다. 일정 줄(항목 화면으로)과 할 일 줄은 공용 줄이다.
fn cal_day(d: &crate::events::DayBox, key: Option<&str>, you: &You) -> Html {
    let head = format!("h-day-{}", d.day);
    let add = d.add.as_ref().filter(|a| you.can_write() && you.can(a.action));
    html! {
        section.cday.sel[d.sel] id=(format!("day-{}", d.day)) data-role=(role::CAL_DAY) data-day=(d.day.to_string()) aria-labelledby=(head) {
            h3 id=(head) { span { (d.label) } @if let Some(n) = d.near { small { (n) } } }
            @if let Some(a) = add { (add_line(a, key, role::CAL_ADD, words::CAL_ADD_LABEL, words::CAL_ADD_PLACEHOLDER)) }
            @if d.events.is_empty() && d.tasks.is_empty() {
                p.empty { (words::CAL_DAY_EMPTY) }
            } @else {
                div.rows { @for r in d.events.iter().chain(&d.tasks) { (row(r, you)) } }
            }
        }
    }
}

/// 일정 화면. 위는 틀 막대(앞뒤, 제목, 보기, 오늘), 가운데는 달 칸이나 시간축, 아래(1200 부터 오른쪽)는 날짜 목록.
pub fn cal(v: &crate::events::CalView, you: &You) -> Html {
    use crate::events::Grid;
    let views: Vec<Chip> =
        v.views.iter().map(|c| Chip { code: c.code, label: c.label.to_owned(), count: None, href: c.href.clone(), here: c.on }).collect();
    let code = v.span.code();
    html! {
        div.calv data-role=(role::CALENDAR) data-span=(code) data-keep-query="m w t d" {
            div.calg {
                header.calbar {
                    a.b.ico.prev href=(v.prev) rel="prev" aria-label=(words::cal_step(false, code)) { (icon(Icon::Chev, Size::Row)) }
                    h1 { (v.title) }
                    a.b.ico href=(v.next) rel="next" aria-label=(words::cal_step(true, code)) { (icon(Icon::Chev, Size::Row)) }
                    (chip_links(&views, role::CAL_VIEWS))
                    a.b.now href=(v.now) { (words::CAL_TODAY) }
                }
                @match &v.grid {
                    Grid::Month(cells) => {
                        div.calhd aria-hidden="true" {
                            @for w in [jiff::civil::Weekday::Monday, jiff::civil::Weekday::Tuesday, jiff::civil::Weekday::Wednesday,
                                jiff::civil::Weekday::Thursday, jiff::civil::Weekday::Friday, jiff::civil::Weekday::Saturday, jiff::civil::Weekday::Sunday] {
                                span { (words::weekday_short(w)) }
                            }
                        }
                        div.calm { @for c in cells { (cal_cell(c, false)) } }
                    }
                    Grid::Time { cols, from, to } => (cal_time(cols, *from, *to)),
                }
            }
            section.caldays aria-labelledby="h-caldays" {
                h2.vh id="h-caldays" { (words::CAL_LIST) }
                @if v.days.is_empty() { p.empty { (v.empty) } }
                @for d in &v.days { (cal_day(d, v.key.as_deref(), you)) }
            }
        }
    }
}
