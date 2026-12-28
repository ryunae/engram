//! 원고 셋째 묶음(옛 화면 `/write` 의 스냅샷 칸에서 옮김, 2026-12-29): 스냅샷 목록, 지금 글과 비교, 스냅샷 글, 지금 글 저장,
//! 이름 바꾸기, 되돌리기. 스냅샷 지우기는 없다. 사람은 serve 문의 사람 기기, 봇은 토큰으로 보낸다. 원고 자료는 지어낸 것이다.

mod common;

use common::ms::*;
use common::*;
use engram_testkit::http::{Resp, request};
use serde_json::Value;

fn get(port: u16, path: &str) -> Resp {
    request(port, "GET", path, None, &served_headers())
}

fn get_json(port: u16, path: &str) -> Value {
    let mut h = served_headers();
    h.push(("Accept", "application/json"));
    let r = request(port, "GET", path, None, &h);
    assert_eq!(r.status, 200, "{path} {}", r.text());
    let doc = r.json();
    doc["blocks"].as_array().unwrap().iter().find(|b| b["role"] == "ms").cloned().unwrap_or_else(|| panic!("ms 칸 없음: {doc}"))
}

fn post(port: u16, path: &str, body: &str) -> Resp {
    request(port, "POST", path, Some(body.as_bytes()), &served_form())
}

fn location(r: &Resp) -> String {
    assert_eq!(r.status, 303, "{}", r.text());
    r.header("Location").unwrap().to_owned()
}

fn sent(calls: &Calls, path: &str) -> Vec<Value> {
    calls.lock().unwrap().iter().filter(|(m, p, _, _)| m == "POST" && p == path).map(|(_, _, _, b)| b.clone()).collect()
}

fn attr_all(html: &str, role: &str, name: &str) -> Vec<String> {
    html.split(&format!("data-role=\"{role}\""))
        .skip(1)
        .filter_map(|part| {
            let tag = &part[..part.find('>').unwrap()];
            tag.split(&format!("{name}=\"")).nth(1).map(|s| s[..s.find('"').unwrap()].to_owned())
        })
        .collect()
}

fn ids(xs: &[i64]) -> Vec<String> {
    xs.iter().map(|x| x.to_string()).collect()
}

/// 글 화면 아래 스냅샷 칩의 주소들.
fn snap_links(html: &str) -> Vec<String> {
    html.split(" data-role=\"ms-snap-link\"")
        .collect::<Vec<_>>()
        .iter()
        .rev()
        .skip(1)
        .rev()
        .map(|part| part.rsplit("href=\"").next().unwrap().trim_end_matches('"').to_owned())
        .collect()
}

fn page(book: i64, at: i64) -> String {
    format!("/write/{book}/{at}/snapshots")
}

