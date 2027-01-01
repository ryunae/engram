//! 들어가는 문 옮기기: 홈 화면 앱(manifest, 아이콘), 옛 화면이 남긴 오프라인 저장 지우기, 일정 구독, 연 기록, 옛 화면에서 여는 것.
//! 옛 화면과 같은 DB 를 함께 쓰며 나란히 도는 동안, 그리고 기본 주소(443)를 돌리거나 되돌려도 깨지지 않아야 한다.

mod common;

use std::sync::{Arc, Mutex};

use common::*;
use engram_testkit::fake::{Fake, Reply};
use engram_testkit::http::{Resp, request};
use serde_json::{Value, json};

fn get(port: u16, path: &str, headers: &[(&str, &str)]) -> Resp {
    request(port, "GET", path, None, headers)
}

fn opens(s: &Site) -> String {
    std::fs::read_to_string(s.state_dir().join("web-opens.tsv")).unwrap_or_default()
}

#[test]
fn home_screen_app_has_its_own_name_and_icons() {
    let (api, _) = fake_api(200);
    let s = site(&api.url(), "");
    let m = get(s.local, "/manifest.webmanifest", &[]);
    assert_eq!(m.status, 200);
    assert_eq!(m.header("Content-Type"), Some("application/manifest+json"));
    let v: Value = m.json();
    assert_eq!(v["short_name"], "새 엔그램", "옛 화면 앱(Engram)과 다른 이름");
    assert_eq!((v["start_url"].as_str(), v["scope"].as_str(), v["display"].as_str()), (Some("/now"), Some("/"), Some("standalone")));
    let icons = v["icons"].as_array().unwrap();
    assert!(icons.iter().any(|i| i["purpose"] == "maskable"));
    for i in icons {
        let src = i["src"].as_str().unwrap();
        assert!(src.starts_with("/assets/icons/") && src.contains("?v="), "{src}");
        let r = get(s.local, src, &[]);
        assert_eq!((r.status, r.header("Content-Type")), (200, Some("image/png")), "{src}");
        assert!(r.body.starts_with(b"\x89PNG"), "{src}");
    }
    // 홈 화면에 둘 때 기기가 맨 위 주소에서 찾는 아이콘
    for p in ["/apple-touch-icon.png", "/apple-touch-icon-precomposed.png", "/favicon.ico"] {
        let r = get(s.served, p, &served_headers());
        assert_eq!((r.status, r.header("Content-Type")), (200, Some("image/png")), "{p}");
    }
    let page = get(s.served, "/now", &served_headers());
    let html = page.text();
    assert!(html.contains("rel=\"manifest\" href=\"/manifest.webmanifest\""));
    assert!(html.contains("rel=\"apple-touch-icon\" href=\"/assets/icons/apple-touch-icon.png?v="));
    assert!(html.contains("name=\"apple-mobile-web-app-title\" content=\"새 엔그램\""));
    assert!(page.header("Content-Security-Policy").unwrap().contains("manifest-src 'self'"));
}

#[test]
fn sw_clears_what_the_old_screen_left_and_takes_over_nothing() {
    let (api, _) = fake_api(200);
    let s = site(&api.url(), "");
    let r = get(s.served, "/sw.js", &served_headers());
    assert_eq!(
        (r.status, r.header("Content-Type"), r.header("Cache-Control")),
        (200, Some("text/javascript; charset=utf-8"), Some("no-cache"))
    );
    let js = r.text();
    assert!(js.contains("unregister()") && js.contains("caches.delete") && !js.contains("\"fetch\""));
    // 새 화면의 쪽은 저장을 등록하지 않는다
    assert!(!get(s.served, "/now", &served_headers()).text().contains("serviceWorker"));
}

/// 가짜 API 가 받은 (주소, Authorization).
type Seen = Arc<Mutex<Vec<(String, Option<String>)>>>;

