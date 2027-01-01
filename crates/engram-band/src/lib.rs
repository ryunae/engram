//! 장애 띠(「시스템 확인 필요」)에 적을 줄. 옛 화면(`engram-statuspage`)과 새 화면(`engram-web`)이 이 크레이트 하나로
//! 같은 줄을 같은 차례로 만든다. 두 화면을 나란히 두고 견줄 때 띠가 다르면 안 되기 때문이다(12/27).
//!
//! 읽는 것: state 폴더의 파일(감시 표식, 장애 기록, 백업 매니페스트, 정리·배치 표식, 그리기·저장 실패 기록, 복원 점검 결과),
//! API 답(`/drift`, `/timings`, `/brief/reads`), 토큰 목록, 완전 삭제 스위치, launchd 꺼짐. DB 에는 붙지 않는다.
//! DB 값(토큰 목록, 스위치)과 API 는 부르는 쪽이 [`Source`] 로 준다: 옛 화면은 psql, 새 화면은 API `GET /band`.

pub mod draw_days;
pub mod drift;
pub mod launchd;
pub mod restore;
pub mod save_fails;
pub mod tokens;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use engram_base::date::{self, parse_stamp};
use engram_base::incidents;
use engram_base::v::{get, s_of, truthy};
use engram_core::json::{self, Value};
use engram_core::py;

use crate::tokens::Soon;

/// 마지막 백업이 이보다 오래되면 띄운다.
pub const STALE_MICROS: i64 = 90 * 60 * 1_000_000;
/// 백업 정리(`engram-prune`)는 매시 돈다. 이보다 오래 시작 표식이 없으면 launchd 가 안 띄운 것이다.
const PRUNE_IDLE_MICROS: i64 = 3 * 3600 * 1_000_000;
/// 시작 표식 뒤 이만큼 지나도 끝 표식이 없으면 도중에 죽었거나 멈춘 것이다. 보통 몇 초에 끝난다.
const PRUNE_HUNG_MICROS: i64 = 30 * 60 * 1_000_000;
/// 장애 띠는 화면을 그릴 때마다 불린다. 토큰 만료는 이 시간에 한 번만 DB 에 묻는다.
pub const TOKEN_CACHE: Duration = Duration::from_secs(3600);
/// 조용한 변경 띠(`drift`)도 이 시간에 한 번만 API 에 묻는다.
const DRIFT_CACHE: Duration = Duration::from_secs(600);
/// 찾기 시간 띠도 이 시간에 한 번만 API 에 묻는다.
const FIND_CACHE: Duration = Duration::from_secs(600);
/// 찾기 시간 띠: 그날 찾기가 이만큼 넘게 있고, p95 가 앞 날들 p95 의 가운데 값보다 이 배수 넘게 크면 띄운다.
const FIND_MIN_N: i64 = 10;
const FIND_RISE: i64 = 2;
/// 봇 기억 띠(`/brief/reads`)도 이 시간에 한 번만 API 에 묻는다.
const BRIEF_CACHE: Duration = Duration::from_secs(600);
/// 시작 안내 파일(`engram-dump.sh` 가 하루 한 번 쓰는 `ENGRAM_BRIEF_FILE`)이 이보다 오래 안 바뀌면 띄운다.
/// 쓸 때마다 고치는 `state/last-brief.txt` 의 고친 시각으로 본다. 그 파일이 없으면(내보내기를 안 켠 맥) 적지 않는다.
const BRIEF_FILE_STALE: Duration = Duration::from_secs(2 * 86_400);
/// 완전 삭제 스위치는 닫으면 띠에서 곧 빠져야 해서 짧게 기억한다.
const PURGE_CACHE: Duration = Duration::from_secs(60);

/// 토큰 목록. 옛 화면은 psql 로, API(`GET /band`)는 DB 연결로 같은 글을 부른다.
pub const TOKENS_SQL: &str = "select auth.token_list()::text";
/// 완전 삭제 스위치가 열려 있으면 연 지 몇 초인지, 닫혔으면 빈 값. 옛 화면은 psql 로, API(`GET /band`)는 DB 연결로 부른다.
/// 한계: 연 시각은 `kb.meta.updated_at` 이다. 지금은 스위치(`kb.set_purge_open`)만 이 값을 바꾼다
/// (`set_read_only`·`bump_epoch` 는 운영에서 부르지 않음). 그런 곳이 생기면 `purge_opened_at` 칸을 따로 둔다
pub const PURGE_SQL: &str = "select case when purge_open then extract(epoch from now() - updated_at)::bigint end from kb.meta";

