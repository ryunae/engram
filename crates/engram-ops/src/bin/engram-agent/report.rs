use std::collections::BTreeMap;

use serde_json::{Value, json};

/// 작업일지에서 지금 상태를 볼 할 일 수의 상한.
const WORK_TOP: usize = 50;
/// 밀린 것에 둘 수 있는 상태와 끝난 상태.
const OPEN: [&str; 2] = ["todo", "blocked"];
const CLOSED: [&str; 2] = ["done", "cancelled"];

/// 안 읽은 리포트가 이만큼이면 새로 만들지 않는다.
pub const UNREAD_STOP: i64 = 3;
/// AI 에게 주는 문맥의 상한(글자). 넘으면 바뀐 기록(changes)을 빼고, 그래도 넘으면 가장 큰 목록의 끝 항목부터 뺀다.
pub const CONTEXT_TOP: usize = 40_000;
/// 항목(`id` 가 있는 객체)에서 AI 에게 넘기는 칸. 나머지(시간대·받은 때·판 번호 등)는 글자만 먹는다.
const ITEM_KEYS: [&str; 10] = ["id", "title", "body", "kind", "status", "project", "day", "starts_at", "done_at", "tags"];
/// 항목 본문은 앞부분만.
const ITEM_BODY_TOP: usize = 300;
/// 그날(today)에서 쓰는 칸. 프롬프트대로 할 일과 일정만.
const TODAY_KEYS: [&str; 5] = ["date", "tasks", "open", "events", "undated"];

/// 항목을 줄인다: 정해 둔 칸만, 빈 칸은 빼고, 본문은 앞 ITEM_BODY_TOP 자.
fn slim(v: Value) -> Value {
    match v {
        Value::Object(o) => {
            let item = o.contains_key("id");
            let o = o.into_iter().filter(|(k, x)| !item || (ITEM_KEYS.contains(&k.as_str()) && !empty(x)));
            Value::Object(
                o.map(|(k, x)| match x {
                    Value::String(s) if item && k == "body" => (k, Value::String(s.chars().take(ITEM_BODY_TOP).collect())),
                    x => (k, slim(x)),
                })
                .collect(),
            )
        }
        Value::Array(a) => Value::Array(a.into_iter().map(slim).collect()),
        x => x,
    }
}

fn empty(v: &Value) -> bool {
    match v {
        Value::Null => true,
        Value::String(s) => s.is_empty(),
        Value::Array(a) => a.is_empty(),
        _ => false,
    }
}
/// 리포트 본문 상한. DB 도 같은 값에서 거절한다.
pub const BODY_TOP: usize = 4000;
const LINE_TOP: usize = 160;
const DONE_TOP: usize = 5;
const STUCK_TOP: usize = 5;
/// 답에서 읽는 밀린 것·오늘 할 것의 상한. 끝난 일을 거른 뒤에 STUCK_TOP·NEXT_TOP 으로 자른다.
const RAW_TOP: usize = 20;
const NEXT_TOP: usize = 3;

/// 전날 노트(작업일지) 본문의 `[[#번호]]`. 일지는 맨 끝에 할 일 링크를 달아서, 본문을 줄이기 전에 읽는다.
pub fn work_refs(before: &Value) -> Vec<i64> {
    let mut out = Vec::new();
    for n in before.get("notes").and_then(Value::as_array).into_iter().flatten() {
        let body = n.get("body").and_then(Value::as_str).unwrap_or("");
        for (i, _) in body.match_indices("[[#") {
            let digits: String = body[i + 3..].chars().take_while(char::is_ascii_digit).collect();
            if let Ok(id) = digits.parse::<i64>()
                && !out.contains(&id)
                && out.len() < WORK_TOP
            {
                out.push(id);
            }
        }
    }
    out
}

