//! 아이콘 한 벌(`assets/icons.svg`, 12/25 승인). 페이지마다 한 번 안에 넣고 `<use href="#i-…">` 로 쓴다.
//! 크기는 줄 20, 메뉴 24, 작은 것 16 이고 16 아래로는 쓰지 않는다. 배지(`b-*`)의 빼낸 그림은 CSS 변수 `--knock`(바탕색)이다.

use std::sync::LazyLock;

use maud::{Html, html};

use crate::config::Badge;

const SPRITE_FILE: &str = include_str!("../assets/icons.svg");

/// 주석을 뺀 아이콘 묶음. 페이지에 그대로 넣는다.
pub static SPRITE: LazyLock<String> = LazyLock::new(|| {
    let mut out = String::with_capacity(SPRITE_FILE.len());
    let mut rest = SPRITE_FILE;
    while let Some(i) = rest.find("<!--") {
        out.push_str(&rest[..i]);
        rest = rest[i..].find("-->").map_or("", |j| &rest[i + j + 3..]);
    }
    out.push_str(rest);
    out.lines().map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>().join("")
});

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Task,
    TaskDone,
    Note,
    Event,
    Receipt,
    Memory,
    Accept,
    Reject,
    Later,
    Revert,
    Delegate,
    Edit,
    Open,
    Add,
    Search,
    Travel,
    Home,
    Car,
    Wallet,
    Heart,
    Layers,
    Camera,
    Flag,
    Now,
    Stars,
    Bots,
    Warn,
    Chev,
}

impl Icon {
    pub const ALL: [Icon; 28] = [
        Icon::Task,
        Icon::TaskDone,
        Icon::Note,
        Icon::Event,
        Icon::Receipt,
        Icon::Memory,
        Icon::Accept,
        Icon::Reject,
        Icon::Later,
        Icon::Revert,
        Icon::Delegate,
        Icon::Edit,
        Icon::Open,
        Icon::Add,
        Icon::Search,
        Icon::Travel,
        Icon::Home,
        Icon::Car,
        Icon::Wallet,
        Icon::Heart,
        Icon::Layers,
        Icon::Camera,
        Icon::Flag,
        Icon::Now,
        Icon::Stars,
        Icon::Bots,
        Icon::Warn,
        Icon::Chev,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Icon::Task => "i-task",
            Icon::TaskDone => "i-taskdone",
            Icon::Note => "i-note",
            Icon::Event => "i-event",
            Icon::Receipt => "i-receipt",
            Icon::Memory => "i-memory",
            Icon::Accept => "i-accept",
            Icon::Reject => "i-reject",
            Icon::Later => "i-later",
            Icon::Revert => "i-revert",
            Icon::Delegate => "i-delegate",
            Icon::Edit => "i-edit",
            Icon::Open => "i-open",
            Icon::Add => "i-add",
            Icon::Search => "i-search",
            Icon::Travel => "i-travel",
            Icon::Home => "i-home",
            Icon::Car => "i-car",
            Icon::Wallet => "i-wallet",
            Icon::Heart => "i-heart",
            Icon::Layers => "i-layers",
            Icon::Camera => "i-camera",
            Icon::Flag => "i-flag",
            Icon::Now => "i-now",
            Icon::Stars => "i-stars",
            Icon::Bots => "i-bots",
            Icon::Warn => "i-warn",
            Icon::Chev => "i-chev",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Size {
    Small,
    Row,
    Menu,
    /// 봇 카드 머리의 배지.
    Card,
}

impl Size {
    fn px(self) -> u8 {
        match self {
            Size::Small => 16,
            Size::Row => 20,
            Size::Menu => 24,
            Size::Card => 32,
        }
    }

    fn class(self) -> &'static str {
        match self {
            Size::Small => "ic s16",
            Size::Row => "ic",
            Size::Menu => "ic s24",
            Size::Card => "ic s32",
        }
    }
}

/// 선 아이콘 하나. 뜻은 곁의 글자가 말하므로 화면 읽기 프로그램에는 숨긴다.
pub fn icon(i: Icon, size: Size) -> Html {
    let px = size.px();
    html! {
        svg class=(size.class()) width=(px) height=(px) viewBox="0 0 24 24" aria-hidden="true" focusable="false" {
            use href={ "#" (i.id()) } {}
        }
    }
}

/// 나와 봇의 배지. 이름은 곁에 글자로 적거나 `title` 로 준다.
pub fn badge(b: Option<Badge>, size: Size, title: &str) -> Html {
    let px = size.px();
    let (class, id) = match b {
        None => ("bd me", Some("b-me")),
        Some(Badge::Tidy) => ("bd bot", Some("b-tidy")),
        Some(Badge::Code) => ("bd bot", Some("b-code")),
        Some(Badge::Grok) => ("bd bot", Some("b-grok")),
        Some(Badge::Ledger) => ("bd bot", Some("b-ledger")),
        Some(Badge::Letter(_)) => ("bd bot", None),
    };
    html! {
        svg class=(class) width=(px) height=(px) viewBox="0 0 24 24" role="img" aria-label=(title) {
            @if let Some(id) = id {
                use href={ "#" (id) } {}
            } @else if let Some(Badge::Letter(c)) = b {
                rect x="2" y="2" width="20" height="20" rx="5" fill="currentColor" {}
                text x="12" y="16.4" text-anchor="middle" font-size="12" font-weight="800" class="knock" { (c) }
            }
        }
    }
}

/// 아이콘 묶음을 페이지에 넣는다.
pub fn sprite() -> Html {
    Html::from_already_escaped(SPRITE.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_icon_and_badge_is_in_the_approved_set() {
        let ids: Vec<&str> = SPRITE_FILE.split("<symbol id=\"").skip(1).filter_map(|s| s.split('"').next()).collect();
        assert_eq!(ids.len(), 33, "승인한 한 벌은 33개");
        for i in Icon::ALL {
            assert!(ids.contains(&i.id()), "{}", i.id());
        }
        for b in ["b-me", "b-tidy", "b-code", "b-grok", "b-ledger"] {
            assert!(ids.contains(&b));
        }
        assert_eq!(Icon::ALL.len() + 5, ids.len(), "Icon 에 빠진 것");
    }

    #[test]
    fn sprite_has_no_inline_style_or_comment() {
        assert!(!SPRITE.contains("style=") && !SPRITE.contains("<!--"));
        assert!(SPRITE.starts_with("<svg") && SPRITE.contains("class=\"sprite\""));
    }
}
