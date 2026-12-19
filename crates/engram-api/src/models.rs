//! 임베딩과 리랭커의 API 쪽. 모델은 `models_url` 로만 부른다.

use std::io::Read;
use std::time::Duration;

use engram_core::json::{self, Value};
use engram_core::pg::lit_str;
use engram_core::py;
use engram_core::url::urlsplit;
use indexmap::IndexSet;

use crate::App;
use crate::fail::{Fail, R};
use crate::limits::first_match;
use crate::value::{at, dict_of, i128_of, into_dict, list_of, text};

const MODEL: &str = "nlpai-lab/KURE-v3";
const DIM: usize = 1024;
const CHUNK_CHARS: usize = 2000;
const BUDGET_CHARS: usize = 20000;
// 리랭커는 한 건씩 돌고 시간이 건수와 글 길이에 비례한다(40건·2,000자면 7초쯤). 후보 수는 그대로 두고 넘기는 글을 줄인다
pub const KEYWORD_DOCS: usize = 40;
const VECTOR_DOCS: usize = 20;
/// 뜻 찾기 거리 하한. 코사인 거리(`<=>`, 0 같음 ~ 2 반대)가 이보다 먼 조각은 후보에서 뺀다.
/// 없는 말·오타에 가까운 200개가 그대로 붙던 것을 막는다. 12/18 운영 노트로 잰 가장 가까운 조각 거리:
/// 있는 말 20개 0.451~0.713, 없는 말·오타 10개 0.730~0.839. 그 사이에 둔다. 틈이 좁아 노트가 늘면 다시 잰다.
const NEAR_MAX_DIST: f64 = 0.72;
/// 리랭커에 넘기는 글의 길이. 낱말이 처음 나오는 곳의 `RANK_LEAD` 자 앞부터 자른다.
const RANK_CHARS: usize = 600;
const RANK_LEAD: usize = 150;
const READY_SECONDS: u64 = 2;
const ENCODE_DOCUMENT_SECONDS: u64 = 120;
/// 빈 벡터를 다시 채우는 간격. `ENGRAM_REFILL_SECONDS` 로 바꾼다. 모델 서버가 자주 흔들리는 기기에서 줄이고, 시험이 짧게 준다.
static REFILL_EVERY: std::sync::LazyLock<std::time::Duration> = std::sync::LazyLock::new(|| {
    let secs = std::env::var("ENGRAM_REFILL_SECONDS").ok().and_then(|s| s.parse().ok()).unwrap_or(600);
    std::time::Duration::from_secs(secs)
});
// 검색은 봇이 답을 기다린다. 합쳐서 cli.TIMEOUT 보다 짧아야 봇이 끊기기 전에 키워드로 찾은 것을 준다
const ENCODE_SECONDS: u64 = 10;
/// `/remember` 가 새 기억의 벡터를 기다리는 상한. 넘으면 비슷한 기억은 글자로만 찾고, 벡터는 `notes_later` 가 뒤에 만든다.
const LIKE_SECONDS: u64 = 3;
const RERANK_SECONDS: u64 = 15;

/// 임베딩 실패. `fill` 은 `Answered` 만 그 원문을 건너뛰고, 나머지는 채우기를 멈춘다.
#[derive(Debug)]
pub enum EmbedFail {
    /// `ValueError`, `HTTPError`. 모델 서버가 답은 했다.
    Answered,
    /// `OSError`, `TypeError`.
    Stopped(&'static str),
    /// `KbReject`, `PgError`.
    Db,
}

impl EmbedFail {
    fn name(&self) -> &'static str {
        match self {
            EmbedFail::Answered => "ValueError",
            EmbedFail::Stopped(name) => name,
            EmbedFail::Db => "PgError",
        }
    }
}

impl From<Fail> for EmbedFail {
    fn from(f: Fail) -> EmbedFail {
        match f {
            Fail::Crash(name) => EmbedFail::Stopped(name),
            _ => EmbedFail::Db,
        }
    }
}

impl From<engram_core::pg::PgFail> for EmbedFail {
    fn from(_: engram_core::pg::PgFail) -> EmbedFail {
        EmbedFail::Db
    }
}

pub struct Models {
    url: String,
}

impl Models {
    /// 127.0.0.1 모델 서버에만 글과 질의를 넘긴다.
    pub fn new(url: &str) -> Result<Models, String> {
        let wrong = "models_url 은 http://127.0.0.1:포트 만 허용";
        let parts = urlsplit(url).map_err(|_| wrong)?;
        if parts.scheme.as_deref() != Some("http")
            || parts.hostname().as_deref() != Some("127.0.0.1")
            || !matches!(parts.port(), Ok(Some(p)) if p != 0)
        {
            return Err(wrong.to_owned());
        }
        Ok(Models { url: url.trim_end_matches('/').to_owned() })
    }

    pub async fn ready(&self) -> bool {
        let url = format!("{}/health", self.url);
        let got = tokio::task::spawn_blocking(move || {
            let timeout = Duration::from_secs(READY_SECONDS);
            let agent = ureq::AgentBuilder::new().timeout_connect(timeout).timeout_read(timeout).build();
            let resp = agent.get(&url).call().ok()?;
            if resp.status() != 200 {
                return None;
            }
            let mut raw = Vec::new();
            resp.into_reader().read_to_end(&mut raw).ok()?;
            json::loads_bytes(if raw.is_empty() { b"{}" } else { &raw }).ok()
        });
        match got.await {
            Ok(Some(Value::Dict(body))) => body.get("ok") == Some(&Value::Bool(true)),
            _ => false,
        }
    }

