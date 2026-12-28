//! 옛 화면에서 여는 것(`/old`). 새 화면에 아직 없는 기능을 옛 화면의 그 화면으로 잇는다. 위 막대의 「옛 화면」이 여기로 온다.
//! 옛 화면 주소는 설정(`[web] old_url`)에서만 온다. 기본 주소(443)를 새 화면으로 돌리거나 다시 옛 화면으로 되돌릴 때는
//! 그 값만 바꾸면 이 목록과 거절 페이지의 「옛 화면에서 열기」가 함께 따라간다. 값이 없으면 이 화면은 없는 주소다.
//! 기능을 새 화면으로 옮기면 [`SCREENS`] 에서 그 줄을 지운다.

use crate::Web;
use crate::doc::{Doc, Group, Kind, Row, Section, Style, Tab, You};
use crate::guard::Caller;
use crate::role;
use crate::words;

pub const PATH: &str = "/old";

/// (옛 화면 주소, 이름, 거기서 하는 일). 차례는 옮길 차례(기본 주소를 돌리기 전에 채울 매일 쓰는 것 다음에 회계와 원고)가 아니라
/// 자주 여는 차례다.
pub const SCREENS: &[(&str, &str, &str)] = &[
    ("/notes", "노트", "노트 목록과 거르기, 틀 관리, 파일 가져오기, 끊긴 링크, 태그 한꺼번에 붙이기와 비슷한 이름"),
    ("/ledger/accounts", "회계", "계정, 개인/사업, 시작 세트"),
    ("/write", "원고", "자료집, 이어 보기, 스냅샷, 휴지통, 찾아 바꾸기, 진행표, 봇 제안"),
    ("/status", "시스템", "백업, 복원 점검, 예약 작업"),
    ("/", "옛 화면 처음", "대시보드"),
];

/// 옛 화면의 한 화면 주소. 설정 값 끝의 `/` 는 뗀다.
pub fn href(old: &str, path: &str) -> String {
    format!("{}{path}", old.trim_end_matches('/'))
}

pub fn load(web: &Web, who: &Caller) -> Doc {
    let Some(old) = web.cfg.old_url.as_deref() else { return Doc::fail(404, "not_found", None) };
    let rows = SCREENS
        .iter()
        .map(|(path, title, does)| {
            let mut r = Row::new(Kind::Screen, *title);
            r.href = Some(href(old, path));
            r.meta = vec![(*does).to_owned()];
            r
        })
        .collect();
    let mut d = Doc::page(PATH, words::OLD_TITLE, Tab::Old, You::of(who));
    d.blocks.push(crate::doc::Block::Section(Section {
        role: role::OLD,
        title: words::OLD_TITLE,
        note: None,
        style: Style::List,
        groups: vec![Group { label: None, rows }],
        empty: "",
        more: 0,
        next: None,
        more_href: None,
    }));
    d
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_follow_the_configured_address() {
        assert_eq!(href("https://mac.example/", "/ledger"), "https://mac.example/ledger");
        assert_eq!(href("https://mac.example:8774", "/"), "https://mac.example:8774/");
        assert!(
            SCREENS.iter().any(|s| s.0 == "/ledger/accounts") && SCREENS.iter().any(|s| s.0 == "/write"),
            "회계 계정과 원고는 아직 옛 화면"
        );
    }
}
