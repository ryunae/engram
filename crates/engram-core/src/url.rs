//! `urllib.parse.urlsplit` 과 다른 사이트의 브라우저 요청 거르기. Python 3.15.2 를 그대로 따른다.
//! 보안 경계다. 고치면 `tests/hosts.rs` 의 기준값과 맞는지 함께 본다.

use std::collections::HashSet;
use std::net::{Ipv4Addr, Ipv6Addr};

use indexmap::IndexMap;
use unicode_normalization::UnicodeNormalization;

/// `urllib.parse` 가 `ValueError` 를 내는 자리.
#[derive(Debug, PartialEq)]
pub struct ValueError;

#[derive(Debug, PartialEq)]
pub struct Split {
    pub scheme: Option<String>,
    pub netloc: Option<String>,
    pub path: String,
    pub query: Option<String>,
    pub fragment: Option<String>,
}

fn hostinfo(netloc: &str) -> (&str, &str) {
    let info = netloc.rsplit_once('@').map_or(netloc, |x| x.1);
    match info.split_once('[') {
        Some((_, bracketed)) => {
            let (host, rest) = bracketed.split_once(']').unwrap_or((bracketed, ""));
            (host, rest.split_once(':').map_or("", |x| x.1))
        }
        None => info.split_once(':').unwrap_or((info, "")),
    }
}

impl Split {
    /// `.hostname`. 이름이 비면 None, `%` 뒤의 구역 이름은 소문자로 바꾸지 않는다.
    pub fn hostname(&self) -> Option<String> {
        let host = hostinfo(self.netloc.as_deref()?).0;
        if host.is_empty() {
            return None;
        }
        Some(match host.split_once('%') {
            Some((name, zone)) => format!("{}%{zone}", name.to_lowercase()),
            None => host.to_lowercase(),
        })
    }

    /// `.port`. `ValueError` 면 Err 다.
    pub fn port(&self) -> Result<Option<u16>, ValueError> {
        let Some(netloc) = &self.netloc else { return Ok(None) };
        match hostinfo(netloc).1 {
            "" => Ok(None),
            p if p.bytes().all(|b| b.is_ascii_digit()) => p.parse().map(Some).map_err(|_| ValueError),
            _ => Err(ValueError),
        }
    }
}

fn check_host_in_brackets(host: &str) -> Result<(), ValueError> {
    if let Some(rest) = host.strip_prefix(['v', 'V']) {
        let digits = rest.bytes().take_while(u8::is_ascii_hexdigit).count();
        return match rest[digits..].strip_prefix('.') {
            Some(tail) if digits > 0 && !tail.is_empty() => Ok(()),
            _ => Err(ValueError),
        };
    }
    if host.parse::<Ipv4Addr>().is_ok() {
        return Err(ValueError);
    }
    let addr = match host.split_once('%') {
        Some((_, "")) => return Err(ValueError),
        Some((_, zone)) if zone.contains('%') => return Err(ValueError),
        Some((addr, _)) => addr,
        None => host,
    };
    addr.parse::<Ipv6Addr>().map(|_| ()).map_err(|_| ValueError)
}

fn check_brackets(netloc: &str) -> Result<(), ValueError> {
    let info = netloc.rsplit_once('@').map_or(netloc, |x| x.1);
    let host = match info.split_once('[') {
        Some(("", bracketed)) => {
            let (host, port) = bracketed.split_once(']').unwrap_or((bracketed, ""));
            if !port.is_empty() && !port.starts_with(':') {
                return Err(ValueError);
            }
            host
        }
        Some(_) => return Err(ValueError),
        None => info.split_once(':').map_or(info, |x| x.0),
    };
    check_host_in_brackets(host)
}

/// NFKC 로 펴면 `/?#@:` 가 나오는 글자(℀ 같은 것)를 막는다.
fn check_netloc(netloc: &str) -> Result<(), ValueError> {
    if netloc.is_ascii() {
        return Ok(());
    }
    let n: String = netloc.chars().filter(|c| !"@:#?".contains(*c)).collect();
    let folded: String = n.nfkc().collect();
    if n != folded && folded.contains(['/', '?', '#', '@', ':']) { Err(ValueError) } else { Ok(()) }
}

