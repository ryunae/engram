//! API 의 (메서드, 길)을 경로표 소스에서 뽑는다. 손으로 적은 길 목록을 두지 않으려는 것이다.
//! 권한 표(`auth_table`), 토큰 시험(`token_api`), `src/token.rs` 의 단위 시험이 함께 쓴다(단위 시험은 `#[path]` 로 이 파일을 읽는다).
#![allow(dead_code)]

use std::collections::BTreeSet;
use std::path::Path;

/// read 토큰 봇이 못 읽는 GET 길의 머리. 주인만 읽는 공유 링크와 장애 띠 재료, 장부, 바깥 모듈 연결(론도·리베레토·PM)의 길이다.
/// 길마다의 답은 `auth_table` 의 표가 정본이다. 여기는 봇 읽기 시험이 부르지 않을 길을 고르는 데만 쓴다.
pub const NOT_BOT_READ: [&str; 7] = ["/share", "/shares", "/band", "/ledger", "/rondo", "/libretto", "/pm"];

/// 경로표 소스에서 (메서드, 길)을 뽑는다. `pub fn posts|puts|reads` 안의 `"/길" =>` 줄과 `http.rs` 의 `line.path == "/길"`(모두 GET).
/// ponytail: 소스 글자를 읽는다. 경로표가 선언형 표가 되면 그 표를 바로 읽는다.
pub fn routes() -> BTreeSet<(String, String)> {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut out = BTreeSet::new();
    let quoted = |line: &str, after: &str| -> Option<String> {
        let rest = &line[line.find(after)? + after.len()..];
        Some(rest[..rest.find('"')?].to_owned())
    };
    for entry in std::fs::read_dir(src.join("routes")).unwrap() {
        let text = std::fs::read_to_string(entry.unwrap().path()).unwrap();
        let mut method = None;
        for line in text.lines() {
            let t = line.trim_start();
            if t.starts_with("#[cfg(test)]") {
                break;
            }
            for (head, m) in [("pub fn posts", "POST"), ("pub fn puts", "PUT"), ("pub fn reads", "GET")] {
                if t.starts_with(head) {
                    method = Some(m);
                }
            }
            if let (Some(m), Some(p)) = (method, t.starts_with("\"/").then(|| quoted(t, "\"")).flatten())
                && t.contains("=>")
            {
                out.insert((m.to_owned(), p));
            }
        }
    }
    let http = std::fs::read_to_string(src.join("http.rs")).unwrap();
    for line in http.lines() {
        if let Some(p) = quoted(line, "line.path == \"") {
            out.insert(("GET".to_owned(), p));
        }
    }
    assert!(out.len() > 100, "경로표를 못 읽었다: {}", out.len());
    out
}

/// GET 길 전부.
pub fn gets() -> Vec<String> {
    routes().into_iter().filter(|(m, _)| m == "GET").map(|(_, p)| p).collect()
}

/// read 토큰 봇이 읽는 GET 길. [`NOT_BOT_READ`] 머리 밑(그 길 자신과 `머리/…`)을 뺀 전부다.
pub fn bot_gets() -> Vec<String> {
    gets().into_iter().filter(|p| !NOT_BOT_READ.iter().any(|h| p == h || p.starts_with(&format!("{h}/")))).collect()
}
