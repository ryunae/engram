use serde_json::Value;

/// 원고 본문의 끝(화면·API 의 NOTE_MAX 와 같다).
pub const BODY_MAX: usize = 40_000;
/// 이어 쓰기 한 번에 붙이는 글의 끝.
pub const MORE_MAX: usize = 12_000;
/// 장면 요약의 끝.
pub const SYNOPSIS_MAX: usize = 600;
/// 다듬은 글이 본문의 이 비율 밖이면 내용을 바꾸거나 잘라 먹은 것으로 보고 버린다.
pub const POLISH_RATIO: (f64, f64) = (0.6, 1.4);

/// 일마다 읽는 문맥(`manuscript.ctx_job`). 요약은 다듬기와 같이 책과 이번 글만 읽는다.
pub fn context_job(kind: &str) -> &'static str {
    match kind {
        "polish" | "synopsis" => "polish",
        "continue" => "draft",
        _ => "check",
    }
}

/// 제안의 메모 앞에 붙는 일 이름(화면의 AI_JOBS 와 같다).
pub fn name(kind: &str) -> &'static str {
    match kind {
        "polish" => "다듬기",
        "continue" => "이어 쓰기",
        _ => "장면 요약",
    }
}

pub fn prompt(kind: &str, context: &str) -> String {
    let (task, text) = match kind {
        "polish" => (
            "「이번 글」(key now) 본문(text)의 문장을 다듬어라. 사건·내용·순서·대사의 뜻은 바꾸지 말고, 어색한 문장·겹친 말·맞춤법·띄어쓰기만 고쳐라. 문단 나눔(빈 줄)은 그대로 둔다.",
            "다듬은 본문 전체. 고칠 곳이 없으면 본문을 그대로",
        ),
        "continue" => (
            "「이번 글」(key now) 본문(text) 뒤를 이어 써라. 줄거리(synopsis)·메모(notes)·시트·앞 글과 어긋나지 않게, 같은 문체와 시점으로 쓴다. 목표 글자 수(target_chars)가 있으면 본문과 합쳐 그 언저리까지만 쓴다.",
            "본문 뒤에 붙일 글만(지금 본문은 넣지 마라)",
        ),
        _ => ("「이번 글」(key now) 본문(text)의 줄거리를 두세 문장으로 써라. 본문에 없는 일은 쓰지 않는다.", "줄거리"),
    };
    format!(
        "너는 소설 원고 작업을 돕는다. 아래 문맥 JSON 을 읽고 {task}\n\
             도구는 쓰지 말고, 아래 모양의 JSON 하나만 답하라. 다른 말은 쓰지 마라.\n\
             {{\"text\": \"{text}\", \"note\": \"무엇을 했는지 한 줄\"}}\n\n\
             문맥:\n{context}"
    )
}

#[derive(Debug, PartialEq)]
pub struct Reply {
    pub text: String,
    pub note: String,
}

/// 답에서 `{"text": …}` 를 꺼낸다. 앞뒤 말이나 코드 울타리가 붙어 있어도 된다.
pub fn answer(reply: &str) -> Result<Reply, String> {
    for (i, _) in reply.match_indices('{') {
        let mut it = serde_json::Deserializer::from_str(&reply[i..]).into_iter::<Value>();
        if let Some(Ok(Value::Object(o))) = it.next()
            && let Some(Value::String(t)) = o.get("text")
        {
            let note = o.get("note").and_then(Value::as_str).unwrap_or("");
            return Ok(Reply { text: t.clone(), note: note.trim().to_owned() });
        }
    }
    Err("답에 {\"text\": …} JSON 이 없다".to_owned())
}

/// 올릴 제안. `field` 는 body 나 synopsis.
#[derive(Debug, PartialEq)]
pub struct Proposal {
    pub field: &'static str,
    pub text: String,
    pub note: String,
}

fn size(s: &str) -> usize {
    s.chars().count()
}

/// 답을 올릴 제안으로 만든다. `Ok(None)` 은 바꿀 곳이 없다는 답이다. `Err` 는 화면에 보일 까닭이다(200자 안).
pub fn checked(kind: &str, r: &Reply, body: &str, synopsis: &str) -> Result<Option<Proposal>, String> {
    let got = r.text.trim();
    let (field, text) = match kind {
        "polish" => {
            if body.trim().is_empty() {
                return Err("본문이 비어 다듬을 글이 없어요".to_owned());
            }
            if got.is_empty() {
                return Err("AI가 빈 글을 줬어요".to_owned());
            }
            if got == body.trim() {
                return Ok(None);
            }
            let ratio = size(got) as f64 / size(body.trim()) as f64;
            if ratio < POLISH_RATIO.0 || ratio > POLISH_RATIO.1 {
                return Err(format!("다듬은 글 길이가 본문의 {}%라 올리지 않았어요", (ratio * 100.0).round()));
            }
            // 본문 끝의 줄바꿈은 본문 것을 따른다(끝 빈 줄 하나로 비교 화면이 어지럽지 않게)
            let tail = &body[body.trim_end().len()..];
            ("body", format!("{got}{tail}"))
        }
        "continue" => {
            if got.is_empty() {
                return Ok(None);
            }
            if size(got) > MORE_MAX {
                return Err(format!("이어 쓴 글이 {}자를 넘어 올리지 않았어요", MORE_MAX));
            }
            let head = body.trim_end();
            let text = if head.is_empty() { got.to_owned() } else { format!("{head}\n\n{got}") };
            ("body", text)
        }
        _ => {
            if got.is_empty() || got == synopsis.trim() {
                return Ok(None);
            }
            if size(got) > SYNOPSIS_MAX {
                return Err(format!("요약이 {}자를 넘어 올리지 않았어요", SYNOPSIS_MAX));
            }
            ("synopsis", got.to_owned())
        }
    };
    if field == "body" && size(&text) > BODY_MAX {
        return Err(format!("제안 글이 {}자를 넘어 올리지 않았어요", BODY_MAX));
    }
    let note = if r.note.is_empty() { name(kind).to_owned() } else { format!("{}: {}", name(kind), r.note) };
    Ok(Some(Proposal { field, text, note: note.chars().take(200).collect() }))
}
