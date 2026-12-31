//! 노트 공유 링크(소유자만). 만들기 `POST /share`, 다시 내보내기 `POST /share/refresh`, 끊기 `POST /share/revoke`, 목록 `GET /shares`.
//! 네 경로 모두 owner 범위다(`engram_core::module::write_scope`·`read_scope`). 봇 토큰은 read·write 가 있어도 못 쓴다.
//! 링크 글자(토큰)는 여기서 운영체제 난수로 만든다. DB 가 글자와 sha256 을 함께 두고, 목록(`GET /shares`)이 글자를 다시 내준다.
//! 공개 쪽(링크를 연 사람)은 이 API 를 거치지 않는다. 따로 도는 공유 서버가 `share.view`·`share.image`·`share.submit` 만 부른다.
//! 받는 링크(097): 만들기 `POST /share/form`, 받은 줄 `GET /shares/rows`, 표에 넣기 `POST /share/accept`,
//! 버리기 `POST /share/discard`, 마감 `POST /share/close`. 받은 줄이 노트로 넘어가는 길은 `share_accept` 하나다.
//! 자동 반영: 켜고 끄기 `POST /share/auto`. 켠 읽는 링크는 노트가 저장될 때마다 사본이 따라 바뀐다.
//! 읽는 링크 끝의 의견 칸: 켜기 `POST /share/comments`. 받기·받은 줄·표에 넣기·버리기·끄기(마감)는 받는 링크의 것을 그대로 쓴다.

use std::io::Read;

use engram_core::json::Value;

use crate::App;
use crate::args::{first, jsonb, need_int};
use crate::fail::{D, Fail, Q, R, bad, reject};
use crate::guard::secret_rule;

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

/// 줄 번호 목록 `rows`. 칸이 없으면 None(그 링크의 받은 줄 전부). 1~200개의 양의 정수만 받는다.
fn row_ids(d: &D) -> R<Option<Vec<i64>>> {
    let list = match d.get("rows") {
        None | Some(Value::Null) => return Ok(None),
        Some(Value::List(list)) if !list.is_empty() && list.len() <= 200 => list,
        Some(_) => return Err(bad("rows 는 줄 번호 1~200개")),
    };
    let id = |v: &Value| match v {
        Value::Int(n) if n.len() <= 18 => n.parse::<i64>().ok().filter(|n| *n > 0),
        _ => None,
    };
    list.iter().map(id).collect::<Option<Vec<i64>>>().map(Some).ok_or_else(|| bad("rows 는 줄 번호 1~200개"))
}

fn key<'a>(v: &'a Value, k: &str) -> Option<&'a Value> {
    match v {
        Value::Dict(m) => m.get(k),
        _ => None,
    }
}

fn id_array(ids: &[i64]) -> String {
    format!("array[{}]::bigint[]", ids.iter().map(i64::to_string).collect::<Vec<_>>().join(", "))
}

/// 받은 줄 가운데 넣을 것(`want`, 없으면 전부)을 비밀값 거르개로 가른다. `(넣을 줄 번호, 걸린 줄 [{id, rule}])`.
fn sift(rows: &[Value], want: Option<&[i64]>) -> (Vec<i64>, Vec<Value>) {
    let (mut clean, mut held) = (Vec::new(), Vec::new());
    for r in rows {
        let Some(Value::Int(n)) = key(r, "id") else { continue };
        let Ok(id) = n.parse::<i64>() else { continue };
        if want.is_some_and(|w| !w.contains(&id)) {
            continue;
        }
        let vals = match key(r, "vals") {
            Some(Value::List(v)) => v.as_slice(),
            _ => &[],
        };
        let hit = vals.iter().find_map(|v| match v {
            Value::Str(s) => secret_rule(s),
            _ => None,
        });
        match hit {
            Some(rule) => held.push(Value::dict([("id", Value::int(id.into())), ("rule", Value::str(rule))])),
            None => clean.push(id),
        }
    }
    (clean, held)
}

impl App {
    /// 노트 `item` 의 받는 링크를 만든다. `fields` 는 칸 정의 `[{name, format, options, required}]`(검사는 `share.form_create`).
    /// `fields` 대신 `type`(틀 이름)을 주면 질문이 그 틀의 칸이 되고 받은 줄은 그 틀의 항목이 된다(`share.form_create_for_type`).
    /// 답은 `share_new` 와 같이 `token`·`path` 가 붙는다. `token` 은 목록(`shares`)에도 다시 나온다.
    pub async fn share_form_new(&self, d: D) -> R {
        let w = self.owner(&d)?;
        let item = need_int(&d, "item")?;
        let days = days_of(&d)?.map_or("null".to_owned(), |n| n.to_string());
        let token = fresh_token()?;
        let tok = engram_core::pg::lit_str(&token);
        // `type` 이 있으면 틀로 받는 링크다. 칸 정의는 DB 가 그 틀의 칸에서 뜬다(`fields` 는 받지 않는다)
        let sql = match (d.get("type"), d.get("fields")) {
            (Some(Value::Str(t)), None) if !t.is_empty() && t.chars().count() <= 200 => {
                format!("select share.form_create_for_type({w}, {item}, {tok}, {days}, {})", engram_core::pg::lit_str(t))
            }
            (None, Some(fields @ Value::List(_))) => format!("select share.form_create({w}, {item}, {tok}, {days}, {})", jsonb(fields)),
            _ => return Err(bad("fields 나 type 가운데 하나")),
        };
        let Value::Dict(mut m) = self.sj(&sql).await? else { return Err(Fail::Crash("TypeError: share.form_create")) };
        m.insert("path".to_owned(), Value::str(format!("/s/{token}")));
        m.insert("token".to_owned(), Value::str(token));
        Ok(Value::Dict(m))
    }

