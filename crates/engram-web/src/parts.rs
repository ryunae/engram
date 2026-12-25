//! 공용 부품. 모든 화면은 이 함수들로만 그린다. 새 모양이 필요하면 화면 쪽이 아니라 여기와 `assets/parts.css` 에 더한다.
//! 인라인 style 속성은 쓰지 않는다(CSP `style-src 'self'`). 색은 뜻이 있을 때만: 강조색은 지금 선, 기다림 수, 묻는 카드의 왼쪽 선뿐이다.

use maud::{DOCTYPE, Html, html};

use crate::Web;
use crate::actions::Method;
use crate::assets;
use crate::doc::{Act, Block, Doc, Kind, Lane, Level, Notice, NowBar, Row, Score, Section, Style, Tab, Who};
use crate::icons::{Icon, Size, badge, icon, sprite};
use crate::role;
use crate::words;

/// 폴링 htmx 설정. 표시 CSS 를 스스로 넣지 않게 한다(CSP).
const HTMX_CONFIG: &str = r#"{"includeIndicatorCSS":false}"#;

pub fn kind_icon(k: Kind) -> Icon {
    match k {
        Kind::Task => Icon::Task,
        Kind::TaskDone => Icon::TaskDone,
        Kind::Note | Kind::Log => Icon::Note,
        Kind::Event => Icon::Event,
        Kind::Proposal => Icon::Memory,
        Kind::Changes => Icon::Edit,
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
        _ => return None,
    })
}

pub fn who_badge(w: &Who, size: Size) -> Html {
    match w {
        Who::Me => badge(None, size, words::ME),
        Who::Bot { name, badge: b, .. } => badge(Some(*b), size, name),
    }
}

/// 동작 단추. 글자와 아이콘을 함께 쓴다. POST 는 양식이라 스크립트 없이도 된다.
pub fn act_button(a: &Act) -> Html {
    let ic = action_icon(a.action.name);
    let inner = html! {
        @if let Some(i) = ic { (icon(i, Size::Row)) }
        span { (a.action.label) }
    };
    html! {
        @match a.action.method {
            Method::Post => {
                form.act method="post" action=(a.path) {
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
                    span { (m) }
                }
            }
        }
    }
}

/// 줄 하나. 시각 | 종류 아이콘 | 제목과 둘째 줄 | 동작.
pub fn row(r: &Row) -> Html {
    html! {
        div.row.done[r.done].flag[r.flagged] data-role=(role::ROW) data-id=[r.id.as_deref()] data-kind=(r.kind.code()) {
            span.tm { @if let Some(t) = &r.time { time { (t) } } }
            span.ki title=(r.kind.word()) {
                @if r.flagged { (icon(Icon::Warn, Size::Row)) } @else { (icon(kind_icon(r.kind), Size::Row)) }
            }
            span.tx {
                span.t { (r.title) }
                (meta_line(r))
                @if let Some(b) = &r.body { span.w { (b) } }
            }
            @if !r.acts.is_empty() {
                span.acts { @for a in &r.acts { (act_button(a)) } }
            }
        }
    }
}

/// 묻는 카드. 왼쪽 강조선, 누가 남겼는지, 본문, 동작 단추.
pub fn ask(r: &Row) -> Html {
    html! {
        article.ask data-role=(role::ROW) data-id=[r.id.as_deref()] data-kind=(r.kind.code()) {
            div.hd {
                @if let Some(w) = &r.who { (who_badge(w, Size::Row)) } @else { (icon(kind_icon(r.kind), Size::Row)) }
                div {
                    p.who {
                        @if let Some(w) = &r.who { b { (w.name()) } }
                        @if let Some(t) = &r.time { span.sep aria-hidden="true" { " | " } time { (t) } }
                    }
                    p.q { (r.title) }
                }
            }
            @if let Some(b) = &r.body { p.w { (b) } }
            @if !r.acts.is_empty() {
                div.acts { @for a in &r.acts { (act_button(a)) } }
            }
        }
    }
}

