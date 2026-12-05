//! 원문 전부를 1024차원으로 넣어 `search.embeddings` 에 둔다.
//! 모델은 `models_url`(engram-models) 로만 부른다.
//! 조각 나누기와 벡터 글은 `engram-api/src/models.rs` 와 같은 규칙이다.

use std::io::Read;
use std::process::ExitCode;
use std::time::Duration;

use engram_cli::args::{Arg, Parser};
use engram_core::json::{self, Value};
use engram_core::pg::lit_str;
use engram_core::py;
use engram_core::url::urlsplit;
use engram_ops::pg::{Fail, Pg};
use engram_ops::{err, out};

const MODEL: &str = "nlpai-lab/KURE-v3";
const DIM: usize = 1024;
const CHUNK_CHARS: usize = 2000;
const BUDGET_CHARS: usize = 20000;
const ENCODE_DOCUMENT_SECONDS: u64 = 120;

/// 코드포인트 2,000자씩. 빈 글도 조각 하나다.
fn chunks(text: &str) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    if chars.is_empty() {
        return vec![String::new()];
    }
    chars.chunks(CHUNK_CHARS).map(|c| c.iter().collect()).collect()
}

fn bundles(sizes: &[(usize, usize)]) -> Vec<Vec<usize>> {
    let mut out: Vec<Vec<usize>> = Vec::new();
    let mut total = 0;
    for &(key, n) in sizes {
        match out.last_mut() {
            Some(last) if total + n <= BUDGET_CHARS => last.push(key),
            _ => {
                out.push(vec![key]);
                total = 0;
            }
        }
        total += n;
    }
    out
}

/// `float(v)` 하고 유한한지 본다.
fn finite_number(v: &Value) -> Result<f64, String> {
    let x = match v {
        Value::Float(f) => *f,
        Value::Int(n) => n.parse().map_err(|_| "OverflowError".to_owned())?,
        Value::Bool(b) => f64::from(u8::from(*b)),
        Value::Str(s) => py::strip(s).parse().map_err(|_| format!("ValueError: could not convert string to float: {}", py::repr(v)))?,
        _ => return Err("TypeError: float".to_owned()),
    };
    if x.is_finite() { Ok(x) } else { Err("ValueError: bad_vector".to_owned()) }
}

fn vector_sql(values: &Value) -> Result<String, String> {
    let Value::List(items) = values else { return Err("TypeError: object of type has no len()".to_owned()) };
    if items.len() != DIM {
        return Err("ValueError: bad_vector".to_owned());
    }
    let parts = items.iter().map(|v| finite_number(v).map(py::float_repr)).collect::<Result<Vec<_>, _>>()?;
    Ok(format!("'[{}]'::vector", parts.join(",")))
}

/// `ModelsClient(url).encode_document(texts)`.
struct Models {
    url: String,
}

impl Models {
    fn new(url: &str) -> Result<Models, String> {
        let wrong = "ValueError: models_url 은 http://127.0.0.1:포트 만 허용".to_owned();
        let parts = urlsplit(url).map_err(|_| wrong.clone())?;
        if parts.scheme.as_deref() != Some("http")
            || parts.hostname().as_deref() != Some("127.0.0.1")
            || !matches!(parts.port(), Ok(Some(p)) if p != 0)
        {
            return Err(wrong);
        }
        Ok(Models { url: url.trim_end_matches('/').to_owned() })
    }

    fn encode_document(&self, texts: &[&str]) -> Result<Vec<Value>, String> {
        let payload =
            Value::dict([("kind", Value::str("document")), ("texts", Value::List(texts.iter().map(|t| Value::str(*t)).collect()))]);
        let timeout = Duration::from_secs(ENCODE_DOCUMENT_SECONDS);
        let agent = ureq::AgentBuilder::new().timeout_connect(timeout).timeout_read(timeout).timeout_write(timeout).build();
        let resp = match agent
            .post(&format!("{}/embed", self.url))
            .set("Content-Type", "application/json")
            .send_string(&json::dumps(&payload, true, false))
        {
            Ok(resp) => resp,
            Err(ureq::Error::Status(code, _)) => return Err(format!("HTTPError: HTTP Error {code}")),
            Err(ureq::Error::Transport(t)) => return Err(format!("URLError: {t}")),
        };
        let mut raw = Vec::new();
        resp.into_reader().read_to_end(&mut raw).map_err(|e| format!("OSError: {e}"))?;
        let reply = json::loads_bytes(if raw.is_empty() { b"{}" } else { &raw }).map_err(|_| "JSONDecodeError".to_owned())?;
        match reply {
            Value::Dict(mut m) => match m.shift_remove("vectors") {
                Some(Value::List(v)) => Ok(v),
                Some(_) => Err("TypeError: vectors".to_owned()),
                None => Err("ValueError: bad_models_reply".to_owned()),
            },
            _ => Err("ValueError: bad_models_reply".to_owned()),
        }
    }
}

enum Stop {
    Reject(String),
    Crash(String),
}

