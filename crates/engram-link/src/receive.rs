//! 들어온 메시지 하나를 받을지, 보관할지, 거절할지 정한다.

use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

use crate::cells::Cells;
use crate::{Body, Kind};

/// 메시지 하나의 상한(바이트). 한글 4만 자 본문이 `\uXXXX` 로 풀려 와도 든다.
pub const MAX: usize = 256 * 1024;
/// 모르는 종류를 보관하는 상한(바이트).
pub const KEEP_MAX: usize = 64 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Code {
    TooLarge,
    BadJson,
    BadEnvelope,
    WrongSource,
    KindNotAllowed,
    BadData,
    IdReused,
}

impl Code {
    pub const ALL: [Code; 7] =
        [Code::TooLarge, Code::BadJson, Code::BadEnvelope, Code::WrongSource, Code::KindNotAllowed, Code::BadData, Code::IdReused];

    pub fn name(self) -> &'static str {
        match self {
            Code::TooLarge => "too_large",
            Code::BadJson => "bad_json",
            Code::BadEnvelope => "bad_envelope",
            Code::WrongSource => "wrong_source",
            Code::KindNotAllowed => "kind_not_allowed",
            Code::BadData => "bad_data",
            Code::IdReused => "id_reused",
        }
    }

    pub fn status(self) -> u16 {
        match self {
            Code::TooLarge => 413,
            Code::BadJson | Code::BadEnvelope | Code::BadData => 400,
            Code::WrongSource | Code::KindNotAllowed => 403,
            Code::IdReused => 409,
        }
    }
}

/// 거절. 보낸 쪽이 바로 고칠 수 있게 어느 칸이 왜 틀렸는지 답한다. 들어온 값은 되돌려 적지 않는다.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refusal {
    pub code: Code,
    /// `data.title` 처럼. 칸 하나의 일이 아니면 비었다.
    pub field: String,
    pub detail: String,
}

impl Refusal {
    fn whole(code: Code, detail: impl Into<String>) -> Refusal {
        Refusal { code, field: String::new(), detail: detail.into() }
    }

    pub fn answer(&self) -> Value {
        json!({"error": self.code.name(), "field": self.field, "detail": self.detail})
    }
}

/// 봉투가 맞는 메시지. (`source`, `id`)가 한 번만 처리하는 열쇠다.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Received {
    pub source: String,
    pub id: String,
    /// 봉투의 `type`. 모르는 종류일 수 있어 글자로 둔다.
    pub kind: String,
    pub time: String,
    /// 내용의 지문. 받은 쪽이 `source`, `id` 와 함께 적어 두고 [`repeat`] 로 견준다.
    pub print: String,
    pub what: What,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum What {
    /// 아는 종류. `extra` 는 뜻을 모르는 칸의 이름이고 화면에 남긴다(20개, 이름마다 60자까지).
    Known { body: Body, extra: Vec<String> },
    /// 모르는 종류. 받은 원문을 그대로 보관만 한다.
    Parked,
}

/// `source` 는 토큰이 가리키는 연결의 이름(`/rondo`), `allowed` 는 그 연결이 보내도 되는 종류다.
/// 연결이 꺼졌는지는 부르기 전에 본다.
pub fn receive(raw: &[u8], source: &str, allowed: &[Kind]) -> Result<Received, Refusal> {
    if raw.len() > MAX {
        return Err(too_large(MAX));
    }
    let root: Value = serde_json::from_slice(raw).map_err(|_| Refusal::whole(Code::BadJson, "JSON 이 아님"))?;
    let Value::Object(map) = root else { return Err(Refusal::whole(Code::BadEnvelope, "JSON 객체가 아님")) };
    let mut c = Cells::envelope(map);

    if c.line("specversion", 10)? != "1.0" {
        return Err(c.bad("specversion", "1.0 이 아님"));
    }
    if c.line("source", 200)? != source {
        return Err(Refusal { code: Code::WrongSource, ..c.bad("source", "토큰의 연결과 다름") });
    }
    let id = c.line("id", 200)?;
    let name = c.line("type", 100)?;
    if !is_kind_name(&name) {
        return Err(c.bad("type", "context.read.v1 같은 모양이 아님"));
    }
    let time = c.line("time", 40)?;
    if !is_time(&time) {
        return Err(c.bad("time", "2026-12-27T14:00:00+09:00 같은 모양이 아님"));
    }
    let known = Kind::of(&name);
    // CloudEvents 에서는 이 칸이 없으면 JSON 이다. 모르는 종류는 무엇이 와도 원문만 둔다
    if c.take("datacontenttype").is_some_and(|t| t != "application/json") && known.is_some() {
        return Err(c.bad("datacontenttype", "application/json 이 아님"));
    }
    let data = c.take("data");
    let print = print_of(&name, data.as_ref());

    let Some(kind) = known else {
        if raw.len() > KEEP_MAX {
            return Err(too_large(KEEP_MAX));
        }
        return Ok(Received { source: source.to_owned(), id, kind: name, time, print, what: What::Parked });
    };
    let not_allowed = |why: &str| Refusal { code: Code::KindNotAllowed, field: "type".into(), detail: why.into() };
    if !allowed.contains(&kind) {
        return Err(not_allowed("이 연결에 허락하지 않은 종류"));
    }
    let data: Map<String, Value> = match data {
        Some(Value::Object(d)) => d,
        Some(_) => return Err(c.bad("data", "JSON 객체가 아님")),
        None => return Err(c.bad("data", "없음")),
    };
    let Some((body, inner)) = Body::read(kind, data)? else {
        return Err(not_allowed("보내는 종류가 아니라 읽는 종류"));
    };
    let mut extra = c.extra();
    extra.extend(inner);
    Ok(Received { source: source.to_owned(), id, kind: name, time, print, what: What::Known { body, extra } })
}