pub fn section(s: &Section) -> Html {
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
                            @if s.style == Style::Ask { (ask(r)) } @else { (row(r)) }
                        }
                    }
                }
            }
            @if s.more > 0 { p.more data-role=(role::MORE) { (words::more(s.more)) } }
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
            h2 id="h-score" { (words::SEC_SCORE) small { (words::SEC_SCORE_NOTE) } }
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
                p.code { (n.code) }
                @if let Some((text, href)) = &n.link { a.b href=(href) { (icon(Icon::Open, Size::Row)) span { (text) } } }
            }
        }
    }
}

pub fn block(b: &Block) -> Html {
    match b {
        Block::Notice(n) => notice(n),
        Block::NowBar(n) => nowbar(n),
        Block::Score(s) => score(s),
        Block::Section(s) => section(s),
    }
}

/// 탭. 폰은 아래 막대, 768 부터는 위 막대 안. 아직 없는 화면은 누르지 못하게 「준비 중」으로 둔다.
pub fn tabs(current: Option<Tab>) -> Html {
    let item = |tab: Tab, href: Option<&str>, ic: Icon, label: &str| {
        let here = current == Some(tab);
        html! {
            @if let Some(h) = href {
                a.tab href=(h) data-role=(role::TAB) aria-current=[here.then_some("page")] { (icon(ic, Size::Menu)) span { (label) } }
            } @else {
                span.tab.soon data-role=(role::TAB) aria-disabled="true" { (icon(ic, Size::Menu)) span { (label) small { (words::SOON) } } }
            }
        }
    };
    html! {
        nav.tabs data-role=(role::TABS) aria-label=(words::MAIN_NAV) {
            (item(Tab::Now, Some("/now"), Icon::Now, words::TAB_NOW))
            (item(Tab::Stars, None, Icon::Stars, words::TAB_STARS))
            (item(Tab::Bots, None, Icon::Bots, words::TAB_BOTS))
        }
    }
}

/// 페이지 껍데기. 머리, 아이콘 묶음, 위 막대, 본문, 탭.
pub fn page(web: &Web, d: &Doc) -> Html {
    let poll = d.poll.zip(d.path);
    html! {
        (DOCTYPE)
        html lang=(words::LANG) {
            head {
                meta charset="utf-8";
                meta name="viewport" content="width=device-width,initial-scale=1,viewport-fit=cover";
                meta name="color-scheme" content="light dark";
                meta name="htmx-config" content=(HTMX_CONFIG);
                title { (d.title) " | " (words::APP) }
                link rel="stylesheet" href=(assets::url("tokens.css"));
                link rel="stylesheet" href=(assets::url("parts.css"));
                @if let Some(p) = d.path {
                    link rel="alternate" type="text/markdown" href={ (p) ".md" };
                    link rel="alternate" type="application/json" href={ (p) ".json" };
                }
                script src=(assets::url("htmx.min.js")) defer {}
                script src=(assets::url("web.js")) defer {}
            }
            body {
                (sprite())
                a.skip href="#main" { (words::SKIP) }
                header.top {
                    a.mark href="/now" { (words::APP) }
                    (tabs(d.tab))
                    @if let Some(old) = &web.cfg.old_url {
                        a.lk.old href=(old) { (icon(Icon::Open, Size::Row)) span { (words::OLD_SCREEN) } }
                    }
                }
                @if let Some((secs, path)) = poll {
                    main id="main" data-role=(role::PAGE) data-path=(path) hx-get=(path) hx-trigger={ "every " (secs) "s" } hx-select="#main" hx-swap="outerMorph" {
                        @for b in &d.blocks { (block(b)) }
                    }
                } @else {
                    main id="main" data-role=(role::PAGE) data-path=[d.path] {
                        @for b in &d.blocks { (block(b)) }
                    }
                }
            }
        }
    }
}