fn db(f: Fail) -> Stop {
    match f {
        Fail::Reject(r) => Stop::Reject(r),
        other => Stop::Crash(other.to_string()),
    }
}

/// `embed_documents(pg, host, epoch, encode)`. 원문 수를 돌려준다.
fn embed_documents(pg: &Pg, host: &str, epoch: &str, models: &Models) -> Result<usize, Stop> {
    let docs = pg.json("select id, text from core.documents order by id").map_err(db)?;
    let Value::List(docs) = docs else { return Err(Stop::Crash("TypeError: docs".to_owned())) };
    let mut pieces: Vec<(String, usize, String)> = Vec::new();
    for d in &docs {
        let Value::Dict(m) = d else { return Err(Stop::Crash("TypeError: doc".to_owned())) };
        let id = match m.get("id") {
            Some(Value::Int(n)) => n.clone(),
            _ => return Err(Stop::Crash("KeyError: 'id'".to_owned())),
        };
        let Some(Value::Str(text)) = m.get("text") else { return Err(Stop::Crash("TypeError: text".to_owned())) };
        for (n, part) in chunks(text).into_iter().enumerate() {
            pieces.push((id.clone(), n, part));
        }
    }
    let sizes: Vec<(usize, usize)> = pieces.iter().enumerate().map(|(i, p)| (i, p.2.chars().count())).collect();
    let mut vectors = Vec::with_capacity(pieces.len());
    for call in bundles(&sizes) {
        let texts: Vec<&str> = call.iter().filter_map(|&i| pieces.get(i).map(|p| p.2.as_str())).collect();
        let got = models.encode_document(&texts).map_err(Stop::Crash)?;
        if got.len() != call.len() {
            return Err(Stop::Crash("ValueError: bad_vector".to_owned()));
        }
        vectors.extend(got);
    }
    let model = lit_str(MODEL);
    let mut script = vec!["begin;".to_owned(), format!("select kb.assert_writable({}, {epoch});", lit_str(host))];
    for ((doc, n, _), v) in pieces.iter().zip(&vectors) {
        let vec = vector_sql(v).map_err(Stop::Crash)?;
        script.push(format!(
            "insert into search.embeddings (document_id, chunk_no, model, embedding) values ({doc}, {n}, {model}, {vec}) \
             on conflict (document_id, chunk_no, model) do update set embedding = excluded.embedding;"
        ));
    }
    script.push("commit;".to_owned());
    pg.run(&(script.join("\n") + "\n")).map_err(db)?;
    Ok(docs.len())
}

fn run() -> Result<u8, String> {
    let p = Parser {
        prog: "engram-embed".to_owned(),
        about: "",
        args: vec![engram_ops::help_arg(), Arg::opt("--config").req(), Arg::opt("--db")],
        sub: None,
    };
    let a = match engram_ops::parse(&p, &engram_ops::args()) {
        Ok(a) => a,
        Err(code) => return Ok(code as u8),
    };
    let raw = engram_core::pyos::load_config(a.str("config").unwrap_or("")).map_err(|e| e.to_string())?;
    let pg = Pg::new(&raw, a.str("db")).map_err(|e| e.to_string())?;
    let host = match raw.get("primary_host") {
        Some(toml::Value::String(s)) => s.clone(),
        Some(_) => return Err("TypeError: primary_host".to_owned()),
        None => return Err("KeyError: 'primary_host'".to_owned()),
    };
    let epoch = match raw.get("epoch") {
        Some(toml::Value::Integer(n)) => n.to_string(),
        Some(toml::Value::String(s)) => py::parse_int(s).ok_or("ValueError: epoch")?,
        _ => return Err("KeyError: 'epoch'".to_owned()),
    };
    let url = match raw.get("models_url") {
        Some(toml::Value::String(s)) if !s.is_empty() => s.clone(),
        _ => return Err("models_url 이 없습니다. 모델 서버(engram-models) 주소가 있어야 넣을 수 있습니다.".to_owned()),
    };
    let models = Models::new(&url)?;
    match embed_documents(&pg, &host, &epoch, &models) {
        Ok(n) => {
            out(&format!("임베딩 {n}개"));
            Ok(0)
        }
        Err(Stop::Reject(reason)) => {
            err(&format!("engram-embed: 넣지 않았습니다 ({reason})"));
            Ok(1)
        }
        Err(Stop::Crash(e)) => Err(e),
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(code) => ExitCode::from(code),
        Err(e) => {
            err(&format!("engram-embed: {e}"));
            ExitCode::from(1)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chunks_and_bundles() {
        assert_eq!(chunks("").len(), 1);
        assert_eq!(chunks(&"가".repeat(2001)).len(), 2);
        assert_eq!(chunks(&"😀".repeat(2001)).len(), 2);
        assert_eq!(bundles(&[(0, 5000), (1, 9000), (2, 2000), (3, 2000), (4, 25000), (5, 1)]), vec![vec![0, 1, 2, 3], vec![4], vec![5]]);
    }
}