/// 띠 머리 글.
pub const TITLE: &str = "시스템 확인 필요";
/// 늘 켜 두는 것이라 다른 문제가 있으면 뒤로 미는 줄의 앞머리.
const STEADY: &[&str] = &["완전 삭제 스위치 열림"];

/// 띠가 DB·API·launchd 에서 읽는 값. 옛 화면과 새 화면이 저마다 채운다.
pub trait Source {
    /// API `GET <path>` 의 답. 답이 없거나 실패면 None(그 줄은 띄우지 않는다).
    fn api(&self, path: &str) -> Option<Value>;
    /// `auth.token_list()` 의 답. 못 읽으면(DB 가 죽었거나 옛 DB) Null. 그 문제는 다른 줄이 알린다.
    fn token_list(&self) -> Value;
    /// 완전 삭제 스위치가 열려 있으면 연 지 몇 초. 닫혔거나 못 읽으면 None.
    fn purge_open_secs(&self) -> Option<i64>;
    /// 꺼 둔 launchd 작업 이름(`launchd::Agents::off`). 늦은 배치가 있을 때만 부른다.
    fn off(&self) -> Vec<&'static str>;
}

/// `ops.find_days` 답(최근 날이 앞)으로 본 찾기 느려짐. 앞 날 중 찾기가 FIND_MIN_N 건 넘는 날이 없으면 견줄 것이 없어 안 띄운다.
/// 답에는 찾기가 있던 날만 있다. 맨 앞 줄이 오늘(`today`)이 아니면 지난 날의 수라 안 띄운다.
/// `today` 가 없는 답(함수를 아직 다시 쓰지 않은 DB)은 맨 앞 줄을 그대로 본다.
pub fn find_alarm(d: &Value) -> Option<String> {
    let rows = get(d, "rows").ok()?;
    let Value::List(rows) = rows else { return None };
    let num = |r: &Value, k: &str| match get(r, k) {
        Ok(Value::Int(n)) => n.parse::<i64>().ok(),
        _ => None,
    };
    let busy = |r: &&Value| num(r, "n").is_some_and(|n| n >= FIND_MIN_N);
    let (last, before) = rows.split_first()?;
    if let Ok(Value::Str(today)) = get(d, "today")
        && !matches!(get(last, "day"), Ok(Value::Str(day)) if day == today)
    {
        return None;
    }
    if !busy(&last) {
        return None;
    }
    let mut base: Vec<i64> = before.iter().filter(busy).filter_map(|r| num(r, "p95")).collect();
    base.sort_unstable();
    // 견줄 날이 짝수면 가운데 둘 중 빠른 쪽이다. 느렸던 날 하나가 다음 날의 「평소」가 되면 같은 느림이 이어져도 띠가 꺼진다(D-8393)
    let mid = *base.get(base.len().checked_sub(1)? / 2)?;
    let p95 = num(last, "p95")?;
    (mid > 0 && p95 > mid * FIND_RISE).then(|| format!("검색이 느려짐(p95 {p95}ms, 평소 {mid}ms)"))
}

/// `ops.brief_seen` 답으로 본 봇 기억 띠: 토큰 있는 봇이 7일 넘게 brief 안 읽음, 7일 넘은 확인 안 된 제안, 규칙 노트 없음.
pub fn brief_alarms(d: &Value) -> Vec<String> {
    let mut out = Vec::new();
    if let Ok(Value::List(stale)) = get(d, "stale")
        && !stale.is_empty()
    {
        let names: Vec<String> = stale.iter().map(py::str_of).collect();
        out.push(format!("시작 안내를 7일 넘게 안 읽은 봇 {}", names.join(", ")));
    }
    if let Ok(Value::Int(n)) = get(d, "old_proposals")
        && n.parse::<i64>().is_ok_and(|n| n > 0)
    {
        out.push(format!("7일 넘게 확인 안 된 기억 제안 {n}개"));
    }
    if matches!(get(d, "rules"), Ok(Value::Bool(false))) {
        out.push("규칙 노트 없음".to_owned());
    }
    out
}

