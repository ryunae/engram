//! 새 화면 시험(역할 표시 기준). 글자나 CSS 가 아니라 `data-role`·`data-id`·`data-kind` 와 API 결과, 상태 코드를 본다.
//! 같은 주소의 HTML, .md, .json 이 같은 줄을 내는지, 문 앞 검사와 동작 검사가 서버에서 막는지 본다.

mod common;

use std::collections::BTreeSet;

use common::*;
use engram_testkit::http::{Resp, request};
use engram_testkit::proc::free_port;
use serde_json::Value;

fn get(port: u16, path: &str, headers: &[(&str, &str)]) -> Resp {
    request(port, "GET", path, None, headers)
}

/// HTML 안에서 `data-role="row"` 인 요소의 (id, kind).
fn html_rows(html: &str) -> BTreeSet<(String, String)> {
    let mut out = BTreeSet::new();
    for part in html.split("data-role=\"row\"").skip(1) {
        let tag = &part[..part.find('>').unwrap()];
        let attr = |name: &str| tag.split(&format!("{name}=\"")).nth(1).map(|s| s[..s.find('"').unwrap()].to_owned());
        if let (Some(id), Some(kind)) = (attr("data-id"), attr("data-kind")) {
            out.insert((id, kind));
        }
    }
    out
}

fn json_rows(v: &Value) -> BTreeSet<(String, String)> {
    let mut out = BTreeSet::new();
    for b in v["blocks"].as_array().unwrap() {
        for g in b["groups"].as_array().into_iter().flatten() {
            for r in g["rows"].as_array().unwrap() {
                if let Some(id) = r["id"].as_str() {
                    out.insert((id.to_owned(), r["kind"].as_str().unwrap().to_owned()));
                }
            }
        }
    }
    out
}

/// 문서에 나온 `data-section` 차례.
fn html_sections(html: &str) -> Vec<String> {
    html.split("data-section=\"").skip(1).map(|s| s[..s.find('"').unwrap()].to_owned()).collect()
}

