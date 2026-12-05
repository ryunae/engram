//! AI 담당 모듈(agent)의 맥 설정 `[agent]`. 러너(engram-agent)와 API 가 같은 뜻으로 읽는다.
//!
//! ```toml
//! [agent]
//! key_dir = "~/engram/state/agent-keys"   # 안에 anthropic, gemini 파일(첫 줄만). 폴더 700, 파일 600
//! [agent.price]                            # 달러/백만 토큰 [입력, 출력]. 단가가 없는 모델은 API 로 돌리지 않는다
//! "claude-opus-5-5" = [4, 20]
//! ```
//!
//! 키 값은 러너만 읽는다. API 는 파일이 있는지만 본다.

use std::path::PathBuf;

use crate::expand;

pub const KEY_DIR: &str = "~/engram/state/agent-keys";

fn table(raw: &toml::Table) -> Option<&toml::Table> {
    raw.get("agent").and_then(toml::Value::as_table)
}

/// 엔진의 키 파일 이름. claude → anthropic, gemini → gemini.
pub fn key_name(engine: &str) -> Option<&'static str> {
    match engine {
        "claude" => Some("anthropic"),
        "gemini" => Some("gemini"),
        _ => None,
    }
}

pub fn key_dir(raw: &toml::Table) -> PathBuf {
    expand(table(raw).and_then(|t| t.get("key_dir")).and_then(toml::Value::as_str).filter(|s| !s.is_empty()).unwrap_or(KEY_DIR))
}

/// 엔진의 키 파일 경로. 모르는 엔진은 없다.
pub fn key_path(raw: &toml::Table, engine: &str) -> Option<PathBuf> {
    key_name(engine).map(|n| key_dir(raw).join(n))
}

/// 키 파일이 있고 비어 있지 않은지. 값은 읽지 않는다.
pub fn has_key(raw: &toml::Table, engine: &str) -> bool {
    key_path(raw, engine).and_then(|p| std::fs::metadata(p).ok()).is_some_and(|m| m.is_file() && m.len() > 0)
}

/// 모델의 단가 `(입력, 출력)` 달러/백만 토큰. 음수·빈 값·모양이 틀리면 없다.
pub fn price(raw: &toml::Table, slug: &str) -> Option<(f64, f64)> {
    let list = table(raw)?.get("price")?.as_table()?.get(slug)?.as_array()?;
    let num = |v: &toml::Value| v.as_float().or_else(|| v.as_integer().map(|i| i as f64)).filter(|x| x.is_finite() && *x >= 0.0);
    match list.as_slice() {
        [i, o] => Some((num(i)?, num(o)?)),
        _ => None,
    }
}

/// 단가가 있는 모델 이름들(정렬).
pub fn priced(raw: &toml::Table) -> Vec<String> {
    let mut out: Vec<String> = table(raw)
        .and_then(|t| t.get("price"))
        .and_then(toml::Value::as_table)
        .map(|p| p.keys().filter(|k| price(raw, k).is_some()).cloned().collect())
        .unwrap_or_default();
    out.sort();
    out
}

/// 토큰 수에서 어림 비용(달러).
pub fn cost(p: (f64, f64), input_tokens: u64, output_tokens: u64) -> f64 {
    (input_tokens as f64 * p.0 + output_tokens as f64 * p.1) / 1_000_000.0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(s: &str) -> toml::Table {
        s.parse().unwrap()
    }

    #[test]
    fn prices_and_keys() {
        let raw = of(
            "[agent]\nkey_dir = \"/nowhere/keys\"\n[agent.price]\n\"claude-opus-5-5\" = [4, 20]\n\"half\" = [0.5, 2.5]\n\"bad\" = [1]\n\"neg\" = [-1, 2]\n",
        );
        assert_eq!(price(&raw, "claude-opus-5-5"), Some((4.0, 20.0)));
        assert_eq!(price(&raw, "half"), Some((0.5, 2.5)));
        assert_eq!(price(&raw, "bad"), None);
        assert_eq!(price(&raw, "neg"), None);
        assert_eq!(price(&raw, "opus"), None, "별칭은 단가가 없다");
        assert_eq!(priced(&raw), ["claude-opus-5-5", "half"]);
        assert_eq!(key_path(&raw, "claude"), Some(PathBuf::from("/nowhere/keys/anthropic")));
        assert_eq!(key_path(&raw, "grok"), None);
        assert!(!has_key(&raw, "claude"));
        assert!((cost((4.0, 20.0), 10_000, 1_000) - 0.06).abs() < 1e-9);
        assert_eq!(priced(&of("")), Vec::<String>::new());
    }

    #[test]
    fn key_file_must_be_non_empty() {
        let d = std::env::temp_dir().join(format!("agent-conf-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let raw = of(&format!("[agent]\nkey_dir = {:?}\n", d.to_string_lossy()));
        std::fs::write(d.join("gemini"), "").unwrap();
        assert!(!has_key(&raw, "gemini"), "빈 파일은 키가 아니다");
        std::fs::write(d.join("gemini"), "k\n").unwrap();
        assert!(has_key(&raw, "gemini"));
        std::fs::remove_dir_all(&d).unwrap();
    }
}
