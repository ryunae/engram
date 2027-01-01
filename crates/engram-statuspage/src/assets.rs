//! 실행 파일에 넣는 글자. 아이콘과 글꼴은 `engram/static` 이 정본이고, 화면 글자는 `assets/` 가 정본이다(여기서 바로 고친다).
//! 모듈(engram-core `module.rs`)만 쓰는 글은 `assets/<모듈 이름>/` 에 둔다.

use std::sync::LazyLock;

use sha2::{Digest, Sha256};

pub const TOKENS: &str = include_str!("../../../engram/static/tokens.css");
pub const CANVAS_CSS: &str = include_str!("../../../engram/static/canvas.css");
pub const CANVAS_JS: &str = include_str!("../../../engram/static/canvas.js");
/// 모듈 work 의 개발 보드(/dev)만 싣는 글.
pub const DEVBOARD_CSS: &str = include_str!("../assets/work/devboard.css");
pub const DEVBOARD_JS: &str = include_str!("../assets/work/devboard.js");
pub const ICON_SPRITE: &str = include_str!("../../../engram/static/icons.svg");
const CSS_TAIL: &str = include_str!("../assets/page.css");
/// 모듈 agent(/ai)의 규칙. 작아서 따로 내지 않고 page 묶음에 잇는다.
const AGENT_CSS: &str = include_str!("../assets/agent/ai.css");
pub const ZONE: &str = include_str!("../assets/zone.js");
/// 움직임 공용(펴고 접기, 비켜 주기, 쪽 사이 잇기). 스크립트가 있는 모든 화면의 머리에 따로 싣는다: 첫 그림 전에 돌아야 쪽 사이 전환을 잡는다.
pub const MOTION: &str = include_str!("../assets/motion.js");
pub static MOTION_TAG: LazyLock<String> = LazyLock::new(|| tag(MOTION));
pub const REFRESH: &str = include_str!("../assets/refresh.js");
pub const EDIT: &str = include_str!("../assets/edit.js");
pub const COMPOSE: &str = include_str!("../assets/compose.js");
pub const GO: &str = include_str!("../assets/go.js");
/// 당겨서 새로고침(터치). 스크립트가 있는 모든 화면에 싣는다.
pub const PULL: &str = include_str!("../assets/pull.js");
/// 오프라인 읽기의 서비스 워커. 범위가 `/` 라 해시 주소가 아니라 `/sw.js` 로 낸다(`http.rs`).
pub const SW: &str = include_str!("../assets/sw.js");
const COMPOSE_CSS: &str = include_str!("../assets/compose.css");
const PRINT_CSS: &str = include_str!("../assets/print.css");
/// 원고 화면(/write)만 싣는 글. 묶음 비트(8개)가 다 차서 따로 낸다.
pub const WRITE_JS: &str = include_str!("../assets/manuscript/write.js");
const WRITE_CSS: &str = include_str!("../assets/manuscript/write.css");
pub static WRITE_TAG: LazyLock<String> = LazyLock::new(|| tag(WRITE_JS));
/// 원고 「목록」 보기와 옮기기 창. write.js 뒤에 싣는다(그쪽의 `wms` 를 쓴다).
pub const WLIST_JS: &str = include_str!("../assets/manuscript/wlist.js");
const WLIST_CSS: &str = include_str!("../assets/manuscript/wlist.css");
pub static WLIST_TAG: LazyLock<String> = LazyLock::new(|| tag(WLIST_JS));
/// 장부 화면(/ledger)만 싣는 글(모듈 ledger).
pub const LEDGER_JS: &str = include_str!("../assets/ledger/ledger.js");
const LEDGER_CSS: &str = include_str!("../assets/ledger/ledger.css");
pub static LEDGER_TAG: LazyLock<String> = LazyLock::new(|| tag(LEDGER_JS));
/// 리베레토 화면(/libretto…)과 노트 화면(곁 칸의 리베레토 칸)에 싣는 글(모듈 libretto). 모양은 page.css 에 있다.
pub const LIBRETTO_JS: &str = include_str!("../assets/libretto.js");
pub static LIBRETTO_TAG: LazyLock<String> = LazyLock::new(|| tag(LIBRETTO_JS));
/// 본문의 mermaid 블록을 틀(`/mermaid`)에 넣는 글. 스크립트가 있는 모든 화면에 싣는다(작다).
pub const MERMAID_DRAW: &str = include_str!("../assets/mermaid.js");
/// Mermaid 13.0.0(MIT, `engram/static/LICENSE-mermaid.txt`. 딸린 것들의 알림은 파일 머리에 있다). npm `mermaid` 의 `dist/mermaid.min.js` 그대로다.
/// 틀(`MERMAID_DOC`)만 받는다: 2.7MB(gzip 0.9MB)라 mermaid 블록이 있는 화면에서만 내려간다.
pub const MERMAID_JS: &str = include_str!("../../../engram/static/mermaid.min.js");
pub static MERMAID_TAG: LazyLock<String> = LazyLock::new(|| tag(MERMAID_JS));
pub const MERMAID_FRAME: &str = include_str!("../assets/mermaid-frame.js");
pub static MERMAID_FRAME_TAG: LazyLock<String> = LazyLock::new(|| tag(MERMAID_FRAME));
/// Mermaid 틀의 문서(`/mermaid`). 원문은 주소 # 뒤에 실려 와 서버는 보지 못한다.
pub static MERMAID_DOC: LazyLock<String> = LazyLock::new(|| {
    format!(
        "<!doctype html><html lang=\"ko\"><head><meta charset=\"utf-8\"><meta name=\"color-scheme\" content=\"light dark\"><title>Mermaid 그림</title><style>html,body{{margin:0;overflow:hidden}}svg{{display:block;margin:0 auto}}</style></head><body><script src=\"/a/mermaid.{}.js\"></script><script src=\"/a/mermaid-frame.{}.js\"></script></body></html>",
        *MERMAID_TAG, *MERMAID_FRAME_TAG
    )
});
/// 틀의 정책. 그림(SVG)이 `<style>` 과 style 속성을 써서 인라인 스타일을 열되, 화면(`pages::doc`)의 정책은 그대로 둔다.
/// 스크립트는 같은 출처의 파일만이고 그 밖(연결·그림·글꼴)은 모두 막는다. 같은 출처의 화면만 이 틀을 품는다.
pub const MERMAID_CSP: &str =
    "default-src 'none'; script-src 'self'; style-src 'unsafe-inline'; base-uri 'none'; form-action 'none'; frame-ancestors 'self'";
