//! 첨부(PDF·그림)에서 글 뽑기. 맥 도우미 `engram-ocr`(`crates/engram-api/ocr/engram-ocr.swift`)를 띄우고 답을 `search.file_texts` 에 둔다.
//! 찾기는 그 글로 첨부를 본문에 건 항목을 찾는다(`search.attached_hits`), 노트의 벡터는 그 글을 본문 뒤에 붙여 만든다(`search.note_text`).
//!
//! 도우미는 이 실행 파일 옆의 `engram-ocr` 다(`ENGRAM_OCR` 로 바꾼다). 없으면(리눅스, 도우미를 안 넣은 맥) 아무것도 안 한다.
//! 쓰기 요청이 끝날 때와 한 시간마다 [`BATCH`] 개씩 뽑는다. 같은 바이트(sha256)는 한 번만 뽑고, 실패도 적어 두어 다시 뽑지 않는다.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::{Arc, LazyLock};
use std::time::{Duration, Instant};

use engram_core::json::{self, Value};
use engram_core::pg::{PgFail, lit_opt, lit_str};
use engram_core::proc::{self, RunError};

use crate::App;
use crate::value::{at, i128_of, list_of, text};

/// 한 번에 뽑는 첨부 수와 그 한 번의 시간 상한. 남은 것은 다음 쓰기나 다음 시간에 뽑는다.
const BATCH: usize = 4;
const BATCH_SECONDS: u64 = 120;
/// 도우미에 주는 파일 하나의 시간. 넘으면 도우미가 남은 쪽을 안 읽고 끝낸다. 그러고도 안 끝나면 죽인다.
const FILE_SECONDS: u64 = 60;
const KILL_SECONDS: u64 = FILE_SECONDS + 30;

static TOOL: LazyLock<Option<PathBuf>> = LazyLock::new(|| {
    let path = match std::env::var_os("ENGRAM_OCR") {
        Some(p) => PathBuf::from(p),
        None => std::env::current_exe().ok()?.with_file_name("engram-ocr"),
    };
    path.is_file().then_some(path)
});
static BUSY: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
static WANT: AtomicBool = AtomicBool::new(false);
/// 도우미를 못 띄우거나 DB 가 안 돼 멈춘 뒤 다시 해 보기까지 쉬는 시간. 그동안은 쓰기마다 다시 해 보지 않는다.
const REST: Duration = Duration::from_secs(600);
static STOPPED: std::sync::Mutex<Option<Instant>> = std::sync::Mutex::new(None);

/// 아직 안 뽑은 첨부. PDF 와 그림만 본다. 같은 바이트가 이름만 달리 여럿이면 하나만, 나중에 붙인 것부터.
/// 모듈이 꽂은 파일(`core.file_pins`, 장부 영수증)은 그 모듈의 읽기 범위가 있어야 읽는 파일이라 뽑지 않는다.
fn pending_sql() -> String {
    format!(
        "select tbl, id, sha256 from (select distinct on (sha256) tbl, id, sha256, created_at from (\
         select 'files' as tbl, f.id, f.sha256, f.created_at from core.files f where f.unused_since is null \
         and not exists (select 1 from core.file_pins p where p.file_id = f.id) \
         and (f.mime = 'application/pdf' or f.mime like 'image/%' \
         or regexp_match(lower(f.name), '\\.(pdf|png|jpe?g|gif|webp|heic|tiff?|bmp)$') is not null) \
         union all \
         select 'images', g.id, g.sha256, g.created_at from core.images g where g.unused_since is null) p \
         where not exists (select 1 from search.file_texts t where t.sha256 = p.sha256) \
         order by sha256, created_at desc) q order by created_at desc, sha256 limit {BATCH}"
    )
}

fn unhex(hex: &str) -> Option<Vec<u8>> {
    let digit = |b: u8| (b as char).to_digit(16).map(|d| d as u8);
    hex.as_bytes().chunks(2).map(|p| Some(digit(p[0])? << 4 | digit(*p.get(1)?)?)).collect()
}