/// 오늘(2026-12-28)이 든 구간에만 일정 하나가 있는 가짜 API. 받은 주소와 토큰을 적는다.
fn period_api() -> (Fake, Seen) {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = seen.clone();
    let fake = Fake::start(move |r| {
        log.lock().unwrap().push((r.path.clone(), r.header("Authorization").map(str::to_owned)));
        let q = r.path.split_once('?').map_or("", |x| x.1).to_owned();
        let (from, to) =
            q.split_once('&').map(|(a, b)| (a.trim_start_matches("from=").to_owned(), b.trim_start_matches("to=").to_owned()))?;
        let has = from.as_str() <= "2026-12-28" && "2026-12-28" <= to.as_str();
        let events = if has {
            json!([{"id": 401, "title": "팀 회의", "day": "2026-12-28", "starts_at": "10:00:00", "ends_at": "11:00:00"}])
        } else {
            json!([])
        };
        Some(Reply::json(200, &json!({"from": from, "to": to, "today": "2026-12-28", "events": events})))
    });
    (fake, seen)
}

#[test]
fn calendar_feed_is_served_on_the_same_path() {
    let (api, seen) = period_api();
    let s = site(&api.url(), "");
    let r = get(s.served, "/calendar.ics", &served_headers());
    assert_eq!(r.status, 200, "{}", r.text());
    assert_eq!(r.header("Content-Type"), Some("text/calendar; charset=utf-8"));
    assert_eq!(r.header("Cache-Control"), Some("no-store"));
    assert_eq!(r.header("Content-Disposition"), Some("inline; filename=\"engram.ics\""));
    let text = r.text();
    assert!(text.starts_with("BEGIN:VCALENDAR\r\n") && text.ends_with("END:VCALENDAR\r\n"));
    assert_eq!(text.matches("BEGIN:VEVENT").count(), 1, "{text}");
    assert!(text.contains("DTSTART;TZID=Asia/Seoul:20261228T100000\r\n") && text.contains("SUMMARY:팀 회의\r\n"), "{text}");
    // 아홉 구간을 /period 로만 읽고, 사람 기기는 주인 토큰으로 읽는다
    let got = seen.lock().unwrap().clone();
    assert_eq!(got.len(), 9);
    assert!(got.iter().all(|(p, t)| p.starts_with("/period?from=") && t.as_deref() == Some(&format!("Bearer {OWNER_TOKEN}")[..])));
    // 다른 화면과 같은 문을 지난다
    assert_eq!(get(s.local, "/calendar.ics", &[("Host", "evil.example")]).status, 403);
    assert_eq!(request(s.local, "POST", "/calendar.ics", None, &[]).status, 405, "쓰기는 받지 않는다");
}

#[test]
fn calendar_feed_is_502_when_the_api_is_down() {
    let (api, _) = fake_api(503);
    let s = site(&api.url(), "");
    let r = get(s.local, "/calendar.ics", &[]);
    assert_eq!((r.status, r.text().as_str()), (502, "api"));
}

#[test]
fn opens_are_written_like_the_old_screen() {
    let (api, _) = fake_api(200);
    let s = site(&api.url(), "");
    assert_eq!(get(s.local, "/seen?p=%2Fnow", &[("X-Engram-Seen", "load")]).status, 204);
    let mut h = served_headers();
    h.push(("X-Engram-Seen", "back"));
    assert_eq!(get(s.served, "/seen?p=%2Fitems%2F7%3Fedit%3D1", &h).status, 204);
    let text = opens(&s);
    let lines: Vec<Vec<&str>> = text.lines().map(|l| l.split('\t').collect()).collect();
    assert_eq!(lines.len(), 2, "{text}");
    assert_eq!(&lines[0][1..], ["local", "127.0.0.1", "load", "/now"]);
    assert_eq!(&lines[1][1..], ["tailnet", PEER.as_str(), "back", "/items/7"]);
    assert_eq!(lines[0][0], "2026-12-28T13:20:00+09:00", "화면 시간대의 RFC 3339");

    // 머리가 없거나 틀린 것, 이상한 주소, 봇(토큰)은 적지 않는다. 답은 늘 204 다
    let bot = format!("Bearer {BOT_TOKEN}");
    for (path, headers) in [
        ("/seen?p=%2Fnow", vec![]),
        ("/seen?p=%2Fnow", vec![("X-Engram-Seen", "poll")]),
        ("/seen?p=now", vec![("X-Engram-Seen", "load")]),
        ("/seen", vec![("X-Engram-Seen", "load")]),
        ("/seen?p=%2Fnow", vec![("X-Engram-Seen", "load"), ("Authorization", bot.as_str())]),
    ] {
        assert_eq!(get(s.local, path, &headers).status, 204, "{path} {headers:?}");
    }
    assert_eq!(opens(&s).lines().count(), 2, "{}", opens(&s));
    // 화면의 스크립트가 보낸다
    let js = get(s.local, "/assets/web.js", &[]).text();
    assert!(js.contains("\"/seen?p=\"") && js.contains("X-Engram-Seen") && js.contains("visibilitychange"));
}