#[test]
fn snapshots_are_reached_from_the_piece_page() {
    let (api, _, _) = ms_api();
    let s = site(&api.url(), "");
    // 글 화면 아래 칩: 장면과 시트에는 있고 본문 없는 장에는 없다
    let html = get(s.served, &format!("/write/{BOOK}/{SCENE}")).text();
    assert_eq!(snap_links(&html), [page(BOOK, SCENE)]);
    assert!(html.contains(&format!("href=\"/write/{BOOK}/read?from={SCENE}\"")), "이어 보기 칩도 같은 줄 {html}");
    let html = get(s.served, &format!("/write/{SHELF}/{MATE}")).text();
    assert_eq!(snap_links(&html), [page(SHELF, MATE)]);
    assert!(!html.contains("ms-read-link"), "{html}");
    let html = get(s.served, &format!("/write/{BOOK}/{CH1}")).text();
    assert!(snap_links(&html).is_empty(), "{html}");
    assert_eq!(get_json(s.served, &format!("/write/{BOOK}/{SCENE}.json"))["page"]["snapshots"], page(BOOK, SCENE));

    // 목록: 새것부터, 줄 전체가 그 스냅샷으로 간다, 위에 지금 글 저장
    let r = get(s.served, &page(BOOK, SCENE));
    assert_eq!(r.status, 200, "{}", r.text());
    let html = r.text();
    assert_eq!(attr_all(&html, "ms-snap-row", "data-id"), ids(&[SNAP_SAME, SNAP_OLD]));
    for want in [
        format!("href=\"{}?snap={SNAP_OLD}\"", page(BOOK, SCENE)),
        format!("#{SNAP_OLD} {SNAP_LABEL}"),
        format!("#{SNAP_SAME} 이름 없음"),
        "2026-12-27 21:05".to_owned(),
        format!("action=\"{}\"", page(BOOK, SCENE)),
        "data-role=\"ms-snap-save\"".to_owned(),
        format!("href=\"/write/{BOOK}/{SCENE}\""),
    ] {
        assert!(html.contains(&want), "{want} {html}");
    }
    assert!(!html.contains("data-role=\"ms-snap\"") && !html.contains("ms_restore"), "고르기 전엔 비교가 없다 {html}");
    let v = get_json(s.served, &format!("{}.json", page(BOOK, SCENE)));
    assert_eq!(v["page"]["kind"], "snapshots");
    assert_eq!(v["page"]["snapshots"].as_array().unwrap().len(), 2);
    assert!(v["page"]["shown"].is_null() && v["page"]["save"]["name"] == "ms_snap", "{v}");

    // 고른 스냅샷: 지금 글과 비교(다른 줄), 되돌리기(읽은 판), 이름 바꾸기
    let html = get(s.served, &format!("{}?snap={SNAP_OLD}", page(BOOK, SCENE))).text();
    assert_eq!(attr_all(&html, "ms-snap", "data-mode"), ["compare"]);
    assert_eq!(attr_all(&html, "ms-snap-row", "data-on"), ["1"]);
    assert!(
        html.contains("data-role=\"version-piece\"") && html.contains("배는 이미 떠났다.") && html.contains("배는 아직 묶여 있었다."),
        "{html}"
    );
    assert!(html.contains(&format!("action=\"{}/{SNAP_OLD}/restore\"", page(BOOK, SCENE))), "{html}");
    assert!(html.contains("name=\"v\" value=\"3\""), "{html}");
    assert!(html.contains(&format!("action=\"{}/{SNAP_OLD}/name\"", page(BOOK, SCENE))), "{html}");
    assert!(html.contains(&format!("name=\"label\" value=\"{SNAP_LABEL}\"")), "{html}");
    assert!(html.contains("data-keep-query=\"snap read\""), "{html}");
    // 지금 글과 같으면 되돌리기가 없다
    let html = get(s.served, &format!("{}?snap={SNAP_SAME}", page(BOOK, SCENE))).text();
    assert!(html.contains("지금 글과 같습니다.") && !html.contains("data-action=\"ms_restore\""), "{html}");
    // 스냅샷 글
    let html = get(s.served, &format!("{}?snap={SNAP_OLD}&read=1", page(BOOK, SCENE))).text();
    assert_eq!(attr_all(&html, "ms-snap", "data-mode"), ["read"]);
    assert!(html.contains("<div class=\"msbody\">새벽 안개가 부두를 덮었다.\n\n배는 이미 떠났다.</div>"), "{html}");
    let v = get_json(s.served, &format!("{}.json?snap={SNAP_OLD}", page(BOOK, SCENE)));
    assert_eq!(v["page"]["shown"]["mode"], "compare");
    assert_eq!(v["page"]["shown"]["snapshot"]["name"], format!("#{SNAP_OLD} {SNAP_LABEL}"));
    assert_eq!(v["page"]["shown"]["restore"]["name"], "ms_restore");
    assert_eq!(v["page"]["shown"]["pieces"].as_array().unwrap().len(), 1);
    let mut h = served_headers();
    h.push(("Accept", "text/markdown"));
    let md = request(s.served, "GET", &format!("{}?snap={SNAP_OLD}", page(BOOK, SCENE)), None, &h).text();
    assert!(md.contains(&format!("## #{SNAP_OLD} {SNAP_LABEL}")) && md.contains("snapshots.md?snap="), "{md}");

    // 다른 글의 스냅샷, 번호가 아닌 것, 원고 글이 아닌 것, 다른 원고의 글
    for bad in [
        format!("{}?snap={SNAP_OTHER}", page(BOOK, SCENE)),
        format!("{}?snap=abc", page(BOOK, SCENE)),
        format!("{}?snap=999", page(BOOK, SCENE)),
        page(BOOK, EP1),
        page(NOT_BOOK, SCENE),
    ] {
        assert_eq!(get(s.served, &bad).status, 404, "{bad}");
    }

    // 봇과 맥 안 문은 읽기만
    let bot = format!("Bearer {BOT_TOKEN}");
    let r = request(s.local, "GET", &format!("{}?snap={SNAP_OLD}", page(BOOK, SCENE)), None, &[("Authorization", &bot)]);
    assert_eq!(r.status, 200, "{}", r.text());
    let html = r.text();
    assert!(html.contains("data-role=\"version-piece\""), "{html}");
    assert!(!html.contains("data-role=\"ms-snap-save\"") && !html.contains("data-action=\"ms_restore\""), "{html}");
}