#[test]
fn formats_agree() {
    let (api, _) = fake_api(200);
    let s = site(&api.url(), "");
    let html = get(s.local, "/now", &[("Accept", "text/html")]);
    let md = get(s.local, "/now.md", &[]);
    let js = get(s.local, "/now.json", &[]);
    let neg = get(s.local, "/now", &[("Accept", "application/json")]);
    assert_eq!((html.status, md.status, js.status, neg.status), (200, 200, 200, 200), "{}", html.text());
    assert_eq!(html.header("Content-Type"), Some("text/html; charset=utf-8"));
    assert_eq!(md.header("Content-Type"), Some("text/markdown; charset=utf-8"));
    assert_eq!(js.header("Content-Type"), Some("application/json; charset=utf-8"));
    assert_eq!(neg.header("Content-Type"), Some("application/json; charset=utf-8"));
    assert_eq!(html.header("Vary"), Some("Accept"));

    let html = html.text();
    let v = js.json();
    let rows = json_rows(&v);
    assert_eq!(html_rows(&html), rows, "HTML 과 .json 의 줄이 같아야 함");
    let md = md.text();
    for (id, _) in &rows {
        assert!(md.contains(&format!("#{id}")), ".md 에 #{id} 없음");
    }
    // 구역 차례: 지난 것, (지금 막대), 나를 기다리는 것, 봇이 하는 중, 오늘 안에, 앞으로
    assert_eq!(html_sections(&html), ["past", "waiting", "live", "today", "ahead"]);
    let roles: Vec<&str> = v["blocks"].as_array().unwrap().iter().map(|b| b["role"].as_str().unwrap()).collect();
    assert_eq!(roles, ["section", "nowbar", "score", "section", "section", "section", "section"]);
    let past = html.find("data-section=\"past\"").unwrap();
    let bar = html.find("data-role=\"nowbar\"").unwrap();
    let wait = html.find("data-section=\"waiting\"").unwrap();
    assert!(past < bar && bar < wait, "지금 막대는 지난 것과 기다리는 것 사이");
    assert!(html.contains("rel=\"alternate\" type=\"text/markdown\" href=\"/now.md\""));
    assert!(html.contains("rel=\"alternate\" type=\"application/json\" href=\"/now.json\""));

    // 예시 자료가 맞는 구역에: 지금(13:20) 앞의 것만 지난 것, 뒤의 것은 앞으로
    let section_ids = |name: &str| -> BTreeSet<String> {
        v["blocks"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|b| b["section"] == name)
            .flat_map(|b| b["groups"].as_array().unwrap().iter().flat_map(|g| g["rows"].as_array().unwrap().iter()))
            .filter_map(|r| r["id"].as_str().map(str::to_owned))
            .collect()
    };
    let ids = |l: &[&str]| l.iter().map(|s| (*s).to_owned()).collect::<BTreeSet<_>>();
    assert_eq!(section_ids("past"), ids(&["101", "102", "111", "301", "302", "401", "411"]));
    assert_eq!(section_ids("waiting"), ids(&["501", "502", "503", "504", "505"]));
    // 봇이 하는 중: 10분 안에 쓴 정리 봇 묶음만(개발 봇 묶음은 11:40 에 끝나 한 시간이 지났다)
    assert_eq!(section_ids("live"), ids(&["32"]));
    assert_eq!(section_ids("today"), ids(&["201", "202", "203"]));
    assert_eq!(section_ids("ahead"), ids(&["402", "403", "421", "422", "221", "231", "232", "233", "234", "235"]));
    let ahead = v["blocks"].as_array().unwrap().iter().find(|b| b["section"] == "ahead").unwrap();
    assert_eq!(ahead["more"], 2, "날짜 없는 할 일 7개 가운데 5개만 보이고 2개 더");

    // 봇이 바꾼 것은 봇과 시마다 한 줄. 사람(user)이 바꾼 것, 문서(document), 이미 그 봇의 줄로 보이는 항목(102, 302)은 넣지 않는다
    let past_rows: Vec<&Value> = v["blocks"][0]["groups"].as_array().unwrap().iter().flat_map(|g| g["rows"].as_array().unwrap()).collect();
    let changes: Vec<(&str, &str)> = past_rows
        .iter()
        .filter(|r| r["kind"] == "changes")
        .map(|r| (r["who"]["actor"].as_str().unwrap(), r["meta"][0].as_str().unwrap()))
        .collect();
    assert_eq!(changes, [("helper", "1건 바꿈"), ("claude-code", "1건 바꿈")]);
    // 지난 것은 위로 갈수록 오래된 것
    let today_times: Vec<&str> =
        v["blocks"][0]["groups"][1]["rows"].as_array().unwrap().iter().map(|r| r["time"].as_str().unwrap()).collect();
    let mut sorted = today_times.clone();
    sorted.sort();
    assert_eq!(today_times, sorted);

    // 지금 막대와 기다림 수
    assert_eq!(v["blocks"][1]["time"], "13:20");
    assert_eq!(v["blocks"][1]["date"], "12월 28일 월요일");
    assert_eq!(v["blocks"][1]["waiting"], 5);
    assert_eq!(v["time_zone"], "Asia/Seoul");
    // 지난 날짜·막힘은 표시만이 아니라 내용(flagged, meta)으로도 나간다
    let today_rows = &v["blocks"][5]["groups"][0]["rows"];
    let flagged: BTreeSet<&str> =
        today_rows.as_array().unwrap().iter().filter(|r| r["flagged"] == true).map(|r| r["id"].as_str().unwrap()).collect();
    assert_eq!(flagged, ["202", "203"].into());
    assert!(html.contains("4일 지남"));
}