    async fn post(&self, path: &str, payload: Value, key: &'static str, seconds: u64) -> Result<Value, EmbedFail> {
        let url = format!("{}{path}", self.url);
        let body = json::dumps(&payload, true, false);
        let worked = tokio::task::spawn_blocking(move || {
            let timeout = Duration::from_secs(seconds);
            let agent = ureq::AgentBuilder::new().timeout_connect(timeout).timeout_read(timeout).timeout_write(timeout).build();
            let resp = match agent.post(&url).set("Content-Type", "application/json").send_string(&body) {
                Ok(resp) => resp,
                Err(ureq::Error::Status(..)) => return Err(EmbedFail::Answered),
                Err(ureq::Error::Transport(_)) => return Err(EmbedFail::Stopped("OSError")),
            };
            let mut raw = Vec::new();
            resp.into_reader().read_to_end(&mut raw).map_err(|_| EmbedFail::Stopped("OSError"))?;
            match json::loads_bytes(if raw.is_empty() { b"{}" } else { &raw }) {
                Ok(Value::Dict(mut reply)) => reply.shift_remove(key).ok_or(EmbedFail::Answered),
                _ => Err(EmbedFail::Answered),
            }
        });
        worked.await.map_err(|_| EmbedFail::Stopped("OSError"))?
    }

    async fn embed(&self, kind: &str, texts: Vec<String>, seconds: u64) -> Result<Value, EmbedFail> {
        let texts = Value::List(texts.into_iter().map(Value::Str).collect());
        self.post("/embed", Value::dict([("kind", Value::str(kind)), ("texts", texts)]), "vectors", seconds).await
    }

    async fn rerank(&self, query: &str, texts: Vec<String>) -> Result<Value, EmbedFail> {
        let texts = Value::List(texts.into_iter().map(Value::Str).collect());
        self.post("/rerank", Value::dict([("query", Value::str(query)), ("texts", texts)]), "scores", RERANK_SECONDS).await
    }
}

/// `len(got)`. null 답은 `TypeError` 라 원문을 건너뛰지 않고 멈춘다. 그 밖의 모양은 `ValueError` 로 끝난다.
fn reply_list(v: Value) -> Result<Vec<Value>, EmbedFail> {
    match v {
        Value::List(items) => Ok(items),
        Value::Str(_) | Value::Dict(_) => Err(EmbedFail::Answered),
        _ => Err(EmbedFail::Stopped("TypeError")),
    }
}

/// `float(v)` 하고 유한한지 본다.
fn finite_number(v: &Value) -> Result<f64, EmbedFail> {
    let x = match v {
        Value::Float(f) => *f,
        Value::Int(n) => n.parse().map_err(|_| EmbedFail::Answered)?,
        Value::Bool(b) => f64::from(u8::from(*b)),
        Value::Str(s) => py::strip(s).parse().map_err(|_| EmbedFail::Answered)?,
        _ => return Err(EmbedFail::Stopped("TypeError")),
    };
    if x.is_finite() { Ok(x) } else { Err(EmbedFail::Answered) }
}

fn vector_sql(values: &Value) -> Result<String, EmbedFail> {
    let items = match values {
        Value::List(items) => items,
        Value::Str(_) | Value::Dict(_) => return Err(EmbedFail::Answered),
        _ => return Err(EmbedFail::Stopped("TypeError")),
    };
    if items.len() != DIM {
        return Err(EmbedFail::Answered);
    }
    let parts = items.iter().map(|v| finite_number(v).map(py::float_repr)).collect::<Result<Vec<_>, _>>()?;
    Ok(format!("'[{}]'::vector", parts.join(",")))
}

/// 코드포인트 2,000자씩. 빈 글도 조각 하나다.
fn chunks(text: &str) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    if chars.is_empty() {
        return vec![String::new()];
    }
    chars.chunks(CHUNK_CHARS).map(|c| c.iter().collect()).collect()
}

fn bundles<T: Clone>(sizes: &[(T, usize)]) -> Vec<Vec<T>> {
    let mut out: Vec<Vec<T>> = Vec::new();
    let mut total = 0;
    for (key, n) in sizes {
        if out.is_empty() || total + n > BUDGET_CHARS {
            out.push(Vec::new());
            total = 0;
        }
        out.last_mut().expect("바로 위에서 넣었다").push(key.clone());
        total += n;
    }
    out
}

fn missing_sql() -> String {
    // offset 0 이 없으면 플래너가 need 를 조각 행마다 다시 계산해 긴 원문의 length 를 수백 번 센다
    format!(
        "from (select id, greatest(1, ceil(length(text) / {CHUNK_CHARS}.0)) as need from core.documents offset 0) d \
         where (select count(*) from search.embeddings e where e.document_id = d.id \
         and e.model = {} and e.chunk_no < d.need) < d.need",
        lit_str(MODEL)
    )
}

/// 지금 글의 벡터가 없거나 옛 글의 것인 노트. 글은 `search.note_text`(제목과 본문)다.
fn missing_notes_sql() -> String {
    format!(
        "from (select id, md5(search.note_text(title, body)) as sha, \
         greatest(1, ceil(length(search.note_text(title, body)) / {CHUNK_CHARS}.0)) as need \
         from core.items where kind = 'note' offset 0) d \
         where (select count(*) from search.note_embeddings e where e.item_id = d.id \
         and e.model = {} and e.text_md5 = d.sha and e.chunk_no < d.need) < d.need",
        lit_str(MODEL)
    )
}