/// 같은 `source` 와 `id` 로 이미 받은 것(`before` 는 그때의 지문)이 또 왔을 때. 같은 내용이면 답만 하고 다시 처리하지 않는다.
pub fn repeat(before: &str, now: &Received) -> Result<(), Refusal> {
    if before == now.print {
        return Ok(());
    }
    Err(Refusal { code: Code::IdReused, field: "id".into(), detail: "같은 번호로 다른 내용이 이미 옴".into() })
}

fn too_large(most: usize) -> Refusal {
    Refusal::whole(Code::TooLarge, format!("{}KB 까지", most / 1024))
}

/// 종류와 내용의 SHA-256. 칸의 순서와 빈칸은 보지 않고 `time` 도 넣지 않는다(다시 보내며 시각을 새로 적어도 같은 것이다).
fn print_of(kind: &str, data: Option<&Value>) -> String {
    let mut data = data.cloned().unwrap_or(Value::Null);
    // 다른 크레이트가 preserve_order 를 켜면 온 순서가 남는다
    data.sort_all_objects();
    Sha256::digest(format!("{kind}\n{data}")).iter().map(|b| format!("{b:02x}")).collect()
}

/// 점으로 이은 영문 소문자와 숫자, 끝은 판(`v1`).
fn is_kind_name(name: &str) -> bool {
    let word = |w: &str| w.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit()) && w.starts_with(|c: char| c.is_ascii_lowercase());
    let Some((head, version)) = name.rsplit_once('.') else { return false };
    let number = version.strip_prefix('v').unwrap_or("");
    head.split('.').all(word) && !number.is_empty() && !number.starts_with('0') && number.bytes().all(|b| b.is_ascii_digit())
}

/// RFC 3339 의 때. 없는 날과 시간대 빠진 것을 거른다(DB 가 받을 때 처음 실패하지 않게).
pub(crate) fn is_time(s: &str) -> bool {
    let b = s.as_bytes();
    let num = |at: usize, len: usize| -> Option<u32> {
        let part = b.get(at..at + len)?;
        part.iter().all(u8::is_ascii_digit).then(|| part.iter().fold(0, |n, d| n * 10 + u32::from(d - b'0')))
    };
    let check = || -> Option<bool> {
        let (year, month, day) = (num(0, 4)?, num(5, 2)?, num(8, 2)?);
        let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
        let last = match month {
            2 => 28 + u32::from(leap),
            4 | 6 | 9 | 11 => 30,
            1..=12 => 31,
            _ => return None,
        };
        let marks = [(4, b'-'), (7, b'-'), (10, b'T'), (13, b':'), (16, b':')].iter().all(|(at, c)| b.get(*at) == Some(c));
        let clock = num(11, 2)? < 24 && num(14, 2)? < 60 && num(17, 2)? < 60;
        let mut at = 19;
        if b.get(at) == Some(&b'.') {
            let digits = b[at + 1..].iter().take_while(|d| d.is_ascii_digit()).count();
            if !(1..=9).contains(&digits) {
                return None;
            }
            at += 1 + digits;
        }
        let zone = match b.get(at)? {
            b'Z' => b.len() == at + 1,
            b'+' | b'-' => b.len() == at + 6 && b[at + 3] == b':' && num(at + 1, 2)? < 15 && num(at + 4, 2)? < 60,
            _ => false,
        };
        Some(year > 0 && marks && (1..=last).contains(&day) && clock && zone)
    };
    check().unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times() {
        for ok in ["2026-12-27T14:00:00+09:00", "2028-02-29T00:00:00Z", "2026-12-27T14:00:00.123456-03:30"] {
            assert!(is_time(ok), "{ok}");
        }
        for bad in [
            "",
            "2026-12-27",
            "2026-12-27T14:00:00",
            "2026-02-29T00:00:00Z",
            "2026-13-01T00:00:00Z",
            "2026-12-27T24:00:00Z",
            "2026-12-27 14:00:00Z",
            "2026-12-27T14:00:00.Z",
            "2026-12-27T14:00:00Zz",
            "2026-12-27T14:00:00+0900",
            "2026-12-27T14:00:00+09:0",
            "0000-01-01T00:00:00Z",
            "가나-12-27T14:00:00Z",
        ] {
            assert!(!is_time(bad), "{bad}");
        }
    }

    #[test]
    fn kind_names() {
        for ok in ["work.result.v1", "a.v12", "photo.add.now.v2"] {
            assert!(is_kind_name(ok), "{ok}");
        }
        for bad in
            ["work.result", "work.result.v0", "work.result.v", "Work.result.v1", ".v1", "work..v1", "v1", "work result.v1", "work.1a.v1"]
        {
            assert!(!is_kind_name(bad), "{bad}");
        }
        assert!(Kind::ALL.iter().all(|k| is_kind_name(k.name()) && Kind::of(k.name()) == Some(*k)));
    }
}