#[test]
fn old_screen_list_follows_the_configured_address() {
    let (api, _) = fake_api(200);
    let s = site(&api.url(), "");
    let html = get(s.served, "/old", &served_headers()).text();
    assert!(html.contains("data-role=\"old\" aria-current=\"page\""), "위 막대의 「옛 화면」이 이 화면");
    assert!(html.contains("href=\"/old\""));
    for p in ["/write", "/notes", "/status"] {
        assert!(html.contains(&format!("href=\"https://old.example:8769{p}\"")), "{p}");
    }
    // 할 일 다 보기와 일정(되풀이 일정 이 날만 바꾸기, 할 일 달기까지), 회계 계정은 새 화면으로 옮겨 목록에서 뺐다
    for p in ["/tasks", "/events", "/ledger/accounts"] {
        assert!(!html.contains(&format!("href=\"https://old.example:8769{p}\"")), "{p}");
    }
    let v: Value = get(s.local, "/old.json", &[]).json();
    let rows: Vec<&Value> = v["blocks"][0]["groups"][0]["rows"].as_array().unwrap().iter().collect();
    assert!(rows.iter().all(|r| r["kind"] == "screen"));
    assert!(rows.iter().any(|r| r["title"] == "원고" && r["href"] == "https://old.example:8769/write"));
    assert!(!rows.iter().any(|r| r["title"] == "회계"));
    assert!(get(s.local, "/old.md", &[]).text().contains("[원고](https://old.example:8769/write)"));
    // 다른 쪽 위 막대에서도 이리로 온다
    assert!(get(s.local, "/now", &[]).text().contains("href=\"/old\""));

    // 옛 화면 주소가 없으면(옛 화면을 끈 뒤) 링크도 화면도 없다
    let s = site_with(&api.url(), "", "phone", None);
    assert_eq!(get(s.local, "/old", &[]).status, 404);
    assert!(!get(s.local, "/now", &[]).text().contains("href=\"/old\""));
}

#[test]
fn old_screen_paths_still_point_back_when_missing() {
    // 기본 주소를 돌린 뒤 옛 화면 주소로 들어온 것: 항목은 새 화면 항목으로, 작업판처럼 아직 없는 것은 옛 화면으로
    // (회계는 받은 내역부터 계정까지 모두 새 화면에 있다)
    let (api, _) = fake_api(200);
    let s = site(&api.url(), "");
    let v: Value = get(s.local, "/dev", &[("Accept", "application/json")]).json();
    let go = v["blocks"][0]["go"].as_array().unwrap();
    assert!(go.iter().any(|g| g["go"] == "old" && g["href"] == "https://old.example:8769/dev"), "{go:?}");
    for p in ["/manifest.webmanifest", "/sw.js", "/calendar.ics", "/old", "/seen"] {
        assert_ne!(get(s.local, p, &[]).status, 404, "{p} 는 새 화면 주소");
    }
}

/// 띠 재료만 답하는 가짜 API. `/band` 는 주인 토큰에만 답한다(API 와 같이). 받은 주소와 토큰을 적는다.
fn band_api(band: Value, drift: Value) -> (Fake, Seen) {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = seen.clone();
    let fake = Fake::start(move |r| {
        let auth = r.header("Authorization").map(str::to_owned);
        log.lock().unwrap().push((r.path.clone(), auth.clone()));
        Some(match r.path.as_str() {
            "/band" if auth.as_deref() == Some(&format!("Bearer {OWNER_TOKEN}")[..]) => Reply::json(200, &band),
            "/band" => Reply::json(403, &json!({"error": "token_scope"})),
            "/drift?days=8" => Reply::json(200, &drift),
            _ => Reply::json(404, &json!({"error": "no_route"})),
        })
    });
    (fake, seen)
}

/// 지금부터 `hours` 시간 뒤(UTC, `+00:00`).
fn after(hours: i64) -> String {
    let t = jiff::Timestamp::now().checked_add(jiff::SignedDuration::from_hours(hours)).unwrap();
    t.strftime("%Y-%m-%dT%H:%M:%S+00:00").to_string()
}