#[test]
fn actions_are_listed_with_who_and_humans_only_on_server() {
    let (api, _) = fake_api(200);
    let s = site(&api.url(), "");
    let v = get(s.local, "/now.json", &[]).json();
    let accept = v["actions"].as_array().unwrap().iter().find(|a| a["name"] == "accept").unwrap();
    assert_eq!(accept["who"], serde_json::json!(["human"]));
    assert_eq!(accept["path"], "/proposals/{id}/accept");
    assert_eq!(accept["ready"], true);
    assert!(get(s.local, "/now.md", &[]).text().contains("| accept | POST | `/proposals/{id}/accept` | 사람만 | true |"));
    // 줄의 동작은 채운 경로와 누가 하는지를 싣는다
    let waiting = v["blocks"].as_array().unwrap().iter().find(|b| b["section"] == "waiting").unwrap();
    let first = &waiting["groups"][0]["rows"][0];
    assert_eq!(first["actions"][0]["path"], format!("/proposals/{}/accept", first["id"].as_str().unwrap()));
    let html = get(s.served, "/now", &served_headers()).text();
    assert!(html.contains("data-action=\"accept\""));

    let bot = format!("Bearer {BOT_TOKEN}");
    let j = [("Accept", "application/json")];
    // 봇 토큰은 사람만인 동작을 못 한다(처리기가 있든 없든 먼저 막는다)
    for path in ["/proposals/501/accept", "/proposals/501/reject", "/proposals/501/later", "/bots/x/trust", "/modules/ledger"] {
        let r = request(s.local, "POST", path, None, &[("Authorization", &bot), j[0]]);
        assert_eq!((r.status, r.json()["error"].as_str()), (403, Some("human_only")), "{path}");
    }
    // 봇 토큰을 serve 문으로 보내도 같다
    let mut h = served_headers();
    h.push(("Authorization", &bot));
    h.push(j[0]);
    assert_eq!(request(s.served, "POST", "/proposals/501/accept", None, &h).status, 403);
    // 사람 기기(serve 문, human_devices)는 이 화면이 낸 양식으로만(Origin 이 이 문과 같아야). 받아들이기는 읽은 판(v)이 있어야 한다
    let served_origin = |origin: Option<&'static str>| {
        let mut h = served_headers();
        h.extend(origin.map(|o| ("Origin", o)));
        h.push(j[0]);
        h
    };
    let r = request(s.served, "POST", "/proposals/501/accept", None, &served_origin(Some("https://mac.example:8769")));
    assert_eq!((r.status, r.json()["error"].as_str()), (400, Some("bad_form")));
    let r = request(s.served, "POST", "/bots/x/trust", None, &served_origin(Some("https://mac.example:8769")));
    assert_eq!((r.status, r.json()["error"].as_str()), (501, Some("not_built")));
    let r = request(s.served, "POST", "/proposals/501/accept", None, &served_origin(None));
    assert_eq!((r.status, r.json()["error"].as_str()), (403, Some("bad_origin")));
    let r = request(s.served, "POST", "/proposals/501/accept", None, &served_origin(Some("https://mac.example:1")));
    assert_eq!(r.status, 403, "다른 포트에서 꾸민 양식");
    // 사람 쪽은 제안하기(봇만)를 못 한다
    let r = request(s.served, "POST", "/proposals", None, &served_origin(Some("https://mac.example:8769")));
    assert_eq!((r.status, r.json()["error"].as_str()), (403, Some("bot_only")));
    // 이 맥 안에서 토큰 없이 온 것은 같은 출처여도 보기만이다(이 맥의 봇과 가를 수 없다)
    let origin = format!("http://127.0.0.1:{}", s.local);
    for path in ["/tasks/201/done", "/items", "/proposals/501/accept"] {
        let r = request(s.local, "POST", path, None, &[("Origin", &origin), j[0]]);
        assert_eq!((r.status, r.json()["error"].as_str()), (403, Some("local_read_only")), "{path}");
    }
    // 사람 기기 목록에 없는 기기는 보기만
    let other = site_as(&api.url(), "", "botbox");
    let r = request(other.served, "POST", "/tasks/201/done", None, &served_origin(Some("https://mac.example:8769")));
    assert_eq!((r.status, r.json()["error"].as_str()), (403, Some("device_read_only")));
    // 아직 없는 동작의 화면 답(HTML)은 옛 화면으로 잇는다
    let mut h = served_origin(Some("https://mac.example:8769"));
    h.pop();
    h.push(("Accept", "text/html"));
    let r = request(s.served, "POST", "/bots/x/trust", None, &h);
    assert_eq!(r.status, 501);
    assert!(r.text().contains("href=\"https://old.example:8769\""));
    // 없는 방법은 405
    assert_eq!(request(s.local, "GET", "/proposals/501/accept", None, &[]).status, 405);
}