/// 노트는 지금 글의 벡터(`search.note_embeddings`)에서, 할 일과 일정은 원문 벡터(`search.embeddings`)에서 가까운 조각을 고른다.
/// `only` 는 `core.items i` 에 거는 조건이다(원고 한정). 있으면 그 글 안에서만 고르고, 그 글만 돌려준다.
fn near_sql(vec: &str, only: Option<&str>) -> String {
    let model = lit_str(MODEL);
    let only = only.map_or(String::new(), |cond| format!(" and {cond}"));
    // 작업일지(log)는 찾기에 나오지 않는다. 작업판의 그 일 페이지에서 본다
    // 휴지통(cancelled)에 든 노트와 일정도 나오지 않는다. 취소한 할 일은 남는다(search.find_items 와 같다)
    let live = "not (i.kind in ('note', 'event') and coalesce((\
         select s.changes_slim ->> 'status' from core.item_events s where s.item_id = i.id and s.changes_slim ? 'status' \
         order by s.occurred_at desc, s.version desc limit 1), '') = 'cancelled')";
    let items = format!("{only} and i.kind not in ('log', 'note') and {live}");
    // 노트와 작업일지의 원문이 가까운 200개 자리를 차지하지 않게, 고르기 전에 뺀다
    let docs = format!(
        " and document_id in (select i.document_id from core.items i where i.kind not in ('log', 'note'){only} \
         union select e.document_id from core.item_events e join core.items i on i.id = e.item_id \
         where e.document_id is not null and i.kind not in ('log', 'note'){only})"
    );
    // ponytail: 벡터가 지금 글의 것인지(text_md5)는 여기서 안 본다. 고친 직후 다시 만들기 전까지는 옛 글의 벡터로 나올 수 있다.
    // 그게 문제면 near_n 에 md5 비교를 더한다(찾을 때마다 노트 전체의 md5 를 센다)
    format!(
        "with near as (\
         select document_id, chunk_no, (embedding <=> {vec}) as dist from search.embeddings \
         where model = {model}{docs} \
         order by embedding <=> {vec} limit 200), \
         best as (select distinct on (document_id) document_id, chunk_no, dist from near \
         where dist <= {NEAR_MAX_DIST} order by document_id, dist, chunk_no), \
         linked as (\
         select b.document_id, b.chunk_no, b.dist, i.id as item_id, i.title \
         from best b join core.items i on i.document_id = b.document_id{items} \
         union \
         select b.document_id, b.chunk_no, b.dist, i.id, i.title \
         from best b join core.item_events e on e.document_id = b.document_id \
         join core.items i on i.id = e.item_id where e.document_id is not null{items}), \
         near_n as (\
         select n.item_id, n.chunk_no, (n.embedding <=> {vec}) as dist from search.note_embeddings n \
         join core.items i on i.id = n.item_id \
         where n.model = {model}{only} and i.kind = 'note' and {live} \
         order by n.embedding <=> {vec} limit 200), \
         best_n as (select distinct on (item_id) item_id, chunk_no, dist from near_n \
         where dist <= {NEAR_MAX_DIST} order by item_id, dist, chunk_no) \
         select l.item_id, l.document_id, l.title, \
         substr(d.text, l.chunk_no * {CHUNK_CHARS} + 1, {CHUNK_CHARS}) as chunk_text, l.dist as score \
         from linked l join core.documents d on d.id = l.document_id \
         union all \
         select i.id, i.document_id, i.title, \
         substr(search.note_text(i.title, i.body), b.chunk_no * {CHUNK_CHARS} + 1, {CHUNK_CHARS}), b.dist \
         from best_n b join core.items i on i.id = b.item_id \
         order by score, document_id desc, item_id"
    )
}

/// 글마다 2,000자 조각으로 나눠 벡터를 받는다. `(글 id, 조각 번호, 벡터 SQL)`.
async fn embed_texts(models: &Models, rows: &[(i128, String)], seconds: u64) -> Result<Vec<(i128, usize, String)>, EmbedFail> {
    let mut pieces = Vec::new();
    for (id, text) in rows {
        for (n, part) in chunks(text).into_iter().enumerate() {
            pieces.push((*id, n, part));
        }
    }
    let sizes: Vec<(usize, usize)> = pieces.iter().enumerate().map(|(i, p)| (i, p.2.chars().count())).collect();
    let mut vectors = Vec::with_capacity(pieces.len());
    for call in bundles(&sizes) {
        let texts = call.iter().map(|&i| pieces[i].2.clone()).collect::<Vec<_>>();
        let got = reply_list(models.embed("document", texts, seconds).await?)?;
        if got.len() != call.len() {
            return Err(EmbedFail::Answered);
        }
        vectors.extend(got);
    }
    pieces.iter().zip(&vectors).map(|((id, n, _), v)| Ok((*id, *n, vector_sql(v)?))).collect()
}

/// 원문마다 앞의 `limit` 개만 남긴다. 같은 원문의 줄은 함께 남는다.
pub fn cut_documents(hits: Vec<Value>, limit: usize) -> R<Vec<Value>> {
    let mut keep: IndexSet<String> = IndexSet::new();
    let mut out = Vec::new();
    for hit in hits {
        let doc = json::dumps(at(&hit, "document_id")?, false, false);
        if !keep.contains(&doc) {
            if keep.len() >= limit {
                continue;
            }
            keep.insert(doc);
        }
        out.push(hit);
    }
    Ok(out)
}

fn rerank_pool(keyword: Vec<Value>, vector: Vec<Value>) -> R<Vec<Value>> {
    let key = |hit: &Value| -> R<String> {
        Ok(format!("{}|{}", json::dumps(at(hit, "item_id")?, false, false), json::dumps(at(hit, "document_id")?, false, false)))
    };
    let mut out = cut_documents(keyword, KEYWORD_DOCS)?;
    let mut seen = out.iter().map(key).collect::<R<IndexSet<String>>>()?;
    for hit in cut_documents(vector, VECTOR_DOCS)? {
        if seen.insert(key(&hit)?) {
            out.push(hit);
        }
    }
    Ok(out)
}