pub const EDITOR: &str = include_str!("../assets/editor.html");
pub const ICON_HEAD: &str = include_str!("../assets/icon-head.html");

/// `re.sub(r"\n|(?<=\}) ", "", text)`. 앞 글자는 지우기 전의 글자다.
pub fn minify(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut before = '\0';
    for c in text.chars() {
        if !(c == '\n' || (c == ' ' && before == '}')) {
            out.push(c);
        }
        before = c;
    }
    out
}

/// `page.css` 와 `compose.css` 는 규칙마다 한 줄로 적어 두고(고친 줄만 diff 에 나오고 충돌이 규칙 단위로 난다) 내보낼 때 줄바꿈을 뗀다.
pub static CSS: LazyLock<String> =
    LazyLock::new(|| minify(TOKENS) + &minify(CSS_TAIL) + &minify(AGENT_CSS) + &minify(COMPOSE_CSS) + &minify(PRINT_CSS));

/// 해시 주소에 붙이는 내용 해시. SHA-256 앞 16자(64비트)다. 서버가 처음 그 파일을 쓸 때 한 번 센다.
pub fn tag(text: &str) -> String {
    Sha256::digest(text.as_bytes())[..8].iter().map(|b| format!("{b:02x}")).collect()
}

pub const CSS_TYPE: &str = "text/css; charset=utf-8";
pub const JS_TYPE: &str = "text/javascript; charset=utf-8";
/// 해시가 맞는 파일. 내용이 바뀌면 주소가 바뀌므로 브라우저가 1년 동안 다시 묻지 않는다.
pub const IMMUTABLE: &str = "private, max-age=31536000, immutable";