#[test]
fn doors_check_host_origin_proxy_and_token() {
    let (api, seen) = fake_api(200);
    let tmp = engram_testkit::Tmp::new("web-owner");
    std::fs::write(tmp.join("user"), format!("{OWNER_TOKEN}\n")).unwrap();
    let s = site(&api.url(), &format!("token_dir = \"{}\"", tmp.path().display()));
    let j = ("Accept", "application/json");
    let code = |r: Resp| (r.status, r.json()["error"].as_str().map(str::to_owned));
    assert_eq!(code(get(s.local, "/now", &[("Host", "evil.example"), j])), (403, Some("bad_host".into())));
    assert_eq!(code(get(s.local, "/now", &[("Origin", "https://evil.example"), j])), (403, Some("bad_origin".into())));
    assert_eq!(code(get(s.local, "/now", &[("X-Forwarded-For", PEER.as_str()), j])), (403, Some("proxied_local".into())));
    assert_eq!(code(get(s.local, "/now", &[("Authorization", "Bearer nope"), j])), (401, Some("bad_token".into())));
    // serve 문: 앞문 머리글이 맞아야, Host 는 설정의 이름만
    assert_eq!(code(get(s.served, "/now", &[j])), (403, Some("bad_host".into())));
    assert_eq!(code(get(s.served, "/now", &[("Host", "mac.example:8769"), j])), (403, Some("not_served".into())));
    let mut h = served_headers();
    h.push(j);
    assert_eq!(get(s.served, "/now", &h).status, 200);

    // 누가 부르는지에 따라 API 토큰: 이 맥 안과 사람 기기는 주인 토큰, 확인 못 한 기기는 없이, 봇은 받은 것 그대로
    let other = site_as(&api.url(), &format!("token_dir = \"{}\"", tmp.path().display()), "botbox");
    seen.lock().unwrap().clear();
    assert_eq!(get(s.local, "/now.json", &[]).status, 200);
    assert_eq!(get(s.served, "/now.json", &served_headers()).status, 200);
    assert_eq!(get(other.served, "/now.json", &served_headers()).status, 200);
    let bot = format!("Bearer {BOT_TOKEN}");
    assert_eq!(get(s.local, "/now.json", &[("Authorization", &bot)]).status, 200);
    let got: Vec<Option<String>> = seen.lock().unwrap().iter().map(|(_, a)| a.clone()).collect();
    assert_eq!(got.len(), 24, "화면 하나에 API 여섯 번");
    let owner = format!("Bearer {OWNER_TOKEN}");
    assert!(got[..12].iter().all(|a| a.as_deref() == Some(owner.as_str())), "{got:?}");
    assert!(got[12..18].iter().all(Option::is_none), "{got:?}");
    assert!(got[18..].iter().all(|a| a.as_deref() == Some(bot.as_str())), "{got:?}");
}

