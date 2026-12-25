//! 같은 주소가 HTML, .md, .json 을 낸다. `/now` 는 HTML, `/now.md` 는 마크다운, `/now.json` 은 JSON 이다.
//! 끝말이 없으면 Accept 를 본다: text/html 이 있으면 HTML, 그다음 text/markdown, application/json 차례다.

use axum::http::HeaderMap;
use axum::http::header::ACCEPT;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Html,
    Md,
    Json,
}

impl Format {
    pub fn content_type(self) -> &'static str {
        match self {
            Format::Html => "text/html; charset=utf-8",
            Format::Md => "text/markdown; charset=utf-8",
            Format::Json => "application/json; charset=utf-8",
        }
    }

    pub fn suffix(self) -> &'static str {
        match self {
            Format::Html => "",
            Format::Md => ".md",
            Format::Json => ".json",
        }
    }

    /// (형식, 끝말을 뗀 경로, 끝말로 정했는가).
    pub fn pick<'a>(path: &'a str, headers: &HeaderMap) -> (Format, &'a str, bool) {
        if let Some(base) = path.strip_suffix(".md") {
            return (Format::Md, base, true);
        }
        if let Some(base) = path.strip_suffix(".json") {
            return (Format::Json, base, true);
        }
        let accept = headers.get(ACCEPT).and_then(|v| v.to_str().ok()).unwrap_or("").to_ascii_lowercase();
        let has = |m: &str| accept.split(',').any(|part| part.split(';').next().is_some_and(|t| t.trim() == m));
        let fmt = if has("text/html") || accept.is_empty() {
            Format::Html
        } else if has("text/markdown") {
            Format::Md
        } else if has("application/json") {
            Format::Json
        } else {
            Format::Html
        };
        (fmt, path, false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn accept(v: &str) -> HeaderMap {
        let mut h = HeaderMap::new();
        h.insert(ACCEPT, v.parse().unwrap());
        h
    }

    #[test]
    fn suffix_wins_then_accept() {
        let none = HeaderMap::new();
        assert_eq!(Format::pick("/now.md", &accept("text/html")), (Format::Md, "/now", true));
        assert_eq!(Format::pick("/now.json", &none), (Format::Json, "/now", true));
        assert_eq!(Format::pick("/now", &none).0, Format::Html);
        assert_eq!(Format::pick("/now", &accept("text/html,application/xhtml+xml,*/*;q=0.8")).0, Format::Html);
        assert_eq!(Format::pick("/now", &accept("text/markdown")).0, Format::Md);
        assert_eq!(Format::pick("/now", &accept("application/json")).0, Format::Json);
        assert_eq!(Format::pick("/now", &accept("application/jsonx")).0, Format::Html);
        assert_eq!(Format::pick("/now", &accept("*/*")).0, Format::Html);
    }
}
