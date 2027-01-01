//! JSON 칸을 하나씩 꺼내며 검사한다. 끝까지 남은 칸이 모르는 칸이다.

use serde_json::{Map, Value};

use crate::{Code, Refusal};

/// 모르는 칸의 이름은 화면에 남기는 것이라 보낸 쪽이 길게 늘이지 못하게 자른다.
const EXTRA: usize = 20;
const EXTRA_NAME: usize = 60;

pub struct Cells {
    code: Code,
    /// 칸 이름 앞에 붙일 말(`data.`)
    head: &'static str,
    map: Map<String, Value>,
}

impl Cells {
    pub fn envelope(map: Map<String, Value>) -> Cells {
        Cells { code: Code::BadEnvelope, head: "", map }
    }

    pub fn data(map: Map<String, Value>) -> Cells {
        Cells { code: Code::BadData, head: "data.", map }
    }

    /// 봉투 없이 온 본문. 칸 이름 앞에 붙일 말이 없다.
    pub fn plain(map: Map<String, Value>) -> Cells {
        Cells { code: Code::BadData, head: "", map }
    }

    pub fn bad(&self, key: &str, why: impl Into<String>) -> Refusal {
        Refusal { code: self.code, field: format!("{}{key}", self.head), detail: why.into() }
    }

    pub fn take(&mut self, key: &str) -> Option<Value> {
        self.map.remove(key)
    }

    /// 있으면 글자. null 도 글자가 아니다.
    fn text(&mut self, key: &str) -> Result<Option<String>, Refusal> {
        match self.take(key) {
            None => Ok(None),
            Some(Value::String(s)) => Ok(Some(s)),
            Some(_) => Err(self.bad(key, "글자가 아님")),
        }
    }

    /// 없어도 되는 한 줄. 있으면 비지 않고, 앞뒤 빈칸과 줄바꿈이 없고, `most` 자까지다.
    pub fn maybe_line(&mut self, key: &str, most: usize) -> Result<Option<String>, Refusal> {
        let Some(s) = self.text(key)? else { return Ok(None) };
        self.fits(key, &s, most)?;
        if s.trim() != s {
            return Err(self.bad(key, "앞뒤에 빈칸이 있음"));
        }
        if s.chars().any(|c| c.is_control() || matches!(c, '\u{2028}' | '\u{2029}')) {
            return Err(self.bad(key, "한 줄이 아님"));
        }
        Ok(Some(s))
    }

    pub fn line(&mut self, key: &str, most: usize) -> Result<String, Refusal> {
        self.maybe_line(key, most)?.ok_or_else(|| self.bad(key, "없음"))
    }

    /// 여러 줄. 줄바꿈과 탭 말고는 제어 글자가 없어야 한다(Postgres 는 NUL 을 담지 못한다).
    pub fn body(&mut self, key: &str, most: usize) -> Result<String, Refusal> {
        let s = self.text(key)?.ok_or_else(|| self.bad(key, "없음"))?;
        self.fits(key, &s, most)?;
        if s.chars().any(|c| c.is_control() && !matches!(c, '\n' | '\t')) {
            return Err(self.bad(key, "제어 글자가 있음. 줄 끝은 \\n 하나"));
        }
        Ok(s)
    }

    fn fits(&self, key: &str, s: &str, most: usize) -> Result<(), Refusal> {
        if s.trim().is_empty() {
            return Err(self.bad(key, "비었음"));
        }
        let now = s.chars().count();
        if now > most {
            return Err(self.bad(key, format!("{most}자까지. 지금 {now}자")));
        }
        Ok(())
    }

    /// 꺼내지 않고 남은 칸의 이름, 가나다순.
    pub fn extra(self) -> Vec<String> {
        let mut names: Vec<String> =
            self.map.keys().map(|k| format!("{}{}", self.head, k.chars().take(EXTRA_NAME).collect::<String>())).collect();
        names.sort();
        names.truncate(EXTRA);
        names
    }
}
