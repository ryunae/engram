//! 오른쪽 AI 칸. 화면에는 모델이 없어서 일을 고르면 봇에게 줄 명령을 보여 주고, 봇이 준 글을 붙여 넣으면 제안(`ms-propose`)으로 올린다.
//! 봇이 CLI 로 올린 제안도 같은 목록에 나온다. 본문은 제안만으로는 바뀌지 않는다.

use super::write::{W, decided, href, side_head, status_word};
use super::*;
use crate::edits::NOTE_MAX;

/// AI 칸의 일. `(값, 이름, 제안이 바꾸는 칸, 봇에게 시키는 말)`.
const AI_JOBS: [(&str, &str, &str, &str); 4] = [
    ("continue", "이어 쓰기", "body", "지금 본문 뒤를 이어 써 줘. 제안에는 본문 전체(지금 글 + 이어 쓴 글)를 넣어."),
    ("polish", "다듬기", "body", "문장을 다듬어 줘. 내용과 순서는 바꾸지 말고, 제안에는 본문 전체를 넣어."),
    ("synopsis", "장면 요약", "synopsis", "이 장면의 줄거리를 두세 문장으로 써 줘."),
    (
        "check",
        "일관성 검사",
        "flag",
        "인물, 장소 시트나 앞뒤 글과 어긋나는 문장을 찾아 줘. 본문은 고치지 말고 지적으로만 올려.\n지적 파일은 [{\"kind\": \"setting|time|voice|thread\", \"quote\": \"본문 문장을 글자 그대로\", \"against\": 어긋난 시트 id, \"note\": \"까닭\"}] 모양이야.",
    ),
];
/// 지적의 종류(073). `(값, 이름)`.
const FINDING_KINDS: [(&str, &str); 4] = [("setting", "설정 충돌"), ("time", "시간 어긋남"), ("voice", "말투"), ("thread", "미회수 복선")];

fn one_line(v: &Value) -> R<String> {
    if !truthy(v) {
        return Ok("없음".to_owned());
    }
    let synopsis = str_or(get(v, "synopsis")?);
    Ok(format!("{}{}", es(v, "title")?, if synopsis.is_empty() { String::new() } else { format!(" - {}", e(&synopsis)) }))
}