/// 도우미의 답. `Ok((글, 쪽 수))` 이거나 적어 둘 실패 까닭이다. 도우미를 띄우지도 못했으면 `None`(적지 않고 나중에 다시 본다).
/// ponytail: 실패는 까닭이 무엇이든(`vision` 처럼 그때만 안 된 것도) 적어 두고 다시 뽑지 않는다. 안 그러면 못 읽는 파일 몇 개가
/// 쓰기마다 다시 돌며 뒤의 첨부를 막는다. 다시 뽑게 하려면 그 줄을 지운다(마이그레이션 112 머리말)
fn extract(tool: &Path, name: &str, bytes: &[u8]) -> Option<Result<(String, usize), String>> {
    // 첨부는 사적인 글일 수 있다. 나만 읽는 임시 파일에 쓰고 끝나면 지운다
    let path = std::env::temp_dir().join(format!("engram-ocr-{}-{name}", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let wrote = {
        use std::os::unix::fs::OpenOptionsExt;
        std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&path).and_then(|mut f| f.write_all(bytes))
    };
    let ran = wrote
        .map_err(RunError::Os)
        .and_then(|()| proc::run(Command::new(tool).arg(&path).arg(FILE_SECONDS.to_string()), Duration::from_secs(KILL_SECONDS)));
    let _ = std::fs::remove_file(&path);
    let out = match ran {
        Ok(out) => out,
        Err(RunError::Timeout) => return Some(Err("timeout".to_owned())),
        Err(RunError::Os(_)) => return None,
    };
    if !out.status.success() {
        let why = String::from_utf8_lossy(&out.stderr);
        let why: String = why.lines().last().unwrap_or("").trim().chars().take(200).collect();
        return Some(Err(if why.is_empty() { "failed".to_owned() } else { why }));
    }
    let Ok(Value::Dict(reply)) = json::loads_bytes(&out.stdout) else { return Some(Err("bad_reply".to_owned())) };
    let Some(Value::List(pages)) = reply.get("pages") else { return Some(Err("bad_reply".to_owned())) };
    let texts: Vec<&str> = pages
        .iter()
        .filter_map(|p| match p {
            Value::Dict(m) => match m.get("text") {
                Some(Value::Str(t)) if !t.is_empty() => Some(t.as_str()),
                _ => None,
            },
            _ => None,
        })
        .collect();
    // Postgres 글에는 NUL 을 못 넣는다
    Some(Ok((texts.join("\n\n").replace('\0', ""), pages.len())))
}

impl App {
    /// 쓰기 요청이 끝날 때와 한 시간마다 부른다. 한 번에 하나만 돌고, 도는 사이 또 불리면 한 번 더 돈다.
    pub fn ocr_later(self: &Arc<Self>) {
        let Some(tool) = TOOL.as_deref() else { return };
        if STOPPED.lock().expect("잠근 채 끝나지 않는다").is_some_and(|t| t.elapsed() < REST) {
            return;
        }
        WANT.store(true, SeqCst);
        let app = self.clone();
        tokio::spawn(async move {
            let Ok(_one) = BUSY.try_lock() else { return };
            while WANT.swap(false, SeqCst) {
                match app.ocr_batch(tool).await {
                    Ok((0, 0)) => {}
                    Ok((done, failed)) => {
                        say!("첨부 글 뽑음 {done} 실패 {failed}");
                        // 첨부 글이 붙어 글이 달라진 노트의 벡터를 다시 만든다
                        app.notes_later();
                    }
                    Err(()) => {
                        say!("첨부 글 뽑기 멈춤");
                        *STOPPED.lock().expect("잠근 채 끝나지 않는다") = Some(Instant::now());
                    }
                }
            }
        });
    }

    /// `(뽑은 수, 실패로 적은 수)`. DB 가 안 되거나 도우미를 못 띄우면 거기서 멈춘다(앞에서 뽑은 것은 이미 적혔다).
    async fn ocr_batch(&self, tool: &Path) -> Result<(usize, usize), ()> {
        // 정본 기기만 쓴다. 아니면 조용히 넘어간다(그림 청소와 같다)
        if self.gate().is_err() {
            return Ok((0, 0));
        }
        let db = |_: PgFail| ();
        let rows = self.pg.json(&pending_sql()).await.map_err(db)?;
        let started = Instant::now();
        let (mut done, mut failed) = (0, 0);
        for row in list_of(&rows).map_err(|_| ())? {
            if started.elapsed() >= Duration::from_secs(BATCH_SECONDS) {
                break;
            }
            let field = |k: &str| text(row, k).map(str::to_owned).map_err(|_| ());
            let (tbl, sha) = (field("tbl")?, field("sha256")?);
            let id = at(row, "id").and_then(i128_of).map_err(|_| ())?;
            let hex = self.pg.scalar(&format!("select encode(bytes, 'hex') from core.{tbl} where id = {id}")).await.map_err(db)?;
            // 그 사이 지워졌으면 다음 것으로
            let Some(bytes) = unhex(&hex).filter(|b| !b.is_empty()) else { continue };
            let (tool, name) = (tool.to_owned(), sha.clone());
            let got = tokio::task::spawn_blocking(move || extract(&tool, &name, &bytes)).await.map_err(|_| ())?.ok_or(())?;
            // 그림에 찍힌 비밀값은 쓰기 때 못 본다(`writes::image_add`). 뽑은 글에 있으면 글을 남기지 않는다
            let got = got.and_then(|(t, n)| if crate::guard::secret_rule(&t).is_some() { Err("secret".to_owned()) } else { Ok((t, n)) });
            let (body, pages, why) = match &got {
                Ok((t, n)) => (t.as_str(), *n, None),
                Err(why) => ("", 0, Some(why.as_str())),
            };
            self.pg
                .run(&format!(
                    "begin;\nselect kb.assert_writable({}, {});\n\
                     insert into search.file_texts (sha256, text, pages, failed) values ({}, {}, {pages}, {}) \
                     on conflict (sha256) do nothing;\ncommit;\n",
                    lit_str(&self.me),
                    self.epoch,
                    lit_str(&sha),
                    lit_str(body),
                    lit_opt(why)
                ))
                .await
                .map_err(db)?;
            match why {
                None => done += 1,
                Some(why) => {
                    failed += 1;
                    say!("첨부 글 못 뽑음 {tbl}={id} {why}");
                }
            }
        }
        Ok((done, failed))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unhex_reads_pairs_and_refuses_the_rest() {
        assert_eq!(unhex("00ff10"), Some(vec![0, 255, 16]));
        assert_eq!(unhex(""), Some(Vec::new()));
        assert_eq!(unhex("abc"), None);
        assert_eq!(unhex("zz"), None);
    }
}