/// 시작 안내 파일이 `BRIEF_FILE_STALE` 넘게 안 바뀌었으면 띠 글. 내보내기 실패 자체는 `brief-export` 장애가 따로 알린다(이것은 아예 안 돈 때).
pub fn brief_file_alarm(sd: &Path) -> Option<&'static str> {
    let modified = fs::metadata(sd.join("last-brief.txt")).and_then(|m| m.modified()).ok()?;
    (modified.elapsed().ok()? > BRIEF_FILE_STALE).then_some("시작 안내 파일이 이틀 넘게 갱신 안 됨")
}

/// 표식 파일의 첫 낱말(시각). 없거나 못 읽으면 None.
fn mark_at(sd: &Path, name: &str) -> Option<i64> {
    let text = fs::read_to_string(sd.join(name)).ok()?;
    let (t, aware) = parse_stamp(py::split(&text).first()?)?;
    aware.then_some(t.micros)
}

/// 완전 삭제 스위치가 열린 동안의 띠 글. 닫혔으면(None) 없다. 스위치는 저절로 닫지 않는다(#7639 결정).
pub fn purge_alarm(open_secs: Option<i64>) -> Option<String> {
    let s = open_secs?.max(0);
    let ago = match s {
        ..3600 => format!("{}분째", (s / 60).max(1)),
        3600..172_800 => format!("{}시간째", s / 3600),
        _ => format!("{}일째", s / 86_400),
    };
    Some(format!("완전 삭제 스위치 열림 {ago}"))
}

/// 백업 정리 표식(`prune-last-start`·`prune-last-end`)으로 본 문제. 표식이 아예 없으면(옛 판·새 설치) 적지 않는다.
pub fn prune_alarm(sd: &Path, now: i64) -> Option<&'static str> {
    let start = mark_at(sd, "prune-last-start")?;
    if now - start > PRUNE_IDLE_MICROS {
        return Some("백업 정리가 3시간 넘게 실행 안 됨");
    }
    let ended = mark_at(sd, "prune-last-end").is_some_and(|end| end >= start);
    (!ended && now - start > PRUNE_HUNG_MICROS).then_some("백업 정리가 끝나지 않음")
}

const HOUR_MICROS: i64 = 3600 * 1_000_000;
const DAY_MICROS: i64 = 24 * HOUR_MICROS;
/// 판 바뀐 뒤 DB 시험(pg-tests)의 예정 간격. 옛 화면 예약 작업에서 고를 수 있는 간격의 위 끝(분)이다(옛 화면 시험이 맞춰 본다).
pub const PG_TESTS_EVERY_MIN: i64 = 60;

/// 제때 도는지 보는 배치: (launchd 이름, 장애 출처, 예정 간격, 이름). 출처가 빈 것(복원 점검)은 결과 파일의 끝난 시각을 본다.
/// 이름은 옛 화면 예약 작업 표(`launchd::JOBS`)의 이름과 같다(옛 화면 시험이 맞춰 본다). 백업은 「백업이 90분 넘게 없음」이 따로 본다.
pub const WATCHED: &[(&str, &str, i64, &str)] = &[
    ("engram-agent-report", "agent-report", DAY_MICROS, "하루 AI 리포트"),
    ("engram-agent-models", "agent-models", DAY_MICROS, "AI 모델 목록 갱신"),
    ("engram-audit-daily", "audit", DAY_MICROS, "의존성 권고 점검"),
    ("engram-restore-check", "", DAY_MICROS, "복원 점검"),
    ("engram-pg-tests", "pg-tests", PG_TESTS_EVERY_MIN * 60 * 1_000_000, "DB 업데이트 뒤 시험"),
];