fn rank_text(query: &str, hit: &Value) -> R<String> {
    if let Some(Value::Str(chunk)) = dict_of(hit)?.get("chunk_text") {
        return Ok(rank_window(chunk, query));
    }
    let parts = chunks(text(hit, "document_text")?);
    let found = if parts.len() > 1 { first_match(&parts, query).map_or(0, |h| h.index) } else { 0 };
    Ok(rank_window(&parts[found], query))
}

/// 조각에서 낱말이 든 곳 둘레만 잘라 준다. 낱말이 없으면(뜻으로만 맞은 조각) 어디가 맞는 곳인지 몰라 조각을 통째로 준다.
fn rank_window(chunk: &str, query: &str) -> String {
    let chars: Vec<char> = engram_core::nfc(chunk).chars().collect();
    if chars.len() <= RANK_CHARS {
        return chunk.to_owned();
    }
    let Some(hit) = first_match(&[chunk.to_owned()], query) else { return chunk.to_owned() };
    let from = hit.start.saturating_sub(RANK_LEAD).min(chars.len() - RANK_CHARS);
    chars[from..from + RANK_CHARS].iter().collect()
}

impl App {
    pub fn models(&self) -> Option<&Models> {
        self.models.get()
    }

    pub async fn count_missing(&self) -> Result<i64, Fail> {
        // 노트 벡터는 세지 않는다. 노트는 쓰기마다(`notes_later`), 붙을 때와 원문을 채울 때(`fill_missing`) 같이 채운다
        let n = self.pg.scalar(&format!("select count(*) {}", missing_sql())).await?;
        n.parse().map_err(|_| Fail::Crash("ValueError"))
    }

    async fn embed_documents(&self, models: &Models, ids: &[i128]) -> Result<usize, EmbedFail> {
        if ids.is_empty() {
            return Ok(0);
        }
        let list = ids.iter().map(i128::to_string).collect::<Vec<_>>().join(",");
        let docs = self.pg.json(&format!("select id, text from core.documents where id in ({list}) order by id")).await?;
        let docs = list_of(&docs)?;
        let rows = docs.iter().map(|d| Ok((i128_of(at(d, "id")?)?, text(d, "text")?.to_owned()))).collect::<R<Vec<_>>>()?;
        let model = lit_str(MODEL);
        let mut script = vec!["begin;".to_owned(), format!("select kb.assert_writable({}, {});", lit_str(&self.me), self.epoch)];
        for (doc, n, vec) in embed_texts(models, &rows, ENCODE_DOCUMENT_SECONDS).await? {
            script.push(format!(
                "insert into search.embeddings (document_id, chunk_no, model, embedding) \
                 values ({doc}, {n}, {model}, {vec}) \
                 on conflict (document_id, chunk_no, model) do update set embedding = excluded.embedding;"
            ));
        }
        script.push("commit;".to_owned());
        self.pg.run(&(script.join("\n") + "\n")).await?;
        Ok(docs.len())
    }

    /// 노트의 지금 글로 벡터를 다시 만든다. 옛 조각은 지우고 넣는다(글이 짧아지면 남는 조각이 없게).
    async fn embed_notes(&self, models: &Models, ids: &[i128], seconds: u64) -> Result<usize, EmbedFail> {
        if ids.is_empty() {
            return Ok(0);
        }
        let list = ids.iter().map(i128::to_string).collect::<Vec<_>>().join(",");
        let notes = self
            .pg
            .json(&format!(
                "select id, search.note_text(title, body) as text, md5(search.note_text(title, body)) as sha \
                 from core.items where kind = 'note' and id in ({list}) order by id"
            ))
            .await?;
        let notes = list_of(&notes)?;
        let rows = notes.iter().map(|d| Ok((i128_of(at(d, "id")?)?, text(d, "text")?.to_owned()))).collect::<R<Vec<_>>>()?;
        let vectors = embed_texts(models, &rows, seconds).await?;
        let model = lit_str(MODEL);
        let mut script = vec!["begin;".to_owned(), format!("select kb.assert_writable({}, {});", lit_str(&self.me), self.epoch)];
        for d in notes {
            let id = i128_of(at(d, "id")?)?;
            let sha = lit_str(text(d, "sha")?);
            script.push(format!("delete from search.note_embeddings where item_id = {id} and model = {model};"));
            for (_, n, vec) in vectors.iter().filter(|v| v.0 == id) {
                script.push(format!(
                    "insert into search.note_embeddings (item_id, chunk_no, model, text_md5, embedding) \
                     values ({id}, {n}, {model}, {sha}, {vec}) \
                     on conflict (item_id, chunk_no, model) do update set text_md5 = excluded.text_md5, embedding = excluded.embedding;"
                ));
            }
        }
        script.push("commit;".to_owned());
        self.pg.run(&(script.join("\n") + "\n")).await?;
        Ok(notes.len())
    }

    /// 방금 남긴 기억의 벡터를 `LIKE_SECONDS` 안에 만들어 본다(`core.memory_like` 의 뜻 찾기가 이 벡터를 쓴다).
    /// 모델이 없거나 늦거나 실패해도 남기기는 그대로 간다.
    pub async fn embed_for_like(&self, ids: &[i128]) {
        let Some(models) = self.models() else { return };
        match tokio::time::timeout(Duration::from_secs(LIKE_SECONDS), self.embed_notes(models, ids, LIKE_SECONDS)).await {
            Ok(Ok(_)) => {}
            Ok(Err(e)) => say!("비슷한 기억 벡터 보류 {}", e.name()),
            Err(_) => say!("비슷한 기억 벡터 보류 늦음"),
        }
    }