/// 문맥에서 가장 큰(글자 수) 비지 않은 목록의 JSON 포인터.
fn biggest_list(v: &Value, at: String, best: &mut Option<(usize, String)>) {
    let key = |k: &str| k.replace('~', "~0").replace('/', "~1");
    match v {
        Value::Array(a) => {
            let n = v.to_string().len();
            if !a.is_empty() && best.as_ref().is_none_or(|b| n > b.0) {
                *best = Some((n, at.clone()));
            }
            a.iter().enumerate().for_each(|(i, x)| biggest_list(x, format!("{at}/{i}"), best));
        }
        Value::Object(o) => o.iter().for_each(|(k, x)| biggest_list(x, format!("{at}/{}", key(k)), best)),
        _ => {}
    }
}

/// `work` 는 작업일지가 가리킨 할 일의 지금 상태(`id`·`title`·`status`)다. 둘째 값은 넘쳐서 뺀 항목 수다.
pub fn context(day: &str, before: Value, now: Value, work: Value) -> Result<(String, usize), String> {
    let now = match now {
        Value::Object(o) => Value::Object(o.into_iter().filter(|(k, _)| TODAY_KEYS.contains(&k.as_str())).collect()),
        x => x,
    };
    let mut ctx = json!({"report_day": day, "yesterday": slim(before), "today": slim(now), "work": slim(work)});
    let text = |c: &Value| serde_json::to_string(c).map_err(|e| e.to_string());
    let mut out = text(&ctx)?;
    if out.chars().count() > CONTEXT_TOP {
        for k in ["yesterday", "today"] {
            if let Some(o) = ctx.get_mut(k).and_then(Value::as_object_mut) {
                o.remove("changes");
            }
        }
        out = text(&ctx)?;
    }
    // ponytail: 넘칠 때마다 다시 직렬화하는 O(n²). 하루 기록 수백 개면 충분하다.
    let mut cut = 0;
    while out.chars().count() > CONTEXT_TOP {
        let mut best = None;
        biggest_list(&ctx, String::new(), &mut best);
        let Some(a) = best.and_then(|(_, p)| ctx.pointer_mut(&p)).and_then(Value::as_array_mut) else {
            return Err(format!("문맥이 {CONTEXT_TOP}자를 넘고 뺄 항목이 없어 멈춤"));
        };
        a.pop();
        cut += 1;
        out = text(&ctx)?;
    }
    Ok((out, cut))
}

/// 넘쳐서 뺀 항목 수를 리포트 끝에 적는다. 본문 상한을 지킨다.
pub fn with_cut(body: String, cut: usize) -> String {
    if cut == 0 {
        return body;
    }
    let note = format!("\n\n_문맥이 {CONTEXT_TOP}자를 넘어 항목 {cut}개를 빼고 만들었어요._");
    let keep = BODY_TOP - note.chars().count();
    body.chars().take(keep).collect::<String>() + &note
}

pub fn prompt(day: &str, context: &str) -> String {
    format!(
        "너는 한 사람의 하루 리포트를 맡았다. 아래 문맥 JSON 의 yesterday 는 전날 기록(한 일·남긴 말·안 끝난 일·일정), today 는 {day} 의 할 일과 일정, \
             work 는 전날 작업일지가 가리킨 작업의 지금 상태다.\n\
             stuck 에는 today.open 이나 work 에서 status 가 todo 나 blocked 인 할 일만 넣는다. 노트에 적힌 「남은 일」은 그때의 메모라 \
             이미 끝났을 수 있으니 work 의 status 로 확인하고, done 이나 cancelled 면 넣지 마라.\n\
             도구는 쓰지 말고, 아래 모양의 JSON 하나만 답하라. 다른 말은 쓰지 마라. 모든 글은 한국어로 짧게, 한 줄에 {LINE_TOP}자 안으로.\n\
             {{\"headline\": \"어제와 오늘을 한 줄로\", \"done\": [\"어제 한 일\"], \"stuck\": [{{\"id\": 항목 id, \"note\": \"왜 밀렸는지나 할 것\"}}], \"next\": [{{\"id\": 항목 id 또는 null, \"text\": \"오늘 할 것\"}}]}}\n\
             done 은 {DONE_TOP}개, stuck 은 {STUCK_TOP}개, next 는 {NEXT_TOP}개까지. id 는 문맥에 있는 항목의 id 만 쓴다. 없는 일을 지어내지 마라.\n\n\
             문맥:\n{context}"
    )
}