#[test]
fn page_says_who_you_are_and_hides_writes_for_read_only() {
    let (api, _) = fake_api(200);
    let s = site(&api.url(), "");
    // 사람 기기: 입력 칸과 끝내기 단추가 있다
    let v = get(s.served, "/now.json", &served_headers()).json();
    assert_eq!(v["you"], serde_json::json!({"as": "human", "can_write": true, "read_only": null, "note": null}));
    let html = get(s.served, "/now", &served_headers()).text();
    assert!(html.contains("data-role=\"capture\"") && html.contains("name=\"text\"") && html.contains("name=\"key\""));
    assert!(html.contains("data-action=\"task_done\"") && html.contains("data-action=\"task_drop\""));
    // 끝내기는 읽은 판을 함께 보낸다(.json 의 fields 와 같은 값)
    let today = v["blocks"].as_array().unwrap().iter().find(|b| b["section"] == "today").unwrap();
    let row = today["groups"][0]["rows"].as_array().unwrap().iter().find(|r| r["id"] == "201").unwrap();
    assert_eq!(row["actions"][0]["name"], "task_done");
    assert_eq!(row["actions"][0]["fields"], serde_json::json!({"v": "3"}));
    assert!(html.contains("action=\"/tasks/201/done\"><input type=\"hidden\" name=\"v\" value=\"3\">"));
    // 이 맥 안(토큰 없이): 보기만 띠, 쓰는 단추 없음. .json 은 동작을 그대로 싣는다(봇이 사람에게 부탁할 수 있게)
    let html = get(s.local, "/now", &[]).text();
    assert!(html.contains("data-read-only=\"local_read_only\""));
    assert!(!html.contains("name=\"text\"") && !html.contains("data-action=\"task_done\"") && !html.contains("data-action=\"accept\""));
    let v = get(s.local, "/now.json", &[]).json();
    assert_eq!((v["you"]["as"].as_str(), v["you"]["can_write"].as_bool()), (Some("local"), Some(false)));
    assert!(get(s.local, "/now.md", &[]).text().contains("(local_read_only)"));
    // 목록에 없는 기기: 까닭(not_listed)까지
    let other = site_as(&api.url(), "", "botbox");
    let html = get(other.served, "/now", &served_headers()).text();
    assert!(html.contains("data-read-only=\"device_read_only\"") && html.contains("(not_listed)"));
    // tailscale 이 답하지 않으면 그 까닭
    let broken = site_as(&api.url(), "", "nobody");
    assert_eq!(get(broken.served, "/now.json", &served_headers()).json()["you"]["note"], "whois_exit");
}

#[test]
fn api_failures_show_a_warning_in_every_format() {
    // 닿지 않는 API
    let s = site(&format!("http://127.0.0.1:{}", free_port()), "");
    let r = get(s.local, "/now", &[]);
    assert_eq!(r.status, 503);
    let html = r.text();
    assert!(html.contains("data-role=\"fail\"") && html.contains("data-code=\"api_down\"") && html.contains("role=\"alert\""));
    assert!(html.contains("href=\"#i-warn\""), "경고는 색만이 아니라 경고 아이콘도");
    assert_eq!(get(s.local, "/now.json", &[]).json()["error"], "api_down");
    assert!(get(s.local, "/now.md", &[]).text().contains("(api_down)"));
    // API 가 토큰을 거절하면 그 코드 그대로
    let (api, _) = fake_api(401);
    let s = site(&api.url(), "");
    let bot = format!("Bearer {BOT_TOKEN}");
    let r = get(s.local, "/now.json", &[("Authorization", &bot)]);
    assert_eq!((r.status, r.json()["error"].as_str()), (401, Some("bad_token")));
    let (api, _) = fake_api(403);
    let s = site(&api.url(), "");
    let r = get(s.local, "/now.json", &[("Authorization", &bot)]);
    assert_eq!((r.status, r.json()["error"].as_str()), (403, Some("token_scope")));
}