    /// 받은 줄 함. `item` 이 있으면 그 노트의 받는 링크만. 링크마다 칸 정의와 아직 표에 안 넣은 줄.
    pub async fn share_rows(&self, q: &Q) -> R {
        let item = match first(q, "item") {
            None => "null".to_owned(),
            Some(s) => s.parse::<i64>().map_err(|_| bad("item 은 숫자"))?.to_string(),
        };
        self.sj(&format!("select share.inbox({item}, null)")).await
    }

    /// 받은 줄을 노트의 표에 넣는다. `{link, version, rows?}`. `rows` 가 없으면 그 링크의 받은 줄 전부.
    /// 틀로 받는 링크면 줄마다 그 틀의 항목을 만든다. 이때 `version` 은 없어도 되고, 틀에 안 맞아 남은 줄 번호가 `failed` 로 온다.
    /// 요청 본문의 비밀값 거르개는 받은 줄을 못 본다(줄은 DB 에 있다). 그래서 넣을 줄을 먼저 읽어 같은 규칙을 돌리고,
    /// 걸리지 않은 줄 번호만 `share.accept` 에 넘긴다. 걸린 줄은 함에 남고 답의 `held`(`[{id, rule}]`)로 알린다.
    /// 읽은 뒤에 들어온 줄은 번호를 넘기지 않았으니 들어가지 않는다.
    pub async fn share_accept(&self, d: D) -> R {
        let w = self.owner(&d)?;
        let link = need_int(&d, "link")?;
        // 판 번호는 노트의 표에 넣을 때만 쓴다. 없으면 `share.accept` 가 그 경우를 거절한다
        let version = if d.contains_key("version") { need_int(&d, "version")?.to_string() } else { "null".to_owned() };
        let want = row_ids(&d)?;
        let boxes = self.sj(&format!("select share.inbox(null, {link})")).await?;
        let first = match &boxes {
            Value::List(l) => l.first(),
            _ => None,
        };
        let Some(Value::List(rows)) = first.and_then(|b| key(b, "rows")) else { return Err(reject("not_found")) };
        let (clean, held) = sift(rows, want.as_deref());
        if clean.is_empty() {
            if held.is_empty() {
                return Err(reject("share_no_rows"));
            }
            return Ok(Value::dict([("accepted", Value::int(0)), ("held", Value::List(held))]));
        }
        let out = self.sj(&format!("select share.accept({w}, {link}, {}, {version})", id_array(&clean))).await?;
        let Value::Dict(mut m) = out else { return Err(Fail::Crash("TypeError: share.accept")) };
        m.insert("held".to_owned(), Value::List(held));
        Ok(Value::Dict(m))
    }

    /// 받은 줄 버리기. `{link, rows?}`. `rows` 가 없으면 전부. `{id, discarded}`.
    pub async fn share_discard(&self, d: D) -> R {
        let w = self.owner(&d)?;
        let link = need_int(&d, "link")?;
        let ids = row_ids(&d)?.map_or("null".to_owned(), |v| id_array(&v));
        self.sj(&format!("select share.discard({w}, {link}, {ids})")).await
    }

    /// 받는 링크 마감. 더 받지 않고 받은 줄은 남는다. `{id, closed}`.
    pub async fn share_close(&self, d: D) -> R {
        let w = self.owner(&d)?;
        self.sj(&format!("select share.close({w}, {})", need_int(&d, "id")?)).await
    }

    /// 읽는 링크 끝에 의견 칸을 켠다(껐던 링크면 다시 연다). `{id, open}`. 끄기는 `share_close` 다.
    pub async fn share_comments(&self, d: D) -> R {
        let w = self.owner(&d)?;
        self.sj(&format!("select share.comment_open({w}, {})", need_int(&d, "id")?)).await
    }

    /// 노트 `item` 의 공유 링크를 만든다. `{id, item_id, title, created_at, expires_at, images, token, path}`.
    /// `token` 은 목록(`shares`)에도 다시 나온다.
    pub async fn share_new(&self, d: D) -> R {
        let w = self.owner(&d)?;
        let item = need_int(&d, "item")?;
        let days = days_of(&d)?.map_or("null".to_owned(), |n| n.to_string());
        let token = fresh_token()?;
        let tok = engram_core::pg::lit_str(&token);
        let out = self.sj(&format!("select share.create({w}, {item}, {tok}, {days})")).await?;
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

    /// 읽는 링크의 「자동 반영」 켜고 끄기. `{id, on}`. 켠 링크는 노트가 저장될 때마다 사본이 따라 바뀐다(DB 트리거 `share.auto_sync`). `{id, auto}`.
    pub async fn share_auto(&self, d: D) -> R {
        let w = self.owner(&d)?;
        let Some(Value::Bool(on)) = d.get("on") else { return Err(bad("on 은 true 나 false")) };
        self.sj(&format!("select share.auto({w}, {}, {on})", need_int(&d, "id")?)).await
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