/// 해시 주소로 내보내는 CSS `(이름, 글, 해시)`. 주소는 `/a/<이름>.<해시>.css`.
pub static SHEETS: LazyLock<[(&str, &str, String); 6]> = LazyLock::new(|| {
    [
        ("page", CSS.as_str(), tag(&CSS)),
        ("canvas", CANVAS_CSS, tag(CANVAS_CSS)),
        ("devboard", DEVBOARD_CSS, tag(DEVBOARD_CSS)),
        ("write", WRITE_CSS, tag(WRITE_CSS)),
        ("wlist", WLIST_CSS, tag(WLIST_CSS)),
        ("ledger", LEDGER_CSS, tag(LEDGER_CSS)),
    ]
});

/// CSS 이름의 지금 주소.
pub fn sheet_href(name: &str) -> String {
    let (_, _, hash) = SHEETS.iter().find(|s| s.0 == name).unwrap_or(&SHEETS[0]);
    format!("/a/{name}.{hash}.css")
}

/// 경로, 파일, Content-Type.
pub const ICONS: [(&str, &[u8], &str); 12] = [
    ("/favicon.ico", include_bytes!("../../../engram/static/favicon.ico"), "image/x-icon"),
    ("/pretendard-ks.woff2", include_bytes!("../../../engram/static/pretendard-ks.woff2"), "font/woff2"),
    ("/pretendard-ext.woff2", include_bytes!("../../../engram/static/pretendard-ext.woff2"), "font/woff2"),
    ("/nanum-myeongjo.woff2", include_bytes!("../../../engram/static/nanum-myeongjo.woff2"), "font/woff2"),
    ("/favicon-16.png", include_bytes!("../../../engram/static/favicon-16.png"), "image/png"),
    ("/favicon-32.png", include_bytes!("../../../engram/static/favicon-32.png"), "image/png"),
    ("/apple-touch-icon.png", include_bytes!("../../../engram/static/apple-touch-icon.png"), "image/png"),
    ("/icon-192.png", include_bytes!("../../../engram/static/icon-192.png"), "image/png"),
    ("/icon-512.png", include_bytes!("../../../engram/static/icon-512.png"), "image/png"),
    ("/icon-maskable-512.png", include_bytes!("../../../engram/static/icon-maskable-512.png"), "image/png"),
    ("/logo.png", include_bytes!("../../../engram/static/logo.png"), "image/png"),
    ("/manifest.webmanifest", include_bytes!("../../../engram/static/manifest.webmanifest"), "application/manifest+json"),
];

#[cfg(test)]
mod tests {
    /// 입력 도우미(`compose.js`)가 권하는 명령은 모두 수식 변환기(`engram-mdhtml` 의 `mathml`)가 그릴 수 있어야 한다.
    #[test]
    fn helper_commands_render() {
        let list = super::COMPOSE.split("const TEX=\"").nth(1).and_then(|s| s.split('"').next()).expect("compose.js 의 TEX 목록");
        let names: Vec<&str> = list.split(' ').map(|x| x.split(':').next().unwrap_or("")).collect();
        assert!(names.len() >= 30, "{names:?}");
        for name in names {
            let tail = list.split(' ').find(|x| x.split(':').next() == Some(name)).and_then(|x| x.split(':').nth(2)).unwrap_or("");
            let out = engram_mdhtml::mathml::render(&format!("\\{name}{tail}"), false).unwrap_or_default();
            assert!(!out.is_empty() && !out.contains("merror"), "{name}: {out}");
        }
    }
}