#[test]
fn pages_keep_the_security_rules() {
    let (api, _) = fake_api(200);
    let s = site(&api.url(), "");
    let r = get(s.local, "/now", &[]);
    let csp = r.header("Content-Security-Policy").unwrap();
    assert!(csp.contains("script-src 'self'") && csp.contains("style-src 'self'") && csp.contains("frame-ancestors 'none'"));
    assert!(!csp.contains("unsafe"));
    assert_eq!(r.header("X-Content-Type-Options"), Some("nosniff"));
    assert_eq!(r.header("Cache-Control"), Some("no-store"));
    // no-referrer 면 브라우저가 같은 곳의 양식·htmx POST 에 Origin: null 을 붙여 쓰기가 모두 막힌다
    assert_eq!(r.header("Referrer-Policy"), Some("same-origin"));
    let html = r.text();
    assert!(!html.contains(" style="), "인라인 style 속성 금지");
    for tag in html.split("<script").skip(1) {
        assert!(tag.trim_start().starts_with("src="), "인라인 스크립트 금지: {}", &tag[..40.min(tag.len())]);
    }
    for attr in [" onclick=", " onload=", "hx-on", "javascript:"] {
        assert!(!html.contains(attr), "{attr}");
    }
    // 화면 글자는 키보드 글자만(가운뎃점, 말줄임표, 화살표, 굽은 따옴표 없음)
    for page in [html.as_str(), &get(s.local, "/now.md", &[]).text(), &get(s.local, "/llms.txt", &[]).text()] {
        let odd: Vec<char> = page.chars().filter(|c| !(c.is_ascii() || ('가'..='힣').contains(c))).collect();
        assert!(odd.is_empty(), "키보드 밖 글자 {odd:?}");
    }
    // 뿌리는 지금으로, 없는 주소는 404 페이지
    let r = get(s.local, "/", &[]);
    assert_eq!((r.status, r.header("Location")), (303, Some("/now")));
    // 제안 목록 주소는 따로 없어 「지금」의 기다리는 것으로(예전에는 POST 만 있어 405 였다)
    let r = get(s.local, "/proposals", &[]);
    assert_eq!((r.status, r.header("Location")), (303, Some("/now#waiting")));
    let r = get(s.local, "/proposals", &[("Accept", "application/json")]);
    assert_eq!((r.status, r.header("Location")), (303, Some("/now.json")));
    assert_eq!(get(s.local, "/proposals.md", &[]).header("Location"), Some("/now.md"));
    let r = get(s.local, "/nope", &[("Accept", "application/json")]);
    assert_eq!((r.status, r.json()["error"].as_str()), (404, Some("not_found")));
    assert!(get(s.local, "/llms.txt", &[]).text().contains("/now.md"));
}

#[test]
fn assets_are_cached_by_hash() {
    let (api, _) = fake_api(200);
    let s = site(&api.url(), "");
    let html = get(s.local, "/now", &[]).text();
    let css = html.split("href=\"/assets/tokens.css?v=").nth(1).unwrap();
    let hash = &css[..css.find('"').unwrap()];
    let r = get(s.local, &format!("/assets/tokens.css?v={hash}"), &[]);
    assert_eq!((r.status, r.header("Cache-Control")), (200, Some("public, max-age=31536000, immutable")));
    assert_eq!(r.header("Content-Type"), Some("text/css; charset=utf-8"));
    let font =
        r.text().split("url(\"/assets/fonts/Pretendard-Regular.subset.woff2?v=").nth(1).unwrap().split('"').next().unwrap().to_owned();
    let f = get(s.local, &format!("/assets/fonts/Pretendard-Regular.subset.woff2?v={font}"), &[]);
    assert_eq!((f.status, f.header("Content-Type")), (200, Some("font/woff2")));
    let old = get(s.local, "/assets/tokens.css?v=old", &[]);
    assert_eq!(old.header("Cache-Control"), Some("no-cache"));
    let etag = old.header("ETag").unwrap().to_owned();
    assert_eq!(get(s.local, "/assets/tokens.css", &[("If-None-Match", &etag)]).status, 304);
    assert_eq!(get(s.local, "/assets/../Cargo.toml", &[]).status, 404);
    assert_eq!(get(s.local, "/assets/nope.css", &[]).status, 404);
}