/// 제안 한 줄. 펼치면 메모와 글자 수, 닫은 사람이 보인다. 「비교」는 가운데에 비교 화면을 편다(닫힌 제안은 「보기」).
fn proposal_li(w: &W<'_>, p: &Value, shown: &str) -> R<String> {
    let status = at(p, "status")?;
    let id = id_of(p, "id")?;
    let field = if is(at(p, "field")?, "synopsis") { "줄거리" } else { "본문" };
    let note = str_or(get(p, "note")?);
    let stale = if is(status, "open") && truthy(get(p, "stale")?) { " | 그 뒤 글이 바뀌었어요" } else { "" };
    let by = decided(p)?;
    let by = if by.is_empty() { by } else { format!(r#"<p class="m">{by}</p>"#) };
    // 상태 글자는 사용자가 정할 열린 제안(「대기」)에만 단다. 닫힌 제안의 반영, 거절은 펼친 줄의 「반영한 사람」 「거절한 사람」에 있다(UI 규칙 6)
    let mark = if is(status, "open") { format!(r#" <span class="badge">{}</span>"#, status_word(status)) } else { String::new() };
    Ok(format!(
        r#"<li><details class="wp" data-status="{}"{}><summary>#{id} {field}{mark} <span class="m">{} | {}</span></summary><p>{}</p><p class="m">{}자 -> {}자{stale}</p>{by}<a class="wgo" href="{}&amp;compare={id}"{}>{}</a></details></li>"#,
        e(&str_of(status)),
        if id == shown { " open" } else { "" },
        e(&str_or(get(p, "actor")?)),
        short_time(at(p, "created_at")?)?,
        if note.is_empty() { "메모 없음".to_owned() } else { e(&note) },
        int_of(at(p, "before_chars")?)?,
        int_of(at(p, "proposed_chars")?)?,
        href(w.root, w.at, "text"),
        if id == shown { r#" aria-current="true""# } else { "" },
        if is(status, "open") { "비교" } else { "보기" }
    ))
}

/// 지적 한 줄(073). 문장을 누르면 본문에서 그 문장이 선택된다(write.js). 본문에 그 문장이 더는 없으면 누를 수 없고 「글이 바뀌었어요」가 붙는다.
/// 「고침」「넘김」은 사람이 누르는 표시이고 본문은 바뀌지 않는다. 닫은 지적은 「다시 열기」로 되돌린다.
fn finding_li(f: &Value) -> R<String> {
    let id = id_of(f, "id")?;
    let open = is(at(f, "status")?, "open");
    let kind = at(f, "kind")?;
    let kind = FINDING_KINDS.iter().find(|k| is(kind, k.0)).map_or("지적", |k| k.1);
    let quote = e(&str_of(at(f, "quote")?));
    let note = str_or(get(f, "note")?);
    let note = if note.is_empty() { String::new() } else { format!("<p>{}</p>", e(&note)) };
    let against = str_or(get(f, "against_title")?);
    let against = if against.is_empty() { String::new() } else { format!("'{}'와 어긋남 | ", e(&against)) };
    let by = format!(r#"<p class="m">{against}{} | {}</p>"#, e(&str_or(get(f, "actor")?)), short_time(at(f, "created_at")?)?);
    if !open {
        return Ok(format!(
            r#"<li class="wfind" data-finding="{id}"><p class="wfq"><span class="badge">{kind}</span> {quote}</p>{note}<p class="m">{} | {} | {}</p><div class="wfact"><button type="button" data-fmark="open">다시 열기</button></div></li>"#,
            if is(at(f, "status")?, "fixed") { "수정함" } else { "넘김" },
            e(&str_or(get(f, "decided_by")?)),
            short_time(get(f, "decided_at")?)?
        ));
    }
    let head = if truthy(get(f, "found")?) {
        format!(r#"<button type="button" class="wfq" data-quote="{quote}"><span class="badge">{kind}</span> {quote}</button>"#)
    } else {
        format!(r#"<p class="wfq"><span class="badge">{kind}</span> {quote}</p><p class="m wlost">글이 바뀌었어요</p>"#)
    };
    Ok(format!(
        r#"<li class="wfind" data-finding="{id}">{head}{note}{by}<div class="wfact"><button type="button" data-fmark="fixed">수정함</button><button type="button" data-fmark="skipped">넘김</button></div></li>"#
    ))
}

/// AI 칸의 지적 목록. 열린 것이 위에 본문 차례로 오고(API 가 준 차례 그대로) 닫은 것은 접어 둔다. 073 전의 API 면 칸이 없다.
fn findings_html(id: &str, findings: &Value, empty: &str) -> R<String> {
    if !matches!(findings, Value::List(_)) {
        return Ok(String::new());
    }
    let (open, done): (Vec<&Value>, Vec<&Value>) = items(findings)?.iter().partition(|f| get(f, "status").is_ok_and(|s| is(s, "open")));
    let list = listed(&open, |f| finding_li(f), empty)?;
    let closed = if done.is_empty() {
        String::new()
    } else {
        format!(
            r#"<details class="wfdone" id="wfdone"><summary>닫은 지적 {}</summary>{}</details>"#,
            done.len(),
            listed(&done, |f| finding_li(f), "")?
        )
    };
    Ok(format!(r#"<h3>지적 <span class="m">{}</span></h3><div class="wfinds" data-id="{id}">{list}{closed}{SAID}</div>"#, open.len()))
}

/// 「맡기기」가 고르는 일 하나. `key` 는 실행기(engram-agent)·API 와 같은 값이다.
/// 일관성 검사는 지적으로, 나머지는 제안으로 올라온다(본문은 그대로, 사용자가 수락·거절).
struct RunJob {
    key: &'static str,
    name: &'static str,
    /// 「…끝났어요」 「지난번 …에 실패했어요」의 앞
    done: &'static str,
    short: &'static str,
    busy: &'static str,
}
const RUN_JOBS: [RunJob; 4] = [
    RunJob {
        key: "polish", name: "다듬기", done: "다듬기가", short: "다듬기", busy: "다듬는 중이에요. 끝나면 위 제안에 올라와요."
    },
    RunJob {
        key: "continue",
        name: "이어 쓰기",
        done: "이어 쓰기가",
        short: "이어 쓰기",
        busy: "이어 쓰는 중이에요. 끝나면 위 제안에 올라와요.",
    },
    RunJob {
        key: "synopsis",
        name: "장면 요약",
        done: "장면 요약이",
        short: "장면 요약",
        busy: "요약하는 중이에요. 끝나면 위 제안에 올라와요.",
    },
    RunJob {
        key: "check", name: "일관성 검사", done: "검사가", short: "검사", busy: "검사하는 중이에요. 끝나면 위 지적에 올라와요."
    },
];

/// 원고 자리를 맡은 담당(`agent.assign_list` 의 한 줄)과 그 엔진. 담당 목록을 못 읽었으면 None(칸을 숨긴다).
fn ms_seat(assign: &Value) -> R<Option<(Option<&Value>, String)>> {
    let Value::List(rows) = assign else { return Ok(None) };
    let row = rows.iter().find(|r| get(r, "module").is_ok_and(|m| is(m, "manuscript")));
    let engine = match row {
        Some(r) => str_or(get(r, "engine")?),
        None => "off".to_owned(),
    };
    Ok(Some((row, engine)))
}

/// 맥의 실행기가 맡는 담당(claude·gemini)이 있으면 제안·지적이 비었을 때 「맡기기」로 이끈다.
fn ai_empty(assign: &Value) -> R<&'static str> {
    Ok(match ms_seat(assign)? {
        Some((_, engine)) if matches!(engine.as_str(), "claude" | "gemini") => "아직 없어요",
        _ => "아직 없어요",
    })
}

/// 「맡기기」 칸: /ai 에서 정한 원고 담당과 이 글에 맡긴 마지막 일. 담당 목록이 없으면(AI 담당 모듈이 빌드에 없거나 꺼짐, 옛 API) 칸을 숨긴다.
/// 일(다듬기·이어 쓰기·장면 요약·일관성 검사)을 골라 누르면 agent.jobs 에 들어가고, 맥의 engram-agent jobs 가 1분 안에 집어 제안이나 지적으로 올린다.
/// `open` 은 (열린 제안 수, 열린 지적 수)다.
fn run_box(id: &str, assign: &Value, jobs: &Value, open: (usize, usize)) -> R<String> {
    let Some((row, engine)) = ms_seat(assign)? else { return Ok(String::new()) };
    let who = match engine.as_str() {
        "claude" | "gemini" => {
            let r = row.ok_or_else(|| crash("assign"))?;
            let (model, effort) = (str_or(get(r, "model")?), str_or(get(r, "effort")?));
            let extra: String =
                [model.as_str(), super::effort_name(&effort)].iter().filter(|x| !x.is_empty()).map(|x| format!(" | {}", e(x))).collect();
            format!("<b>{}</b>{extra}", e(super::engine_name(&engine)))
        }
        "grok" => {
            return Ok(
                r#"<div class="wrun"><p class="m">원고는 박스 봇이 담당해요. 아래 '봇에게 요청'을 눌러 주세요.</p></div>"#.to_owned()
            );
        }
        _ => {
            return Ok(
                r#"<div class="wrun"><p class="m">담당 AI가 없어요. <a href="/ai">AI 담당</a>에서 선택해 주세요.</p></div>"#.to_owned()
            );
        }
    };
    let last = match jobs {
        Value::List(j) => j.first(),
        _ => None,
    };
    let field = |k: &str| last.map(|j| str_or(get(j, k).unwrap_or(&Value::Null))).unwrap_or_default();
    let state = field("state");
    // 옛 줄(종류가 없음)은 일관성 검사다
    let kind = field("kind");
    let job = RUN_JOBS.iter().find(|j| j.key == kind).unwrap_or(&RUN_JOBS[3]);
    let busy = matches!(state.as_str(), "queued" | "running");
    let note = match state.as_str() {
        "queued" => "대기 중이에요. 1분 안에 시작해요.".to_owned(),
        "running" => job.busy.to_owned(),
        "done" => {
            // 몇 시에 끝났는지와 지금 열린 제안·지적 수. 0 이면 고칠 곳을 못 찾은 것(검사는 같은 지적이 이미 있으면 새로 올리지 않는다)
            let at: String = field("finished_at").chars().skip(11).take(5).collect();
            let at = if at.len() == 5 { format!(" ({at})") } else { String::new() };
            let d = job.done;
            match (job.key, if job.key == "check" { open.1 } else { open.0 }) {
                ("check", 0) => format!("{d} 끝났어요{at}. 수정할 곳이 없었어요."),
                ("check", n) => format!("{d} 끝났어요{at}. 위 지적 {n}개를 확인해 주세요."),
                (_, 0) => format!("{d} 끝났어요{at}. 바꿀 곳이 없었어요."),
                (_, n) => format!("{d} 끝났어요{at}. 위 제안 {n}개를 확인해 주세요."),
            }
        }
        "failed" => {
            let why = field("error");
            if why.is_empty() {
                format!("지난번 {}에 실패했어요.", job.short)
            } else {
                format!("지난번 {}에 실패했어요: {}", job.short, e(&why))
            }
        }
        _ => String::new(),
    };
    // 고르는 칸은 지난번에 맡긴 일이 먼저 골라져 있다(처음이면 다듬기)
    let chosen = if last.is_some() { job.key } else { "polish" };
    let options: String = RUN_JOBS
        .iter()
        .map(|j| format!(r#"<option value="{}"{}>{}</option>"#, j.key, if j.key == chosen { " selected" } else { "" }, j.name))
        .collect();
    let off = if busy { " disabled" } else { "" };
    Ok(format!(
        r#"<div class="wrun fields" data-scene="{id}"><p class="m">담당 {who}</p><select class="wrunk" aria-label="맡길 일"{off}>{options}</select><button type="button" class="wrunb"{off}>맡기기</button><p class="m wrunst" role="status">{note}</p>{SAID}</div>"#
    ))
}

/// `run` 은 「맡기기」 칸이 읽는 (원고 담당 목록, 이 글에 맡긴 일).
pub(super) fn ai(
    w: &W<'_>,
    scene: &Value,
    proposals: &Value,
    findings: &Value,
    run: (&Value, &Value),
    shown: &str,
    tabs: &[(&str, &str)],
) -> R<String> {
    let head = side_head("AI", tabs);
    if !truthy(scene) {
        return Ok(format!(r#"<aside class="wai" aria-label="AI">{head}<p class="m">장면을 선택하세요.</p></aside>"#));
    }
    let it = at(scene, "item")?;
    let (id, version) = (id_of(it, "id")?, id_of(it, "version")?);
    let jobs: String = AI_JOBS
        .iter()
        .enumerate()
        .map(|(i, (key, name, field, _))| {
            format!(r#"<button type="button" data-ai="{key}" data-field="{field}" aria-pressed="{}">{name}</button>"#, i == 0)
        })
        .collect();
    // 일마다 봇에게 줄 글. 고른 일의 것만 보인다(write.js)
    let asks: String = AI_JOBS
        .iter()
        .enumerate()
        .map(|(i, (key, name, field, ask))| {
            // 일관성 검사는 본문을 고친 제안이 아니라 지적으로 올린다(073)
            let send = if *field == "flag" {
                format!("engram-cli ms flag {id} --version {version} --actor &lt;봇 이름표&gt; --file &lt;지적 JSON 파일&gt;")
            } else {
                let flag = if *field == "synopsis" { " --field synopsis" } else { "" };
                format!(r#"engram-cli ms propose {id} --version {version}{flag} --actor &lt;봇 이름표&gt; --file &lt;글 파일&gt; --note "{name}""#)
            };
            format!(
                r#"<pre class="wcmd" data-ai="{key}"{}>engram-cli ms scene {id}
{}
{send}</pre>"#,
                if i == 0 { "" } else { " hidden" },
                e(ask)
            )
        })
        .collect();
    let props = get(it, "props")?;
    let pov = if matches!(props, Value::Dict(_)) { str_or(get(props, "pov")?) } else { String::new() };
    let sheets: Vec<String> =
        items(at(scene, "sheets")?)?.iter().map(|s| Ok(format!("{} {}", role_word(get(s, "role")?), es(s, "title")?))).collect::<R<_>>()?;
    let context = format!(
        r#"<details class="wctx" id="wctx"><summary>봇이 읽는 문맥</summary><ul><li><b>지금 글</b> {} | {}자 | 버전 {version}</li><li><b>앞</b> {}</li><li><b>뒤</b> {}</li><li><b>시점</b> {}</li><li><b>시트</b> {}</li></ul></details>"#,
        es(it, "title")?,
        int_of(at(at(scene, "count")?, "chars")?)?,
        one_line(at(scene, "prev")?)?,
        one_line(at(scene, "next")?)?,
        if pov.is_empty() { "없음".to_owned() } else { e(&pov) },
        if sheets.is_empty() { "없음".to_owned() } else { sheets.join(", ") }
    );
    let rows = if truthy(proposals) { items(proposals)? } else { &[] };
    // 비었을 때: 맥의 실행기가 맡는 담당이 있으면 「맡기기」로 이끈다
    let empty = ai_empty(run.0)?;
    let list = listed(rows, |p| proposal_li(w, p, shown), empty)?;
    let flags = findings_html(&id, findings, empty)?;
    let opened = |v: &[Value]| v.iter().filter(|f| get(f, "status").is_ok_and(|s| is(s, "open"))).count();
    let open_flags = if matches!(findings, Value::List(_)) { opened(items(findings)?) } else { 0 };
    let run = run_box(&id, run.0, run.1, (opened(rows), open_flags))?;
    let icopy = icon("copy");
    // 받은 제안이 먼저다. 요청하는 법과 직접 올리기는 접어 둔다(제안이 하나도 없으면 요청하는 법을 펴 둔다)
    Ok(format!(
        r#"<aside class="wai" aria-label="AI">{head}<h3 class="wproph">제안 <span class="m">{}</span></h3><div class="wprops">{list}</div><div class="wlive">{flags}{run}</div><details class="wreq" id="wreq"{}><summary>봇에게 요청</summary><div class="wjobs" role="group" aria-label="요청할 일">{jobs}</div>{context}<div class="wask" data-version="{version}">{asks}<button type="button" class="wcopy" aria-label="복사">{icopy}</button></div></details><details class="wup" id="wup"><summary>직접 올리기</summary><form class="wprop fields" data-id="{id}" data-version="{version}" data-field="body" data-job="이어 쓰기"><textarea name="text" rows="6" maxlength="{NOTE_MAX}" placeholder="봇이 준 글 전체를 붙여 넣어요" aria-label="제안할 글" required></textarea><input type="text" name="note" maxlength="200" placeholder="메모" aria-label="메모"><button type="submit" class="pri">제안으로 올리기</button>{SAID}</form></details></aside>"#,
        rows.len(),
        if rows.is_empty() { " open" } else { "" }
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// AI 담당 모듈이 빌드에 없거나 꺼지면 화면이 담당 목록을 읽지 않는다(null). 그때 「맡기기」 칸은 빈 칸이 아니라 아예 없다.
    #[test]
    fn run_box_hides_without_agent() {
        assert_eq!(run_box("5", &Value::Null, &Value::Null, (0, 0)).unwrap(), "");
        let off = engram_core::json::loads(r#"[{"module": "manuscript", "engine": "off"}]"#).unwrap();
        assert!(
            run_box("5", &off, &Value::Null, (0, 0)).unwrap().contains(r#"href="/ai""#),
            "모듈은 있는데 담당이 없으면 정하는 곳을 알린다"
        );
        assert_eq!(ai_empty(&off).unwrap(), "아직 없어요");
        assert_eq!(ai_empty(&Value::Null).unwrap(), "아직 없어요");
    }

    /// 끝난 일의 안내: 제안 일은 열린 제안 수를, 검사는 열린 지적 수를 센다.
    #[test]
    fn run_box_counts_what_the_job_made() {
        let seat = engram_core::json::loads(r#"[{"module": "manuscript", "engine": "claude", "model": null, "effort": null}]"#).unwrap();
        let job = |kind: &str| {
            engram_core::json::loads(&format!(r#"[{{"kind": "{kind}", "state": "done", "finished_at": "2026-11-29T08:55:46+09:00"}}]"#))
                .unwrap()
        };
        assert!(run_box("5", &seat, &job("polish"), (2, 0)).unwrap().contains("다듬기가 끝났어요 (08:55). 위 제안 2개를 확인해 주세요."));
        assert!(run_box("5", &seat, &job("continue"), (0, 3)).unwrap().contains("이어 쓰기가 끝났어요 (08:55). 바꿀 곳이 없었어요."));
        assert!(run_box("5", &seat, &job("synopsis"), (1, 0)).unwrap().contains("장면 요약이 끝났어요"));
        assert!(run_box("5", &seat, &job("check"), (2, 0)).unwrap().contains("검사가 끝났어요 (08:55). 수정할 곳이 없었어요."));
        assert!(run_box("5", &seat, &job("polish"), (0, 0)).unwrap().contains(r#"<option value="polish" selected>"#));
        assert_eq!(ai_empty(&seat).unwrap(), "아직 없어요");
    }

    /// 고르는 일은 화면 동작(aijob 의 job 칸)이 받는 것과 같다.
    #[cfg(feature = "agent")]
    #[test]
    fn run_jobs_match_the_edit_op() {
        let mut ours: Vec<&str> = RUN_JOBS.iter().map(|j| j.key).collect();
        let mut theirs = crate::edits::AI_JOB_KINDS.to_vec();
        ours.sort_unstable();
        theirs.sort_unstable();
        assert_eq!(ours, theirs);
    }
}