    async fn embed_some(&self, models: &Models, ids: &[i128], notes: bool) -> Result<usize, EmbedFail> {
        if notes { self.embed_notes(models, ids, ENCODE_DOCUMENT_SECONDS).await } else { self.embed_documents(models, ids).await }
    }

    async fn index_document(&self, document_id: i128) {
        let Some(models) = self.models() else { return };
        if self.embed_documents(models, &[document_id]).await.is_err() {
            say!("임베딩 보류 document={document_id}");
        }
    }

    /// 쉬던 모델 서버는 처음 불리면 느리다. 기록은 이미 DB 에 커밋됐으니 그 답을 기다리지 않고 응답한다.
    /// ponytail: 쓰기마다 작업 하나다. 모델 서버가 멈추면 120초씩 쌓이니, 쓰기가 몰리면 작업 줄 하나로 바꾼다
    pub fn index_later(self: &std::sync::Arc<Self>, document_id: Option<&Value>) {
        let id = match document_id {
            Some(Value::Int(n)) if n != "0" => n.parse::<i128>().ok(),
            _ => None,
        };
        let Some(id) = id else { return };
        let app = self.clone();
        tokio::spawn(async move { app.index_document(id).await });
    }

    async fn fill(&self, models: &Models, ids: &[i128], notes: bool) -> Result<(usize, Vec<i128>), EmbedFail> {
        if ids.is_empty() {
            return Ok((0, Vec::new()));
        }
        let list = ids.iter().map(i128::to_string).collect::<Vec<_>>().join(",");
        let sizes = if notes {
            format!("select id, length(search.note_text(title, body)) as n from core.items where id in ({list}) order by id")
        } else {
            format!("select id, length(text) as n from core.documents where id in ({list}) order by id")
        };
        let sizes = self.pg.json(&sizes).await?;
        let sizes = list_of(&sizes)?.iter().map(|r| Ok((i128_of(at(r, "id")?)?, i128_of(at(r, "n")?)? as usize))).collect::<R<Vec<_>>>()?;
        let (mut done, mut skipped) = (0, Vec::new());
        for group in bundles(&sizes) {
            match self.embed_some(models, &group, notes).await {
                Ok(n) => {
                    done += n;
                    self.forget_missing();
                    continue;
                }
                Err(EmbedFail::Answered) if group.len() == 1 => {
                    skipped.extend(group);
                    continue;
                }
                Err(EmbedFail::Answered) => {}
                Err(e) => return Err(e),
            }
            for one in group {
                match self.embed_some(models, &[one], notes).await {
                    Ok(n) => done += n,
                    Err(EmbedFail::Answered) => skipped.push(one),
                    Err(e) => return Err(e),
                }
            }
            self.forget_missing();
        }
        Ok((done, skipped))
    }

    /// 모델이 붙을 때와, `/health` 가 빈 벡터를 셀 때 부른다. 모델 서버가 잠깐 죽어 놓친 원문을 다시 띄우지 않고도 채운다.
    /// ponytail: 모델이 끝내 못 읽는 원문은 10분마다 다시 넣어 보고 로그 한 줄을 남긴다. 그런 원문이 쌓이면 건너뛴 id 를 기억한다
    pub fn fill_later(self: &std::sync::Arc<Self>) {
        // 모델이 붙기 전의 `/health` 가 채운 셈 치고 10분을 닫으면, 붙을 때의 채우기가 건너뛰어진다
        if self.models().is_none() {
            return;
        }
        let app = self.clone();
        tokio::spawn(async move {
            let Ok(mut last) = app.refill.try_lock() else { return };
            if last.is_some_and(|t| t.elapsed() < *REFILL_EVERY) {
                return;
            }
            app.fill_missing().await;
            *last = Some(std::time::Instant::now());
        });
    }

    async fn fill_missing(&self) {
        self.fill_missing_of(false).await;
        let _one = self.notes_fill.lock().await;
        self.fill_missing_of(true).await;
    }

    /// 빈 벡터를 채운다. `notes` 면 지금 글의 벡터가 없는 노트, 아니면 원문.
    async fn fill_missing_of(&self, notes: bool) {
        let Some(models) = self.models() else { return };
        let (what, missing) = if notes { ("note", missing_notes_sql()) } else { ("document", missing_sql()) };
        let walk = async {
            let rows = self.pg.json(&format!("select d.id {missing} order by d.id")).await?;
            let ids = list_of(&rows)?.iter().map(|r| i128_of(at(r, "id")?)).collect::<R<Vec<_>>>()?;
            self.fill(models, &ids, notes).await
        };
        match walk.await {
            Err(_) => say!("임베딩 보류 빈 벡터 채우기 멈춤"),
            // 노트는 쓰기마다 보므로 할 일이 없을 때는 로그를 남기지 않는다
            Ok((0, skipped)) if notes && skipped.is_empty() => {}
            Ok((done, skipped)) => {
                for id in &skipped {
                    say!("임베딩 보류 {what}={id}");
                }
                say!("빈 벡터 채움 {done} 건너뜀 {}{}", skipped.len(), if notes { " (노트)" } else { "" });
            }
        }
    }

