use crate::expand;

/// `load_config(path).raw`. 안 되면 까닭을 글로 돌려준다.
pub fn load_config(path: &str) -> Result<toml::Table, String> {
    let bytes = std::fs::read(expand(path)).map_err(|e| e.to_string())?;
    let text = String::from_utf8(bytes).map_err(|e| e.to_string())?;
    text.parse().map_err(|e: toml::de::Error| e.to_string())
}