/// `urlsplit(url)`. `ValueError` 면 Err 다.
pub fn urlsplit(url: &str) -> Result<Split, ValueError> {
    let url: String = url.trim_start_matches(|c| c <= ' ').chars().filter(|c| !matches!(c, '\t' | '\r' | '\n')).collect();
    let mut rest = url.as_str();
    let mut scheme = None;
    if let Some(i) = rest.find(':')
        && i > 0
        && rest.as_bytes()[0].is_ascii_alphabetic()
        && rest[..i].bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'-' | b'.'))
    {
        scheme = Some(rest[..i].to_ascii_lowercase());
        rest = &rest[i + 1..];
    }
    let mut netloc = None;
    if let Some(tail) = rest.strip_prefix("//") {
        let end = tail.find(['/', '?', '#']).unwrap_or(tail.len());
        let (name, after) = tail.split_at(end);
        if name.contains('[') != name.contains(']') {
            return Err(ValueError);
        }
        if name.contains('[') {
            check_brackets(name)?;
        }
        netloc = Some(name.to_owned());
        rest = after;
    }
    let mut fragment = None;
    if let Some((head, tail)) = rest.split_once('#') {
        fragment = Some(tail.to_owned());
        rest = head;
    }
    let mut query = None;
    if let Some((head, tail)) = rest.split_once('?') {
        query = Some(tail.to_owned());
        rest = head;
    }
    if let Some(name) = &netloc {
        check_netloc(name)?;
    }
    Ok(Split { scheme, netloc, path: rest.to_owned(), query, fragment })
}

const USES_PARAMS: [&str; 16] =
    ["", "ftp", "hdl", "prospero", "http", "imap", "https", "shttp", "rtsp", "rtsps", "rtspu", "sip", "sips", "mms", "sftp", "tel"];

/// `urlparse(url)`. `urlsplit` 에 더해 경로의 마지막 조각에서 `;` 뒤를 뗀다.
pub fn urlparse(url: &str) -> Result<Split, ValueError> {
    let mut u = urlsplit(url)?;
    if USES_PARAMS.contains(&u.scheme.as_deref().unwrap_or("")) {
        let last = u.path.rfind('/').unwrap_or(0);
        if let Some(i) = u.path[last..].find(';') {
            u.path.truncate(last + i);
        }
    }
    Ok(u)
}

fn hex(b: u8) -> Option<u8> {
    (b as char).to_digit(16).map(|d| d as u8)
}