    /// 쓰기 요청이 끝날 때마다 부른다. 노트는 원문 없이도 고쳐지므로(화면에서 고치기) 어느 쓰기든 지금 글과 벡터가 어긋난 노트를 찾아 다시 만든다.
    /// 도는 중에 또 불리면 `notes_stale` 만 세우고, 도는 쪽이 한 번 더 돈다.
    pub fn notes_later(self: &std::sync::Arc<Self>) {
        use std::sync::atomic::Ordering::SeqCst;
        if self.models().is_none() {
            return;
        }
        self.notes_stale.store(true, SeqCst);
        let app = self.clone();
        tokio::spawn(async move {
            let Ok(_one) = app.notes_fill.try_lock() else { return };
            while app.notes_stale.swap(false, SeqCst) {
                app.fill_missing_of(true).await;
            }
        });
    }

    async fn near_items(&self, models: &Models, term: &str, only: Option<&str>) -> Result<Vec<Value>, EmbedFail> {
        let vecs = reply_list(models.embed("query", vec![term.to_owned()], ENCODE_SECONDS).await?)?;
        let [vec] = vecs.as_slice() else { return Ok(Vec::new()) };
        let rows = self.pg.json(&near_sql(&vector_sql(vec)?, only)).await?;
        reply_list(rows)
    }

