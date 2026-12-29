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
    Cup,
    Horn,
    Chip,
    Pot,
    Person,
    Book,
    Paw,
    /// 연결(바깥 모듈을 잇는 꽂개). 「연결」 화면.
    Link,
    /// 론도(일을 돌려 맡김).
    Loop,
    /// 휴지통(노트, 기록, 일정을 숨김. 되살릴 수 있다).
    Trash,
    /// 복사(글을 클립보드로). 기억 화면의 봇에게 줄 글.
    Copy,
    /// 폴더(프로젝트, 거래처, 저장소). 프로젝트 목록과 화면.
    Folder,
    /// 핀(장소). 사람과 장소 목록과 장소 화면.
    Pin,
}

impl Icon {
    pub const ALL: [Icon; 41] = [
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
        Icon::Cup,
        Icon::Horn,
        Icon::Chip,
        Icon::Pot,
        Icon::Person,
        Icon::Book,
        Icon::Paw,
        Icon::Link,
        Icon::Loop,
        Icon::Trash,
        Icon::Copy,
        Icon::Folder,
        Icon::Pin,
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
            Icon::Cup => "i-cup",
            Icon::Horn => "i-horn",
            Icon::Chip => "i-chip",
            Icon::Pot => "i-pot",
            Icon::Person => "i-person",
            Icon::Book => "i-book",
            Icon::Paw => "i-paw",
            Icon::Link => "i-link",
            Icon::Loop => "i-loop",
            Icon::Trash => "i-trash",
            Icon::Copy => "i-copy",
            Icon::Folder => "i-folder",
            Icon::Pin => "i-pin",
        }
    }
}

/// 별 이름의 뜻에 맞는 그림. 별에 그림을 담는 칸이 없어 이름의 낱말로 고른다(이름을 바꾸면 그림도 따라 바뀐다).
/// 이름을 띄어쓰기와 `&`, `/`, `,` 로 나누고 끝의 「와」「과」를 뗀 낱말을 앞에서부터 본다. 맞는 것이 없으면 첫 글자를 쓴다.
/// 한 글자 낱말(「차」「나」「집」「책」「돈」「티」)은 낱말 전체가 같을 때만, 나머지는 낱말이 그 말로 시작하면 맞는다.
pub fn star_icon(name: &str) -> Option<Icon> {
    const WORDS: &[(Icon, &[&str])] = &[
        (Icon::Cup, &["차", "티", "커피", "카페", "음료", "티블렌딩"]),
        (Icon::Horn, &["마케팅", "홍보", "광고"]),
        (Icon::Chip, &["개발", "코딩", "AI"]),
        (Icon::Travel, &["장소", "여행"]),
        (Icon::Pot, &["요리", "식단", "음식"]),
        (Icon::Person, &["나"]),
        (Icon::Home, &["집", "가족", "살림"]),
        (Icon::Book, &["배움", "공부", "독서", "책"]),
        (Icon::Paw, &["반려", "강아지", "고양이"]),
        (Icon::Wallet, &["돈", "회계", "재무"]),
        (Icon::Heart, &["건강", "운동"]),
        (Icon::Camera, &["사진"]),
        (Icon::Edit, &["글쓰기", "원고"]),
        (Icon::Car, &["자동차"]),
    ];
    name.split(|c: char| c.is_whitespace() || matches!(c, '&' | '/' | ',')).filter(|t| !t.is_empty()).find_map(|t| {
        let bare = t.strip_suffix('와').or_else(|| t.strip_suffix('과')).filter(|b| !b.is_empty()).unwrap_or(t);
        WORDS
            .iter()
            .find(|(_, words)| words.iter().any(|w| bare == *w || (w.chars().count() > 1 && *w != "AI" && bare.starts_with(w))))
            .map(|(i, _)| *i)
    })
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
    fn star_names_pick_a_drawing_and_the_rest_keep_the_letter() {
        for (name, icon) in [
            ("차와 F&B", Some(Icon::Cup)),
            ("마케팅 일", Some(Icon::Horn)),
            ("개발과 AI", Some(Icon::Chip)),
            ("장소와 여행", Some(Icon::Travel)),
            ("요리와 식단", Some(Icon::Pot)),
            ("나", Some(Icon::Person)),
            ("집과 가족", Some(Icon::Home)),
            ("배움", Some(Icon::Book)),
            ("일 공부", Some(Icon::Book)),
            ("차량 정비", None),
            ("나눔", None),
            ("정원", None),
        ] {
            assert_eq!(star_icon(name), icon, "{name}");
        }
    }

    #[test]
    fn every_icon_and_badge_is_in_the_approved_set() {
        let ids: Vec<&str> = SPRITE_FILE.split("<symbol id=\"").skip(1).filter_map(|s| s.split('"').next()).collect();
        assert_eq!(
            ids.len(),
            46,
            "승인한 한 벌 33개, 별 그림 7개, 연결 그림 2개(12/27 시안), 휴지통 1개(12/28), 복사 1개(12/28 기억), 폴더와 핀(12/29 프로젝트와 사람 시안)"
        );
        for i in Icon::ALL {
            assert!(ids.contains(&i.id()), "{}", i.id());
            // 머리말 주석 안에 든 것은 화면 한 벌에서 빠진다
            assert!(SPRITE.contains(&format!("<symbol id=\"{}\"", i.id())), "화면 한 벌에 없음: {}", i.id());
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