/// `data-role="band"` 인 요소의 여는 꼬리표.
fn band_tag(html: &str) -> Option<&str> {
    let at = html.find("data-role=\"band\"")?;
    let start = html[..at].rfind('<')?;
    Some(&html[start..start + html[start..].find('>')?])
}

#[test]
fn band_shows_what_the_old_screen_shows_in_the_same_order() {
    let tokens = json!([
        {"actor": "helper", "expires_at": after(80), "revoked_at": null},
        {"actor": "user", "expires_at": after(24 * 300), "revoked_at": null}
    ]);
    let (api, seen) = band_api(json!({"tokens": tokens, "purge_open_secs": 7_300}), json!({"old_knowledge": 4, "rows": []}));
    let s = site(&api.url(), "");
    let sd = s.state_dir();
    std::fs::write(sd.join("ALERT"), "").unwrap();
    std::fs::write(sd.join("incidents.tsv"), "2026-12-27T10:00:00+09:00\tbackup\tfail\t백업 실패\n").unwrap();

    let page = get(s.served, "/old", &served_headers());
    let html = page.text();
    let tag = band_tag(&html).unwrap_or_else(|| panic!("{html}"));
    // 옛 화면 띠와 같은 줄, 같은 차례(늘 켜 두는 완전 삭제 스위치 줄은 맨 뒤). 띠 글은 첫 줄과 나머지 수다
    let lines =
        ["감시 멈춤 알림", "백업 장애", "토큰 만료 임박 1개", "30일 넘게 수정 안 한 지식 노트 4개", "완전 삭제 스위치 열림 2시간째"];
    assert!(tag.starts_with("<a class=\"band\" href=\"https://old.example:8769/status\""), "{tag}");
    assert!(tag.contains(&format!("data-count=\"{}\"", lines.len())), "{tag}");
    assert!(tag.contains(&format!("title=\"{}\"", lines.join("\n"))), "{tag}");
    assert!(tag.contains(&format!("aria-label=\"시스템 확인 필요: {}\"", lines.join(", "))), "{tag}");
    assert!(html.contains("<b>시스템 확인 필요</b><span>감시 멈춤 알림 외 4건</span>"), "{html}");
    assert!(html.contains("class=\"bandw\" role=\"status\""));
    // 띠 재료는 주인 토큰으로 읽는다
    let owner = format!("Bearer {OWNER_TOKEN}");
    let got = seen.lock().unwrap().clone();
    assert!(got.iter().any(|(p, t)| p == "/band" && t.as_deref() == Some(owner.as_str())), "{got:?}");
    assert!(got.iter().all(|(_, t)| t.as_deref() == Some(owner.as_str())), "{got:?}");

    // 봇과 .md·.json 에는 띠가 없다
    let bot = format!("Bearer {BOT_TOKEN}");
    assert!(band_tag(&get(s.local, "/old", &[("Authorization", &bot)]).text()).is_none());
    assert!(!get(s.local, "/old.md", &[]).text().contains("시스템 확인 필요"));
    assert!(!get(s.local, "/old.json", &[]).text().contains("시스템 확인 필요"));
}

#[test]
fn band_goes_to_the_stale_list_and_stays_plain_without_the_old_screen() {
    let (api, _) = band_api(json!({"tokens": [], "purge_open_secs": null}), json!({"old_knowledge": 2, "rows": []}));
    let s = site(&api.url(), "");
    let tag = band_tag(&get(s.local, "/old", &[]).text()).unwrap().to_owned();
    assert!(tag.contains("href=\"https://old.example:8769/status#stale\""), "보이는 줄이 오래된 지식 노트면 그 목록으로: {tag}");
    assert!(tag.contains("data-count=\"1\"") && !tag.contains("title="), "한 줄이면 마우스 올림 글이 없다: {tag}");

    // 옛 화면 주소가 없으면 누를 데 없는 글이다
    let s = site_with(&api.url(), "", "phone", None);
    let tag = band_tag(&get(s.local, "/find", &[]).text()).unwrap().to_owned();
    assert!(tag.starts_with("<div class=\"band\"") && !tag.contains("href"), "{tag}");

    // 문제가 없으면 띠가 없다
    let (api, _) = band_api(json!({"tokens": [], "purge_open_secs": null}), json!({"rows": []}));
    let s = site(&api.url(), "");
    assert!(band_tag(&get(s.local, "/old", &[]).text()).is_none());
}