    async fn order_hits(&self, models: &Models, query: &str, hits: Vec<Value>) -> Result<Vec<Value>, EmbedFail> {
        let mut groups: Vec<Value> = Vec::new();
        let mut by_doc: Vec<Vec<Value>> = Vec::new();
        let mut texts = Vec::new();
        for hit in hits {
            let doc = at(&hit, "document_id")?.clone();
            match groups.iter().position(|g| g == &doc) {
                Some(i) => by_doc[i].push(hit),
                None => {
                    texts.push(rank_text(query, &hit)?);
                    groups.push(doc);
                    by_doc.push(vec![hit]);
                }
            }
        }
        if groups.is_empty() {
            return Ok(Vec::new());
        }
        let scores = reply_list(models.rerank(query, texts).await?)?;
        if scores.len() != groups.len() {
            return Err(EmbedFail::Answered);
        }
        let mut ranked = Vec::with_capacity(groups.len());
        for ((doc, raw), rows) in groups.iter().zip(&scores).zip(by_doc) {
            ranked.push((finite_number(raw)?, i128_of(doc)?, rows));
        }
        ranked.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal).then(a.1.cmp(&b.1)));
        let mut out = Vec::new();
        for (value, _, mut rows) in ranked {
            let mut ordered = Vec::with_capacity(rows.len());
            for row in rows.drain(..) {
                ordered.push((i128_of(at(&row, "item_id")?)?, row));
            }
            ordered.sort_by_key(|x| x.0);
            for (_, row) in ordered {
                let mut row = into_dict(row)?;
                row.insert("score".into(), Value::Float(value));
                out.push(Value::Dict(row));
            }
        }
        Ok(out)
    }

    /// 모델이 멈춰도 찾기는 된다. 순서 매기기만 실패해도 벡터로 찾은 것까지 돌려준다.
    pub async fn ranked(&self, term: &str, hits: Vec<Value>) -> (Vec<Value>, bool) {
        self.ranked_in(term, hits, None).await
    }

    /// `ranked` 인데 벡터 후보를 `only`(`core.items i` 에 거는 조건)에 맞는 글로 한정한다. 낱말 후보는 부르는 쪽이 걸러서 준다.
    pub async fn ranked_in(&self, term: &str, hits: Vec<Value>, only: Option<&str>) -> (Vec<Value>, bool) {
        let Some(models) = self.models() else { return (hits, false) };
        let near = match self.near_items(models, term, only).await {
            Ok(near) => near,
            Err(e) => {
                say!("검색 모델 보류 {}", e.name());
                return (hits, true);
            }
        };
        let pool = match rerank_pool(hits.clone(), near) {
            Ok(pool) => pool,
            Err(_) => return (hits, true),
        };
        match self.order_hits(models, term, pool.clone()).await {
            Ok(rows) => (rows, false),
            Err(e) => {
                say!("검색 모델 보류 {}", e.name());
                (pool, true)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rank_window_keeps_the_word_and_cuts_long_chunks() {
        let short = "가".repeat(RANK_CHARS);
        assert_eq!(rank_window(&short, "낱말"), short, "창보다 길지 않으면 그대로다");
        let mid = format!("{}낱말{}", "가".repeat(1000), "나".repeat(1000));
        let got: Vec<char> = rank_window(&mid, "낱말").chars().collect();
        assert_eq!(got.len(), RANK_CHARS);
        assert_eq!(got[RANK_LEAD..RANK_LEAD + 2].iter().collect::<String>(), "낱말", "낱말 앞에 RANK_LEAD 자를 둔다");
        let tail = format!("{}낱말", "가".repeat(1998));
        assert!(rank_window(&tail, "낱말").ends_with("낱말"), "끝에 있으면 끝 600자다");
        let none = format!("{}{}", "가".repeat(700), "나".repeat(700));
        assert_eq!(rank_window(&none, "낱말"), none, "낱말이 없으면 통째로다");
    }

    /// 마이그레이션 061 의 SQL 창이 Rust 규칙과 같은 글을 낸다. 발췌는 `excerpt`, 리랭커 창은 원문 전체를 받은 `rank_text` 와 견준다.
    #[test]
    fn sql_windows_match_rust() {
        let (ga, na) = (|n: usize| "가".repeat(n), |n: usize| "나".repeat(n));
        let cases: Vec<(String, &str)> = vec![
            ("오늘 엔그램 관련해서 프로젝트 뒤집었다가 다시 해서 너무 힘들었다.".into(), "엔그램"),
            ("첫 줄\n둘째 줄에 엔그램이 있다\n셋째".into(), "엔그램"),
            (format!("{}엔그램{}", ga(50000), na(50000)), "엔그램"),
            // NFD 로 적힌 「엔」
            ("메모\n\u{110b}\u{1166}\u{11ab}그램 회의".into(), "엔그램"),
            ("첫 줄\nEngram Notes".into(), "engram"),
            (format!("{}ENGRAM{}", "A".repeat(1000), "b".repeat(1000)), "engram"),
            ("\n\n첫 내용 줄\n둘째".into(), "없는말"),
            (format!("엔그램{}", ga(1000)), "엔그램"),
            (format!("{}엔그램", ga(1000)), "엔그램"),
            (format!("\r\n  {}\r\n엔그램", na(1000)), "없는말"),
            ("앞말 둘\u{b}셋\u{c}넷\n엔그램".into(), "없는말"),
            (format!("{} 엔그램{}", ga(1000), na(1000)), "엔그램"),
            ("첫 줄\r\n둘째 엔그램\r\n셋째".into(), "엔그램"),
            ("첫 줄\n회의는 내일\n엔그램 설계 메모".into(), "엔그램 회의록"),
            ("회의 짧음\n회의록 메모\n엔그램 메모".into(), "회의 엔그램 회의록"),
            ("엔그램 메모\n회의록 메모".into(), "없음\t회의록"),
            ("\u{3000}\u{a0}들여쓴 줄 낱말\u{3000}\n둘째".into(), "낱말"),
            ("오늘 말차를 마셨다".into(), "마셨다?"),
            (String::new(), "x"),
            ("   \n".into(), "x"),
            // 낱말이 다섯째 조각에 있다
            (format!("{}낱말{}", ga(9000), na(998)), "없는 낱말"),
            (format!("{}낱말", ga(1998)), "낱말"),
            // 첫 낱말은 조각 경계(2,000자)에 걸쳐 있어 못 본다. 셋째 조각의 것을 쓴다
            (format!("{}낱말{}낱말{}", ga(1999), na(3000), "다".repeat(500)), "낱말"),
            // 낱말이 든 마지막 조각이 600자보다 짧다
            (format!("{}낱말{}", ga(2100), na(100)), "낱말 낱말"),
            (format!("{}{}", ga(700), na(700)), "낱말"),
            (ga(5000), "낱말"),
        ];
        let db = engram_testkit::db::TestDb::migrated("find_win");
        let rows: Vec<String> = cases.iter().enumerate().map(|(n, (t, q))| format!("({n}, {}, {})", lit_str(t), lit_str(q))).collect();
        let got = db.call(&format!(
            "select json_agg(json_build_array(search.excerpt(t, q), search.rank_window(t, q)) order by n) from (values {}) v(n, t, q)",
            rows.join(", ")
        ));
        for (n, (t, q)) in cases.iter().enumerate() {
            let hit = Value::dict([("document_text", Value::str(t))]);
            assert!(got[n][0] == crate::limits::excerpt(t, q), "발췌 {n} {q}: {}", got[n][0]);
            assert!(got[n][1] == rank_text(q, &hit).unwrap(), "리랭커 창 {n} {q}");
        }
    }

    #[test]
    fn near_sql_scope_reaches_candidates_and_rows() {
        let all = near_sql("'[0]'::vector", None);
        assert!(!all.contains("i.project_id"), "한정이 없으면 예전 문장 그대로다");
        let one = near_sql("'[0]'::vector", Some("i.project_id = 7"));
        // 원문 후보를 고르기 전에 한 번(원문 두 갈래), 항목으로 잇는 두 갈래에 한 번씩, 노트 후보를 고르기 전에 한 번
        assert_eq!(one.matches("i.project_id = 7").count(), 5);
        assert!(one.rfind("i.project_id = 7").unwrap() < one.rfind("limit 200").unwrap(), "노트도 가까운 200개를 고르기 전에 한정한다");
        assert!(one.find("i.project_id = 7").unwrap() < one.find("limit 200").unwrap(), "가까운 200개를 고르기 전에 한정한다");
    }

    #[test]
    fn urls_are_limited_to_this_mac() {
        assert!(Models::new("http://127.0.0.1:8768/").is_ok());
        for bad in [
            "https://127.0.0.1:8768",
            "http://localhost:8768",
            "http://127.0.0.1",
            "http://127.0.0.1:0",
            "http://10.0.0.1:1",
            "http://127.0.0.1:x",
        ] {
            assert!(Models::new(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn splits_by_code_point() {
        assert_eq!(chunks(""), vec![String::new()]);
        assert_eq!(chunks(&"😀".repeat(2001)).iter().map(|c| c.chars().count()).collect::<Vec<_>>(), vec![2000, 1]);
        assert_eq!(bundles(&[(1, 15000), (2, 5000), (3, 1), (4, 30000), (5, 1)]), vec![vec![1, 2], vec![3], vec![4], vec![5]]);
    }

    #[test]
    fn vectors_print_like_repr() {
        let mut items = vec![Value::Float(0.0); DIM];
        items[0] = Value::Float(1e-5);
        items[1] = Value::int(2);
        let sql = vector_sql(&Value::List(items.clone())).unwrap();
        assert!(sql.starts_with("'[1e-05,2.0,0.0,"), "{}", &sql[..30]);
        items[2] = Value::Float(f64::NAN);
        assert!(matches!(vector_sql(&Value::List(items.clone())), Err(EmbedFail::Answered)));
        items[2] = Value::Null;
        assert!(matches!(vector_sql(&Value::List(items)), Err(EmbedFail::Stopped("TypeError"))));
        assert!(matches!(vector_sql(&Value::Null), Err(EmbedFail::Stopped("TypeError"))));
        assert!(matches!(vector_sql(&Value::List(vec![])), Err(EmbedFail::Answered)));
    }

    // 아래 셋은 리랭커 시험이다. 함수가 이 모듈 안에만 있어 여기 둔다

    fn hits(text: &str) -> Vec<Value> {
        match json::loads(text).unwrap() {
            Value::List(v) => v,
            _ => panic!("목록이 아님"),
        }
    }

    fn ids(rows: &[Value], k: &str) -> Vec<i128> {
        rows.iter().map(|r| i128_of(at(r, k).unwrap()).unwrap()).collect()
    }

    /// DB 에 닿지 않는 App. 연결은 쓸 때 맺으므로 만들기만 한다.
    fn app(pw: &std::path::Path) -> App {
        let db: toml::Table = toml::from_str(&format!(
            "host = '127.0.0.1'\nport = 1\nuser = 'nobody'\nname = 'rt_never'\npassword_file = '{}'\n",
            pw.display()
        ))
        .unwrap();
        App {
            raw: toml::Table::new(),
            pg: engram_core::pg::Pg::new(&db, None).unwrap(),
            me: "t".into(),
            primary_host: "t".into(),
            epoch: 1,
            allowed: Default::default(),
            modules: engram_core::module::Modules::all_on(),
            models: Default::default(),
            missing: std::sync::Mutex::new((None, 0)),
            forgot: std::sync::Mutex::new(None),
            refill: tokio::sync::Mutex::new(None),
            notes_fill: tokio::sync::Mutex::new(()),
            notes_stale: std::sync::atomic::AtomicBool::new(false),
            tag_renames: Default::default(),
            daily_lock: Default::default(),
            routine_lock: Default::default(),
        }
    }

    /// `/rerank` 에 한 번 답하는 모델 서버. 받은 본문 JSON 을 돌려준다.
    fn rerank_once(scores: &'static str) -> (String, std::thread::JoinHandle<Value>) {
        use std::io::Write;
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://127.0.0.1:{}", l.local_addr().unwrap().port());
        let seen = std::thread::spawn(move || {
            let (mut s, _) = l.accept().unwrap();
            let (mut raw, mut buf) = (Vec::new(), [0u8; 65536]);
            let body_at = loop {
                let n = s.read(&mut buf).unwrap();
                raw.extend_from_slice(&buf[..n]);
                if let Some(i) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
                    break i + 4;
                }
            };
            let head = String::from_utf8_lossy(&raw[..body_at]).to_lowercase();
            let len: usize = head.lines().find_map(|l| l.strip_prefix("content-length:")).unwrap().trim().parse().unwrap();
            while raw.len() < body_at + len {
                let n = s.read(&mut buf).unwrap();
                raw.extend_from_slice(&buf[..n]);
            }
            write!(
                s,
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{scores}",
                scores.len()
            )
            .unwrap();
            json::loads(std::str::from_utf8(&raw[body_at..]).unwrap()).unwrap()
        });
        (url, seen)
    }

    #[tokio::test]
    async fn test_rerank_uses_chunk_text() {
        let deep = "가".repeat(9000) + "낱말" + &"나".repeat(998);
        let given = hits(&format!(
            r#"[{{"item_id": 1, "document_id": 10, "title": "a", "document_text": "{deep}"}},
                {{"item_id": 2, "document_id": 11, "title": "b", "document_text": "{}", "chunk_text": "가까운 조각"}},
                {{"item_id": 3, "document_id": 12, "title": "c", "document_text": "{}"}},
                {{"item_id": 4, "document_id": 13, "title": "d", "document_text": "짧은 낱말"}}]"#,
            "다".repeat(5000),
            "라".repeat(4500)
        ));
        let (url, seen) = rerank_once(r#"{"scores": [1.0, 2.0, 3.0, 4.0]}"#);
        let pw = std::env::temp_dir().join(format!("engram-api-rerank-{}.pw", std::process::id()));
        std::fs::write(&pw, "x").unwrap();
        let ordered = app(&pw).order_hits(&Models::new(&url).unwrap(), "없는 낱말", given).await.unwrap();
        let _ = std::fs::remove_file(&pw);
        // 낱말은 9,000자에 있다. 그 조각(8,000자부터)에서 낱말 150자 앞부터 600자를 넘긴다
        let deep_tail: String = deep.chars().skip(8850).take(600).collect();
        let want = Value::List(
            [deep_tail, "가까운 조각".to_owned(), "라".repeat(2000), "짧은 낱말".to_owned()].into_iter().map(Value::Str).collect(),
        );
        assert!(at(&seen.join().unwrap(), "texts").unwrap() == &want);
        assert_eq!(ids(&ordered, "item_id"), [4, 3, 2, 1]);
    }

    #[test]
    fn test_rerank_pool_caps_keyword_and_vector_documents() {
        let list = |r: std::ops::Range<i32>| {
            let rows: Vec<String> =
                r.map(|i| format!(r#"{{"item_id": {i}, "document_id": {i}, "title": "제목", "document_text": "글"}}"#)).collect();
            hits(&format!("[{}]", rows.join(",")))
        };
        let pool = rerank_pool(list(1..201), list(1000..1200)).unwrap();
        let want: Vec<i128> = (1..=KEYWORD_DOCS as i128).chain(1000..1000 + VECTOR_DOCS as i128).collect();
        assert_eq!(ids(&pool, "document_id"), want);
    }

    #[test]
    fn test_rerank_pool_keeps_every_item_of_a_kept_document() {
        let one = |i: i32| format!(r#"{{"item_id": {i}, "document_id": 7, "title": "제목", "document_text": "글"}}"#);
        let h = hits(&format!("[{},{},{}]", one(1), one(2), one(3)));
        assert_eq!(ids(&rerank_pool(h, Vec::new()).unwrap(), "item_id"), [1, 2, 3]);
    }
}
