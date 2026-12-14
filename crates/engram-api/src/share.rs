//! 노트 공유 링크(소유자만). 만들기 `POST /share`, 다시 내보내기 `POST /share/refresh`, 끊기 `POST /share/revoke`, 목록 `GET /shares`.
//! 네 경로 모두 owner 범위다(`engram_core::module::write_scope`·`read_scope`). 봇 토큰은 read·write 가 있어도 못 쓴다.
//! 링크 글자(토큰)는 여기서 운영체제 난수로 만든다. DB 가 글자와 sha256 을 함께 두고, 목록(`GET /shares`)이 글자를 다시 내준다.
//! 공개 쪽(링크를 연 사람)은 이 API 를 거치지 않는다. 따로 도는 공유 서버가 `share.view`·`share.image` 만 부른다.

use std::io::Read;

use engram_core::json::Value;

use crate::App;
use crate::args::{first, need_int};
use crate::fail::{D, Fail, Q, R, bad};

/// 링크 토큰 바이트 수. 256비트라 추측할 수 없다.
const TOKEN_BYTES: usize = 32;

/// 공유 기간으로 받는 날 수. 없으면(`days` 칸 없음) 기본 7일, `0` 은 끝나지 않음.
const DAYS: [i64; 4] = [0, 1, 7, 30];
const DEFAULT_DAYS: i64 = 7;

/// URL 에 그대로 쓰는 base64(`-`, `_`, 채움 없음). 32바이트면 43자.
pub fn b64url(bytes: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for c in bytes.chunks(3) {
        let n = c.iter().enumerate().fold(0u32, |n, (i, b)| n | u32::from(*b) << (16 - 8 * i));
        for i in 0..=c.len() {
            out.push(A[(n >> (18 - 6 * i) & 63) as usize] as char);
        }
    }
    out
}

fn fresh_token() -> Result<String, Fail> {
    let mut buf = [0u8; TOKEN_BYTES];
    std::fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut buf)).map_err(|_| Fail::Crash("OSError"))?;
    Ok(b64url(&buf))
}

fn days_of(d: &D) -> R<Option<i64>> {
    let days = match d.get("days") {
        None | Some(Value::Null) => DEFAULT_DAYS,
        Some(Value::Int(n)) => n.parse::<i64>().unwrap_or(-1),
        Some(_) => -1,
    };
    if !DAYS.contains(&days) {
        return Err(bad("days 는 0(끝나지 않음), 1, 7, 30"));
    }
    Ok((days > 0).then_some(days))
}

impl App {
    /// 노트 `item` 의 공유 링크를 만든다. `{id, item_id, title, created_at, expires_at, images, token, path}`.
    /// `token` 은 목록(`shares`)에도 다시 나온다.
    pub async fn share_new(&self, d: D) -> R {
        let w = self.owner(&d)?;
        let item = need_int(&d, "item")?;
        let days = days_of(&d)?.map_or("null".to_owned(), |n| n.to_string());
        let token = fresh_token()?;
        let out = self.sj(&format!("select share.create({w}, {item}, '{token}', {days})")).await?;
        let Value::Dict(mut m) = out else { return Err(Fail::Crash("TypeError: share.create")) };
        m.insert("path".to_owned(), Value::str(format!("/s/{token}")));
        m.insert("token".to_owned(), Value::str(token));
        Ok(Value::Dict(m))
    }

    /// 다시 내보내기. 같은 주소의 사본을 지금 노트로 바꾼다. `{id, item_id, title, refreshed_at, images}`.
    pub async fn share_refresh(&self, d: D) -> R {
        let w = self.owner(&d)?;
        self.sj(&format!("select share.refresh({w}, {})", need_int(&d, "id")?)).await
    }

    /// 공유 끊기. 사본째 지운다. `{id, revoked}`.
    pub async fn share_revoke(&self, d: D) -> R {
        let w = self.owner(&d)?;
        self.sj(&format!("select share.revoke({w}, {})", need_int(&d, "id")?)).await
    }

    /// 공유 목록. `item` 이 있으면 그 노트 것만. 줄마다 링크 글자(`token`), 열어 본 횟수(`views`), 노트가 바뀌었는지(`stale`)가 있다.
    pub async fn shares(&self, q: &Q) -> R {
        let item = match first(q, "item") {
            None => "null".to_owned(),
            Some(s) => s.parse::<i64>().map_err(|_| bad("item 은 숫자"))?.to_string(),
        };
        self.sj(&format!("select share.list({item})")).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn b64url_matches_rfc4648() {
        // RFC 4648 10절 시험 값을 URL 글자로
        for (raw, want) in
            [("", ""), ("f", "Zg"), ("fo", "Zm8"), ("foo", "Zm9v"), ("foob", "Zm9vYg"), ("fooba", "Zm9vYmE"), ("foobar", "Zm9vYmFy")]
        {
            assert_eq!(b64url(raw.as_bytes()), want, "{raw}");
        }
        assert_eq!(b64url(&[0xfb, 0xff]), "-_8");
        assert_eq!(b64url(&[0u8; 32]).len(), 43);
    }

    #[test]
    fn tokens_are_fresh_and_url_safe() {
        let (a, b) = (fresh_token().unwrap(), fresh_token().unwrap());
        assert_ne!(a, b);
        assert!(a.len() == 43 && a.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_'), "{a}");
    }

    #[test]
    fn days_are_a_short_list() {
        let d = |v: Option<i64>| {
            let mut m = D::new();
            if let Some(v) = v {
                m.insert("days".to_owned(), Value::int(v.into()));
            }
            days_of(&m)
        };
        assert_eq!(d(None).unwrap(), Some(7));
        assert_eq!(d(Some(0)).unwrap(), None);
        assert_eq!(d(Some(30)).unwrap(), Some(30));
        assert!(d(Some(2)).is_err() && d(Some(-1)).is_err() && d(Some(366)).is_err());
    }
}