pub struct Reply {
    pub headline: String,
    pub done: Vec<String>,
    pub stuck: Vec<(Option<i64>, String)>,
    pub next: Vec<(Option<i64>, String)>,
}

/// 답에서 `{"headline": …}` 를 꺼낸다. 앞뒤 말이나 코드 울타리가 붙어 있어도 된다.
pub fn answer(reply: &str) -> Result<Reply, String> {
    for (i, _) in reply.match_indices('{') {
        let mut it = serde_json::Deserializer::from_str(&reply[i..]).into_iter::<Value>();
        if let Some(Ok(Value::Object(o))) = it.next()
            && let Some(h) = o.get("headline").and_then(Value::as_str)
        {
            let list = |k: &str| o.get(k).and_then(Value::as_array).cloned().unwrap_or_default();
            let done = list("done").iter().filter_map(Value::as_str).map(clean).filter(|t| !t.is_empty()).take(DONE_TOP).collect();
            let pair =
                |v: &Value, k: &str| (v.get("id").and_then(Value::as_i64), v.get(k).and_then(Value::as_str).map(clean).unwrap_or_default());
            let stuck = list("stuck").iter().map(|v| pair(v, "note")).filter(|p| p.0.is_some() || !p.1.is_empty()).take(RAW_TOP).collect();
            let next = list("next").iter().map(|v| pair(v, "text")).filter(|p| !p.1.is_empty()).take(RAW_TOP).collect();
            return Ok(Reply { headline: clean(h), done, stuck, next });
        }
    }
    Err("답에 {\"headline\": …} JSON 이 없다".to_owned())
}

/// AI 글 한 줄: 줄바꿈과 괄호(위키 링크·링크가 될 것)를 지우고 길이를 자른다.
fn clean(s: &str) -> String {
    let one: String = s.chars().map(|c| if c.is_control() { ' ' } else { c }).filter(|c| !matches!(c, '[' | ']')).collect();
    one.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(LINE_TOP).collect()
}

/// 문맥에 나온 항목 id 와 제목. `id` 칸이 있는 모든 객체를 본다.
pub fn ids(context: &str) -> BTreeMap<i64, String> {
    fn walk(v: &Value, out: &mut BTreeMap<i64, String>) {
        match v {
            Value::Object(o) => {
                if let Some(id) = o.get("id").and_then(Value::as_i64) {
                    let title = o.get("title").and_then(Value::as_str).unwrap_or("");
                    let e = out.entry(id).or_default();
                    if e.is_empty() {
                        *e = clean(title);
                    }
                }
                o.values().for_each(|x| walk(x, out));
            }
            Value::Array(a) => a.iter().for_each(|x| walk(x, out)),
            _ => {}
        }
    }
    let mut out = BTreeMap::new();
    if let Ok(v) = serde_json::from_str::<Value>(context) {
        walk(&v, &mut out);
    }
    out
}