/// 마지막 성공(`last-ok-<출처>`)이 예정 간격의 2배보다 오래된 배치마다 한 줄.
/// 표식이 아예 없거나(옛 판·새 설치), 같은 출처 장애가 이미 떠 있거나, 꺼 둔 배치면 적지 않는다. `off` 는 오래된 것이 있을 때만 부른다.
pub fn missed_alarms(sd: &Path, now: i64, restore_at: Option<i64>, open: &[&str], off: impl FnOnce() -> Vec<&'static str>) -> Vec<String> {
    let late: Vec<_> = WATCHED
        .iter()
        .filter(|(_, src, every, _)| {
            let at = if src.is_empty() { restore_at } else { mark_at(sd, &format!("last-ok-{src}")) };
            at.is_some_and(|t| now - t > 2 * every) && !open.contains(src)
        })
        .collect();
    if late.is_empty() {
        return Vec::new();
    }
    let off = off();
    late.into_iter()
        .filter(|(job, _, _, _)| !off.contains(job))
        .map(|&(_, _, every, title)| {
            let gap =
                if every >= DAY_MICROS { format!("{}일", 2 * every / DAY_MICROS) } else { format!("{}시간", 2 * every / HOUR_MICROS) };
            format!("{title} {gap} 넘게 실행 안 됨")
        })
        .collect()
}

/// 띠에 보일 차례. 늘 켜 두는 줄([`STEADY`])은 다른 줄 뒤로 민다. 첫 줄이 띠에 보이고 나머지는 수로 줄인다.
pub fn order(alarms: &[String]) -> Vec<&str> {
    let mut lines: Vec<&str> = alarms.iter().map(String::as_str).collect();
    lines.sort_by_key(|a| STEADY.iter().any(|s| a.starts_with(s)));
    lines
}

/// 띠가 가는 시스템 화면의 자리. 보이는 줄이 낡은 지식 노트면 그 목록(`#stale`)으로 바로 간다(D-7960).
pub fn anchor(first: &str) -> &'static str {
    if first.starts_with(drift::STALE_LINE) { "#stale" } else { "" }
}

/// 띠 하나. 화면 프로세스마다 하나 두고, API·DB 에 묻는 줄은 정한 시간 동안 기억한다.
pub struct Band {
    sd: PathBuf,
    /// 백업 매니페스트 이름(`last-dump-<db>.json`)의 DB 이름.
    db: String,
    drift: Mutex<Option<(Instant, Vec<String>)>>,
    tokens: Mutex<Option<(Instant, Vec<Soon>)>>,
    find: Mutex<Option<(Instant, Option<String>)>>,
    brief: Mutex<Option<(Instant, Vec<String>)>>,
    purge: Mutex<Option<(Instant, Option<i64>)>>,
}

/// `max_age` 안에 읽은 값이 있으면 그것, 없으면 새로 읽어 기억한다.
fn cached<T: Clone>(slot: &Mutex<Option<(Instant, T)>>, max_age: Duration, read: impl FnOnce() -> T) -> T {
    let mut slot = slot.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((at, got)) = slot.as_ref()
        && at.elapsed() < max_age
    {
        return got.clone();
    }
    let got = read();
    *slot = Some((Instant::now(), got.clone()));
    got
}

impl Band {
    pub fn new(state_dir: &Path, db: &str) -> Band {
        Band {
            sd: state_dir.to_path_buf(),
            db: db.to_owned(),
            drift: Mutex::new(None),
            tokens: Mutex::new(None),
            find: Mutex::new(None),
            brief: Mutex::new(None),
            purge: Mutex::new(None),
        }
    }

    pub fn state_dir(&self) -> &Path {
        &self.sd
    }

    /// 백업 매니페스트(`last-dump-<db>.json`). 없거나 못 읽으면 None.
    pub fn manifest(&self) -> Option<Value> {
        fs::read_to_string(self.sd.join(format!("last-dump-{}.json", self.db))).ok().and_then(|s| json::loads(&s).ok())
    }

    /// 복원 점검 결과 파일. 없거나 못 읽으면 Null.
    pub fn restore_result(&self) -> Value {
        fs::read_to_string(self.sd.join(restore::RESULT)).ok().and_then(|s| json::loads(&s).ok()).unwrap_or(Value::Null)
    }

    /// 곧 끊기거나 끊긴 토큰(`tokens.rs`). `max_age` 안에 읽은 값이 있으면 그것을 쓴다.
    pub fn tokens_soon(&self, src: &dyn Source, max_age: Duration) -> Vec<Soon> {
        cached(&self.tokens, max_age, || tokens::soon(&src.token_list(), date::now().micros))
    }

    /// 「아직 맞음」을 누른 뒤 띠가 낡은 수를 다시 읽게 한다(D-7960).
    pub fn drift_forget(&self) {
        *self.drift.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }

    /// 장애 띠에 적을 문제들. 모든 화면이 그릴 때마다 부르므로 state 폴더의 파일만 바로 읽고, API·DB 는 정한 시간에 한 번만 묻는다.
    /// 감시가 멈췄거나(ALERT·halted), 열린 장애가 있거나, 마지막 백업이 90분을 넘겼거나, 백업 정리가 멈췄거나, 마지막 복원 점검이 실패한 때다.
    /// 복원 점검의 장부 정합성 검사(`ledger`)가 어긋났으면 「회계 정합성 어긋남」으로 적는다. 같은 점검이 잰 노트 정합성(`notes`)이 어긋나거나 공유 역할 권한(`share`)이 열려 있어도 한 줄씩 적는다.
    /// 백업 기록이 아예 없으면(새 설치) 적지 않는다. 자세한 것은 옛 화면의 시스템 화면(`/status`)이 본다.
    pub fn alarms(&self, src: &dyn Source) -> Vec<String> {
        let sd = &self.sd;
        let mut out = Vec::new();
        if sd.join("ALERT").exists() || sd.join("halted").exists() {
            out.push("감시 ALERT".to_owned());
        }
        let all = incidents::read(sd);
        let open = incidents::open(&all);
        // 복원 점검은 아래에서 결과 파일로 「복원 점검 실패」를 따로 적는다(장애 기록은 날 띠와 지난 기록용)
        for x in open.iter().filter(|x| x.source != "restore-check") {
            out.push(format!("{} 장애", incidents::label(&x.source)));
        }
        let manifest = self.manifest();
        let at = manifest.as_ref().and_then(|m| get(m, "created_at_kst").ok()).and_then(|v| s_of(v).ok()).and_then(parse_stamp);
        if at.is_some_and(|(t, aware)| aware && date::now().micros - t.micros > STALE_MICROS) {
            out.push("백업이 90분 넘게 없음".to_owned());
        }
        if let Some(why) = prune_alarm(sd, date::now().micros) {
            out.push(why.to_owned());
        }
        out.extend(draw_days::alarms(sd, &date::now_kst().date.iso()));
        out.extend(save_fails::alarm(sd, &date::now_kst().date.iso()));
        if let Some(why) = tokens::alarm(&self.tokens_soon(src, TOKEN_CACHE)) {
            out.push(why);
        }
        if let Some(why) = cached(&self.find, FIND_CACHE, || src.api("/timings?days=8").and_then(|d| find_alarm(&d))) {
            out.push(why);
        }
        out.extend(cached(&self.brief, BRIEF_CACHE, || src.api("/brief/reads").map(|d| brief_alarms(&d)).unwrap_or_default()));
        if let Some(why) = brief_file_alarm(sd) {
            out.push(why.to_owned());
        }
        if let Some(why) = purge_alarm(cached(&self.purge, PURGE_CACHE, || src.purge_open_secs())) {
            out.push(why);
        }
        let last = self.restore_result();
        let restore_at = get(&last, "finished_at_kst").ok().and_then(|v| s_of(v).ok()).and_then(parse_stamp).filter(|(_, aware)| *aware);
        let sources: Vec<&str> = open.iter().map(|x| x.source.as_str()).collect();
        out.extend(missed_alarms(sd, date::now().micros, restore_at.map(|(t, _)| t.micros), &sources, || src.off()));
        if truthy(&last) && !get(&last, "ok").is_ok_and(truthy) {
            // 장부만 어긋났으면 그것을 적는다(복원 자체는 통과)
            let ledger_bad = get(&last, "ledger").and_then(restore::ledger_ok).is_ok_and(|ok| !ok);
            out.push(if ledger_bad { "회계 정합성 어긋남" } else { "복원 점검 실패" }.to_owned());
        }
        out.extend(cached(&self.drift, DRIFT_CACHE, || src.api("/drift?days=8").map(|d| drift::alarms(&d)).unwrap_or_default()));
        if let Some(why) = get(&last, "notes").ok().and_then(restore::notes_alarm) {
            out.push(why.to_owned());
        }
        if let Some(why) = get(&last, "share").ok().and_then(restore::share_alarm) {
            out.push(why.to_owned());
        }
        out
    }
}

#[cfg(test)]
mod tests;
