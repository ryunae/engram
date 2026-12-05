//! 설정. 화면과 `engram-restore-check` 가 함께 쓴다.

use std::path::PathBuf;

use engram_cli::render::get_key;
use engram_core::json::Value;

use crate::v::{R, at, s_of};

/// `cfg.raw`. `edits::owner` 는 toml 표를, 나머지는 `Value` 를 본다.
pub struct Cfg {
    pub raw: toml::Table,
    pub v: Value,
}

fn value_of(t: &toml::Value) -> Value {
    match t {
        toml::Value::String(s) => Value::Str(s.clone()),
        toml::Value::Integer(n) => Value::int((*n).into()),
        toml::Value::Float(f) => Value::Float(*f),
        toml::Value::Boolean(b) => Value::Bool(*b),
        toml::Value::Datetime(d) => Value::Str(d.to_string()),
        toml::Value::Array(a) => Value::List(a.iter().map(value_of).collect()),
        toml::Value::Table(t) => Value::Dict(t.iter().map(|(k, x)| (k.clone(), value_of(x))).collect()),
    }
}

impl Cfg {
    pub fn load(path: &str) -> Result<Cfg, String> {
        Ok(Cfg::of(engram_core::config::load_config(path)?))
    }

    pub fn of(raw: toml::Table) -> Cfg {
        let v = Value::Dict(raw.iter().map(|(k, x)| (k.clone(), value_of(x))).collect());
        Cfg { raw, v }
    }

    /// `cfg.raw.get("status", {}).get(k)`.
    pub fn status(&self, k: &str) -> R<Option<&Value>> {
        status_of(&self.v, k)
    }

    pub fn path_of(&self, k: &str) -> R<PathBuf> {
        Ok(engram_core::expand(s_of(at(at(&self.v, "paths")?, k)?)?))
    }

    pub fn state_dir(&self) -> R<PathBuf> {
        self.path_of("state_dir")
    }
}

/// `raw.get("status", {}).get(k)`.
pub fn status_of<'a>(raw: &'a Value, k: &str) -> R<Option<&'a Value>> {
    match get_key(raw, "status")? {
        Some(status) => get_key(status, k),
        None => Ok(None),
    }
}