/// 문맥에 나온 할 일의 상태. 전날(yesterday)은 그날 끝의 상태라 끝난 것(done·cancelled)만 믿고, 열림은 오늘(today)과
/// 작업 지금 상태(work)에서만 읽는다. 전날 열렸다가 오늘 끝낸 일이 밀린 것으로 남지 않게.
pub fn statuses(context: &str) -> BTreeMap<i64, String> {
    fn walk(v: &Value, closed_only: bool, out: &mut BTreeMap<i64, String>) {
        match v {
            Value::Object(o) => {
                if let (Some(id), Some("task"), Some(st)) =
                    (o.get("id").and_then(Value::as_i64), o.get("kind").and_then(Value::as_str), o.get("status").and_then(Value::as_str))
                    && (!closed_only || CLOSED.contains(&st))
                {
                    out.insert(id, st.to_owned());
                }
                o.values().for_each(|x| walk(x, closed_only, out));
            }
            Value::Array(a) => a.iter().for_each(|x| walk(x, closed_only, out)),
            _ => {}
        }
    }
    let mut out = BTreeMap::new();
    if let Ok(v) = serde_json::from_str::<Value>(context) {
        for (k, closed_only) in [("yesterday", true), ("today", false), ("work", false)] {
            if let Some(x) = v.get(k) {
                walk(x, closed_only, &mut out);
            }
        }
    }
    out
}

/// 리포트 글(마크다운). 문맥에 없는 번호는 번호만 떼고, 글도 없으면 줄째 버린다.
/// 밀린 것은 지금 열린(todo·blocked) 할 일만 남기고, 오늘 할 것에서는 끝난(done·cancelled) 할 일을 버린다. 버린 수를 함께 돌려준다.
pub fn body(r: &Reply, known: &BTreeMap<i64, String>, status: &BTreeMap<i64, String>) -> (String, usize) {
    let mut dropped = 0;
    let open = |id: &Option<i64>| id.and_then(|n| status.get(&n)).is_some_and(|s| OPEN.contains(&s.as_str()));
    let closed = |id: &Option<i64>| id.and_then(|n| status.get(&n)).is_some_and(|s| CLOSED.contains(&s.as_str()));
    let stuck_in: Vec<_> = r.stuck.iter().filter(|(id, _)| open(id)).collect();
    let next_in: Vec<_> = r.next.iter().filter(|(id, _)| !closed(id)).collect();
    dropped += r.stuck.len() - stuck_in.len() + r.next.len() - next_in.len();
    let stuck_in = &stuck_in[..stuck_in.len().min(STUCK_TOP)];
    let next_in = &next_in[..next_in.len().min(NEXT_TOP)];
    let mut line = |id: Option<i64>, text: &str| -> Option<String> {
        let link = match id {
            Some(n) if known.contains_key(&n) => {
                let t = &known[&n];
                Some(if t.is_empty() { format!("[[#{n}]]") } else { format!("[[#{n}|{t}]]") })
            }
            Some(_) => {
                dropped += 1;
                None
            }
            None => None,
        };
        match (link, text.is_empty()) {
            (Some(l), true) => Some(l),
            (Some(l), false) => Some(format!("{l} · {text}")),
            (None, false) => Some(text.to_owned()),
            (None, true) => None,
        }
    };
    let mut out = String::new();
    if !r.headline.is_empty() {
        out += &format!("{}\n", r.headline);
    }
    let mut part = |title: &str, rows: Vec<String>, numbered: bool| {
        if rows.is_empty() {
            return;
        }
        out += &format!("\n**{title}**\n");
        for (i, x) in rows.iter().enumerate() {
            out += &if numbered { format!("{}. {x}\n", i + 1) } else { format!("- {x}\n") };
        }
    };
    part("어제 한 일", r.done.clone(), false);
    let stuck: Vec<String> = stuck_in.iter().filter_map(|(id, t)| line(*id, t)).collect();
    let next: Vec<String> = next_in.iter().filter_map(|(id, t)| line(*id, t)).collect();
    part("밀린 것", stuck, false);
    part("오늘 할 것", next, true);
    let mut body = out.trim().to_owned();
    if body.is_empty() {
        body = "AI 가 남길 말이 없었어요.".to_owned();
    }
    if body.chars().count() > BODY_TOP {
        body = body.chars().take(BODY_TOP).collect();
    }
    (body, dropped)
}