/// ASCII 구간의 `%XX` 를 풀어 UTF-8 로 읽는다. 깨진 글자는 U+FFFD 다.
fn unquote_ascii(raw: &[u8]) -> String {
    let mut out = Vec::with_capacity(raw.len());
    let mut i = 0;
    while i < raw.len() {
        let pair = (raw[i] == b'%').then(|| Some(hex(*raw.get(i + 1)?)? * 16 + hex(*raw.get(i + 2)?)?)).flatten();
        out.push(pair.unwrap_or(raw[i]));
        i += if pair.is_some() { 3 } else { 1 };
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// `unquote(s)`, `errors="replace"`. ASCII 밖의 글자는 그대로 지나간다.
pub fn unquote(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(first) = rest.chars().next() {
        let cut = rest.find(|c: char| c.is_ascii() != first.is_ascii()).unwrap_or(rest.len());
        let (run, tail) = rest.split_at(cut);
        if first.is_ascii() {
            out.push_str(&unquote_ascii(run.as_bytes()));
        } else {
            out.push_str(run);
        }
        rest = tail;
    }
    out
}

/// `parse_qs`. 값이 빈 칸과 `=` 없는 칸은 버린다.
pub fn parse_qs(qs: &str) -> IndexMap<String, Vec<String>> {
    let plus = |s: &str| unquote(&s.replace('+', " "));
    let mut out: IndexMap<String, Vec<String>> = IndexMap::new();
    for field in qs.split('&') {
        if let Some((name, value)) = field.split_once('=')
            && !value.is_empty()
        {
            out.entry(plus(name)).or_default().push(plus(value));
        }
    }
    out
}

fn name(value: &str) -> Option<String> {
    urlsplit(value).ok()?.hostname()
}

/// `engram.common.refuse_reason`. Host 를 먼저 보고 포트는 보지 않는다. 없는 머리글은 지난다.
pub fn refuse_reason(host: Option<&str>, origin: Option<&str>, allowed: &HashSet<String>) -> Option<&'static str> {
    let known = |n: Option<String>| n.is_some_and(|n| allowed.contains(&n));
    if host.is_some_and(|h| !known(name(&format!("//{h}")))) {
        return Some("bad_host");
    }
    if origin.is_some_and(|o| !known(name(o))) {
        return Some("bad_origin");
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn host(s: &str) -> Option<String> {
        name(&format!("//{s}"))
    }

    #[test]
    fn hosts_like_python() {
        for (input, want) in [
            ("127.0.0.1", Some("127.0.0.1")),
            ("127.0.0.1:8765", Some("127.0.0.1")),
            ("LOCALHOST", Some("localhost")),
            ("x@localhost", Some("localhost")),
            ("a@b@LOCALHOST:1", Some("localhost")),
            ("localhost:abc", Some("localhost")),
            ("[::1]", Some("::1")),
            ("[::1]:80", Some("::1")),
            ("[::1", None),
            ("::1]", None),
            ("[1.2.3.4]", None),
            ("[v1.x]", Some("v1.x")),
            ("[v.x]", None),
            ("[fe80::1%EtH0]", Some("fe80::1%EtH0")),
            ("[::1%]", None),
            ("a[::1]", None),
            ("[::1]x", None),
            ("", None),
            (":80", None),
            ("evil.example", Some("evil.example")),
            ("evil/127.0.0.1", Some("evil")),
            ("evil?127.0.0.1", Some("evil")),
            ("evil#127.0.0.1", Some("evil")),
            ("127.0.0.1\t", Some("127.0.0.1")),
            ("1\n27.0.0.1", Some("127.0.0.1")),
            ("127.0.0.1 ", Some("127.0.0.1 ")),
            ("\u{2100}", None),
            ("é", Some("é")),
        ] {
            assert_eq!(host(input).as_deref(), want, "{input:?}");
        }
    }

    #[test]
    fn refuses_in_order() {
        let allowed: HashSet<String> = ["127.0.0.1", "localhost"].map(str::to_owned).into();
        assert_eq!(refuse_reason(None, None, &allowed), None);
        assert_eq!(refuse_reason(Some("127.0.0.1:1"), None, &allowed), None);
        assert_eq!(refuse_reason(Some("evil"), Some("https://evil"), &allowed), Some("bad_host"));
        assert_eq!(refuse_reason(Some("[::1"), None, &allowed), Some("bad_host"));
        assert_eq!(refuse_reason(Some("localhost"), Some("https://evil"), &allowed), Some("bad_origin"));
        assert_eq!(refuse_reason(None, Some("http://LOCALHOST:9"), &allowed), None);
    }

    #[test]
    fn parses_like_urlparse() {
        let path = |s: &str| urlparse(s).unwrap().path;
        assert_eq!(path("/a;b?c=1"), "/a");
        assert_eq!(path("/a;b/c"), "/a;b/c");
        assert_eq!(path("/a/c;x;y"), "/a/c");
        assert_eq!(path("a;b"), "a");
        assert_eq!(path("http://h/edit;x"), "/edit");
        assert_eq!(path("foo://h/edit;x"), "/edit;x");
        assert_eq!(unquote("/%EA%B0%80+%zz%2"), "/가+%zz%2");
        assert_eq!(unquote("\u{ea}%ff"), "\u{ea}\u{fffd}");
    }

    #[test]
    fn splits_urls() {
        let u = urlsplit("http://127.0.0.1:8765/a?b=1#c").unwrap();
        assert_eq!((u.scheme.as_deref(), u.hostname().as_deref(), u.port()), (Some("http"), Some("127.0.0.1"), Ok(Some(8765))));
        assert_eq!((u.path.as_str(), u.query.as_deref(), u.fragment.as_deref()), ("/a", Some("b=1"), Some("c")));
        assert_eq!(urlsplit("http://h:99999").unwrap().port(), Err(ValueError));
        assert_eq!(urlsplit("http://h:x").unwrap().port(), Err(ValueError));
        assert_eq!(urlsplit("http://h").unwrap().port(), Ok(None));
    }
}