#[test]
fn save_rename_and_restore() {
    let (api, _, calls) = ms_api();
    let s = site(&api.url(), "");
    let base = page(BOOK, SCENE);

    // 지금 글 저장: 이름은 있어도 없어도 된다. 저장한 스냅샷이 펼쳐진다
    assert_eq!(location(&post(s.served, &base, "label=%EA%B3%A0%EC%B9%98%EA%B8%B0+%EC%A0%84")), format!("{base}?snap=504&did=ms_snapped"));
    assert_eq!(location(&post(s.served, &base, "label=")), format!("{base}?snap=505&did=ms_snapped"));
    let got = sent(&calls, "/ms/snapshot");
    assert_eq!(got.len(), 2);
    assert_eq!((got[0]["id"].as_i64(), got[0]["label"].as_str(), got[0]["actor"].as_str()), (Some(SCENE), Some("고치기 전"), Some("user")));
    assert!(got[1].get("label").is_none(), "빈 이름은 보내지 않는다 {}", got[1]);
    let long = format!("label={}", "a".repeat(201));
    assert_eq!(location(&post(s.served, &base, &long)), format!("{base}?say=ms_name_long"));
    assert_eq!(sent(&calls, "/ms/snapshot").len(), 2);
    let html = get(s.served, &format!("{base}?snap=504&did=ms_snapped")).text();
    assert!(html.contains("지금 글을 스냅샷으로 저장했습니다.") && html.contains("#504 고치기 전"), "{html}");

    // 이름 바꾸기. 다른 글의 스냅샷은 받지 않는다
    let named = location(&post(s.served, &format!("{base}/{SNAP_OLD}/name"), "label=%EB%91%98%EC%A7%B8+%EC%B4%88%EA%B3%A0"));
    assert_eq!(named, format!("{base}?snap={SNAP_OLD}&did=ms_snap_named"));
    assert!(get(s.served, &base).text().contains(&format!("#{SNAP_OLD} 둘째 초고")));
    assert_eq!(
        location(&post(s.served, &format!("{base}/{SNAP_OTHER}/name"), "label=x")),
        format!("{base}?snap={SNAP_OTHER}&say=ms_snap_gone")
    );
    assert_eq!(sent(&calls, "/ms/snapshot/rename").len(), 1);

    // 되돌리기: 읽은 판이 낡으면 거절, 맞으면 글 화면으로 가고 앞 글은 스냅샷으로 남는다
    let restore = format!("{base}/{SNAP_OLD}/restore");
    assert_eq!(location(&post(s.served, &restore, "v=2")), format!("{base}?snap={SNAP_OLD}&say=version_conflict"));
    assert_eq!(location(&post(s.served, &restore, "v=")), format!("{base}?snap={SNAP_OLD}&say=bad_form"));
    assert_eq!(location(&post(s.served, &restore, "v=3")), format!("/write/{BOOK}/{SCENE}?did=ms_restored"));
    let got = sent(&calls, "/ms/snapshot/restore");
    assert_eq!((got[1]["id"].as_i64(), got[1]["expected_version"].as_i64()), (Some(SNAP_OLD), Some(3)));
    let html = get(s.served, &format!("/write/{BOOK}/{SCENE}?did=ms_restored")).text();
    assert!(html.contains("되돌렸습니다.") && html.contains("배는 이미 떠났다."), "{html}");
    let html = get(s.served, &base).text();
    assert_eq!(attr_all(&html, "ms-snap-row", "data-id"), ids(&[506, 505, 504, SNAP_SAME, SNAP_OLD]));
    assert!(html.contains(&format!("#506 스냅샷 #{SNAP_OLD} 되돌리기 전")), "{html}");
    // 같은 글로 다시 되돌리면 바꾸지 않는다. 되돌리기 전 스냅샷으로 다시 되돌릴 수 있다
    assert_eq!(location(&post(s.served, &restore, "v=4")), format!("/write/{BOOK}/{SCENE}?did=ms_unchanged"));
    assert_eq!(location(&post(s.served, &format!("{base}/506/restore"), "v=4")), format!("/write/{BOOK}/{SCENE}?did=ms_restored"));
    assert!(get(s.served, &format!("/write/{BOOK}/{SCENE}")).text().contains("배는 아직 묶여 있었다."));

    // .json 답, 원고 글이 아닌 곳, 다른 원고
    let mut h: Vec<_> = served_form().into_iter().filter(|(k, _)| *k != "Accept").collect();
    h.push(("Accept", "application/json"));
    let r = request(s.served, "POST", &base, Some(b"label=j"), &h);
    assert_eq!((r.status, r.json()["did"].as_str()), (200, Some("ms_snapped")), "{}", r.text());
    assert_eq!(r.json()["href"], format!("{base}?snap=508"));
    let r = request(s.served, "POST", &page(BOOK, EP1), Some(b"label=j"), &h);
    assert_eq!((r.status, r.json()["error"].as_str()), (404, Some("ms_not_in_book")), "{}", r.text());

    // 봇은 human_only
    let bot = format!("Bearer {BOT_TOKEN}");
    for (path, body) in [(base.clone(), "label=b"), (format!("{base}/{SNAP_OLD}/name"), "label=b"), (restore.clone(), "v=5")] {
        let r = request(
            s.local,
            "POST",
            &path,
            Some(body.as_bytes()),
            &[("Authorization", &bot), ("Accept", "application/json"), ("Content-Type", "application/x-www-form-urlencoded")],
        );
        assert_eq!((r.status, r.json()["error"].as_str()), (403, Some("human_only")), "{path} {}", r.text());
    }
}

#[test]
fn a_double_press_saves_one_snapshot() {
    // 스냅샷 저장 양식의 숨은 열쇠: 두 번 오면 하나만 저장하고 둘 다 그 스냅샷으로 간다
    let (api, _, calls) = ms_api();
    let s = site(&api.url(), "");
    let base = page(BOOK, SCENE);
    assert!(get(s.served, &base).text().contains("name=\"key\""));
    for _ in 0..2 {
        assert_eq!(location(&post(s.served, &base, "key=doublepress04&label=x")), format!("{base}?snap=504&did=ms_snapped"));
    }
    assert_eq!(sent(&calls, "/ms/snapshot").len(), 1);
}
