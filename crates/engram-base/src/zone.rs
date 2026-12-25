//! 일정의 시간대와 보는 기기의 시간대.
//!
//! 일정의 날짜·시각은 시간대 없는 벽시계 값이고, 일정의 `tz`(IANA 이름, 056)는 그 벽시계가 어느 곳의 것인지 알려 준다.
//! 값이 없으면 집 시간대(`HOME`)다. 이 서버에는 시간대 자료가 없어 시각을 바꿔 계산하지 않는다.
//! 다른 곳의 시각으로 바꿔 보여 주는 일은 브라우저(`zone.js`)가, 이름이 맞는지는 Postgres(`core.as_tz`)가 한다.
//!
//! 기기는 `ez` 쿠키(`zone.js` 가 심는다)로 자기 시간대 이름과 지금 UTC 와의 차이(분)를 알려 준다.
//! 차이는 화면의 「오늘」과 기록 시각에(`date::here`), 이름은 집이 아닌 곳에서 일정 시각 옆에 그곳 시각을 곁들이는 데 쓴다.

use std::cell::RefCell;

use crate::date;

/// `core.tz()` 와 같다.
pub const HOME: &str = "Asia/Seoul";
const HOME_WORD: &str = "서울";
const NAME_MAX: usize = 64;

/// 고르는 칸에 내놓는 곳. 여기 없는 이름도 Postgres 가 알면 받는다(기기가 알려 준 이름).
pub const ZONES: [(&str, &str); 30] = [
    ("Asia/Tokyo", "도쿄"),
    ("Asia/Shanghai", "상하이"),
    ("Asia/Hong_Kong", "홍콩"),
    ("Asia/Taipei", "타이베이"),
    ("Asia/Manila", "마닐라"),
    ("Asia/Singapore", "싱가포르"),
    ("Asia/Bangkok", "방콕"),
    ("Asia/Ho_Chi_Minh", "호찌민"),
    ("Asia/Jakarta", "자카르타"),
    ("Asia/Kolkata", "인도"),
    ("Asia/Dubai", "두바이"),
    ("Europe/Istanbul", "이스탄불"),
    ("Europe/London", "런던"),
    ("Europe/Lisbon", "리스본"),
    ("Europe/Paris", "파리"),
    ("Europe/Madrid", "마드리드"),
    ("Europe/Berlin", "베를린"),
    ("Europe/Rome", "로마"),
    ("America/New_York", "뉴욕"),
    ("America/Toronto", "토론토"),
    ("America/Chicago", "시카고"),
    ("America/Mexico_City", "멕시코시티"),
    ("America/Denver", "덴버"),
    ("America/Los_Angeles", "로스앤젤레스"),
    ("America/Vancouver", "밴쿠버"),
    ("America/Sao_Paulo", "상파울루"),
    ("Pacific/Honolulu", "호놀룰루"),
    ("Pacific/Guam", "괌"),
    ("Australia/Sydney", "시드니"),
    ("Pacific/Auckland", "오클랜드"),
];

/// `Area/City` 또는 `Area/Region/City` 모양인가(`core.as_tz` 의 정규식과 같다). 실제로 있는 이름인지는 Postgres 가 본다.
pub fn shaped(name: &str) -> bool {
    let mut parts = name.split('/');
    let area = parts.next().unwrap_or("");
    let rest: Vec<&str> = parts.collect();
    name.len() <= NAME_MAX
        && !area.is_empty()
        && area.bytes().all(|b| b.is_ascii_alphabetic() || b == b'_')
        && (1..=2).contains(&rest.len())
        && rest.iter().all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_alphanumeric() || b"_+-".contains(&b)))
}

/// 사람이 읽는 이름. 목록에 없으면 이름의 끝 마디다(`America/Argentina/Buenos_Aires` → `Buenos Aires`).
pub fn word(name: &str) -> String {
    if name == HOME {
        return HOME_WORD.to_owned();
    }
    match ZONES.iter().find(|z| z.0 == name) {
        Some(z) => z.1.to_owned(),
        None => name.rsplit('/').next().unwrap_or(name).replace('_', " "),
    }
}

thread_local! {
    /// 이 요청을 보낸 기기의 시간대 이름. 요청마다 스레드가 새로 생겨 다른 요청에 남지 않는다.
    static DEVICE: RefCell<Option<String>> = const { RefCell::new(None) };
}

/// `Cookie` 머리의 `ez=<이름>~<분>`. 모양이 어긋나면 없는 것으로 본다(KST).
fn parse(cookie: &str) -> Option<(String, i64)> {
    let v = cookie.split(';').find_map(|p| p.trim().strip_prefix("ez="))?;
    let (name, east) = v.split_once('~')?;
    let east = east.parse::<i64>().ok().filter(|m| (-720..=840).contains(m) && east.len() <= 4)?;
    shaped(name).then(|| (name.to_owned(), east))
}

/// 요청을 받을 때 한 번 부른다.
pub fn set_device(cookie: Option<&str>) {
    let got = cookie.and_then(parse);
    date::set_here(got.as_ref().map(|g| g.1 * 60));
    DEVICE.with(|d| *d.borrow_mut() = got.map(|g| g.0));
}

/// 기기가 집 시간대가 아닌 곳에 있으면 그 시간대 이름.
pub fn away() -> Option<String> {
    DEVICE.with(|d| d.borrow().clone()).filter(|z| z != HOME)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        for ok in ["Asia/Seoul", "America/Argentina/Buenos_Aires", "Etc/GMT+9", "America/Port-au-Prince"] {
            assert!(shaped(ok), "{ok}");
        }
        for bad in [
            "",
            "UTC",
            "Asia/",
            "/Seoul",
            "Asia/Seoul/",
            "A/B/C/D",
            "Asia/Se oul",
            "Asia/서울",
            "Asia/Seoul;x",
            "As1a/Seoul",
            &"A/".repeat(40),
        ] {
            assert!(!shaped(bad), "{bad}");
        }
        assert!(ZONES.iter().all(|z| shaped(z.0) && z.0 != HOME));
        assert_eq!(
            (word(HOME), word("Europe/Paris"), word("America/Argentina/Buenos_Aires")),
            ("서울".into(), "파리".into(), "Buenos Aires".into())
        );
    }

    #[test]
    fn cookie() {
        assert_eq!(parse("a=1; ez=America/Los_Angeles~-480; b=2"), Some(("America/Los_Angeles".to_owned(), -480)));
        assert_eq!(parse("ez=Asia/Kolkata~330"), Some(("Asia/Kolkata".to_owned(), 330)));
        for bad in [
            "",
            "ez=",
            "ez=Asia/Seoul",
            "ez=Asia/Seoul~",
            "ez=Asia/Seoul~x",
            "ez=Asia/Seoul~900",
            "ez=Asia/Seoul~-721",
            "ez=<b>~0",
            "xez=Asia/Seoul~540",
        ] {
            assert_eq!(parse(bad), None, "{bad}");
        }
        // 기기가 알려 주면 그 시간대의 오늘, 아니면 KST 다. 집 시간대는 「다른 곳」이 아니다
        set_device(Some("ez=America/Los_Angeles~-480"));
        assert_eq!((away().as_deref(), date::here_secs()), (Some("America/Los_Angeles"), -8 * 3600));
        set_device(Some("ez=Asia/Seoul~540"));
        assert_eq!((away(), date::here_secs()), (None, 9 * 3600));
        set_device(None);
        assert_eq!((away(), date::here_secs()), (None, date::KST_SECS));
    }
}
