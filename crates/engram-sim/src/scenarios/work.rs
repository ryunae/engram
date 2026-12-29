//! 작업판 시나리오: 봇 여럿이 작업판에 일을 올리고 넘겨받고 마무리하는 판.

use super::*;

pub(super) fn work_bots<'a>(ctx: &Ctx<'a>) -> Vec<Arc<Bot<'a>>> {
    vec![ctx.bot_on("bot-01", "cli"), ctx.bot_on("bot-02", "http"), ctx.bot_on("bot-03", "http")]
}

pub(super) fn work_project(ctx: &Ctx) -> (String, i64) {
    let name = sorted_keys(&ctx.world.seeded.projects)[0].clone();
    let pid = ctx.world.seeded.projects[&name];
    (name, pid)
}

pub(super) fn work_rows(ctx: &Ctx, pid: i64, ids: &BTreeSet<i64>) -> IndexMap<i64, Value> {
    let page = ctx.bot("bot-02").read("work", &json!({"id": pid}));
    page["items"]
        .as_array()
        .unwrap_or_else(|| panic!("KeyError: 'items' {}", short(&page)))
        .iter()
        .filter(|r| ids.contains(&id(r)))
        .map(|r| (id(r), r.clone()))
        .collect()
}

pub(super) fn work_round(ctx: &Ctx) {
    let bots = work_bots(ctx);
    let (name, pid) = work_project(ctx);
    let n = 4 * ctx.world.scale;
    let items: Vec<Value> = (0..n)
        .map(|i| {
            let mut it = json!({"key": format!("k{i}"), "title": format!("판 일 {i}")});
            if i % 3 != 0 {
                it["after"] = json!([format!("k{}", i - 1)]);
            }
            it
        })
        .collect();
    let made = bots[1].work("add", "", None, None, json!({"project": name, "repo": "o/sim", "items": items, "text": "판을 짠다"}));
    let ids: BTreeSet<i64> =
        made["items"].as_array().unwrap_or_else(|| panic!("KeyError: 'items' {}", short(&made))).iter().map(id).collect();
    ctx.expect(ids.len() == n, format!("W1 일이 {}개다", ids.len()));
    let mut winners: IndexMap<i64, String> = IndexMap::new();
    for _ in 0..=n {
        let ready: Vec<i64> = work_rows(ctx, pid, &ids).values().filter(|r| r["stage"] == "ready").map(id).collect();
        if ready.is_empty() {
            break;
        }
        for i in ready {
            let acts = race(
                ctx,
                bots.iter()
                    .map(|b| job(move || b.work("claim", &format!("{}-s", b.name), Some(argv(&[i])), Some(i), json!({"id": i}))))
                    .collect(),
            );
            let wins: Vec<&Act> = acts.iter().filter(|a| a.status == St::Code(200)).collect();
            let st = statuses(&acts);
            ctx.expect(
                wins.len() == 1 && st[st.len().saturating_sub(2)..] == ["409", "409"],
                format!("W1 잡기가 하나가 아니다 {i} {st:?}"),
            );
            let who = bots
                .iter()
                .find(|b| wins.first().is_some_and(|w| w.actor == b.name))
                .unwrap_or_else(|| panic!("StopIteration: W1 {i} 를 잡은 봇이 없다"));
            winners.insert(i, who.name.clone());
            let s = format!("{}-s", who.name);
            let cli = who.route != "http";
            let post = cli.then(|| argv(&[i.to_string(), "--text".into(), format!("{i} 기록"), "--branch".into(), "b".into()]));
            who.work("post", &s, post, Some(i), json!({"id": i, "text": format!("{i} 기록"), "fields": {"branch": "b"}}));
            let done = cli.then(|| argv(&[i.to_string(), "--evidence".into(), "시험 통과".into()]));
            who.work("done", &s, done, Some(i), json!({"id": i, "evidence": "시험 통과"}));
        }
    }
    let rows = work_rows(ctx, pid, &ids);
    let won: BTreeSet<i64> = winners.keys().copied().collect();
    ctx.expect(won == ids, format!("W1 안 잡힌 일이 있다 {:?}", ids.difference(&won).collect::<Vec<_>>()));
    for (i, r) in &rows {
        let winner = winners.get(i).map_or(Value::Null, |w| json!(w));
        ctx.expect(
            r["status"] == "done" && r["assignee"] == winner && r["props"]["evidence"] == "시험 통과",
            format!("W1 장부와 DB 가 다르다 {i} {} {} {winner}", r["status"], r["assignee"]),
        );
    }
    let list: Vec<String> = ids.iter().map(ToString::to_string).collect();
    let left = ctx.world.scalar(&format!("select count(*) from core.claims where item_id in ({})", list.join(",")));
    ctx.expect(left == "0", format!("W1 잡기 줄이 남았다 {left}"));
}

pub(super) fn add_work(b: &Bot, name: &str, title: &str, repo: &str) -> i64 {
    id(&first(&b.work("add", "", None, None, json!({"project": name, "repo": repo, "items": [{"title": title}]}))))
}

pub(super) fn work_takeover(ctx: &Ctx) {
    let (a, b) = (ctx.bot_on("bot-01", "cli"), ctx.bot("bot-02"));
    let (name, pid) = work_project(ctx);
    for r in 0..ROUNDS {
        let i = add_work(&b, &name, &format!("넘길 일 {r}"), "o/sim");
        let one = BTreeSet::from([i]);
        a.work("claim", "dead", Some(argv(&[i.to_string(), "--text".into(), "시작".into()])), Some(i), json!({"id": i, "text": "시작"}));
        ctx.world.scalar(&format!("update core.claims set until = now() - interval '1 minute' where item_id = {i}"));
        ctx.expect(work_rows(ctx, pid, &one)[&i]["stage"] == "expired", format!("W2 만료로 안 보인다 {i}"));
        let took = b.work("claim", "live", None, Some(i), json!({"id": i}));
        ctx.expect(took["took_from"] == "bot-01" && truthy(&took["item"]["last_note"]), format!("W2 넘겨받기가 다르다 {took}"));
        a.work(
            "post",
            "dead",
            Some(argv(&[i.to_string(), "--text".into(), "늦은 글".into()])),
            Some(i),
            json!({"id": i, "text": "늦은 글"}),
        );
        let last = a.last();
        ctx.expect(
            last.status == St::Code(409) && last.error.as_deref() == Some("claimed"),
            format!("W2 죽은 세션이 썼다 {}", last.status),
        );
        a.work("touch", "dead", None, None, json!({}));
        ctx.expect(work_rows(ctx, pid, &one)[&i]["assignee"] == "bot-02", format!("W2 touch 가 일을 되찾았다 {i}"));
    }
}

pub(super) fn work_shared_session(ctx: &Ctx) {
    let bot = ctx.bot("bot-02");
    let (name, _) = work_project(ctx);
    let items: Vec<Value> = (0..30).map(|i| json!({"title": format!("겹칠 일 {i}")})).collect();
    let ids: Vec<i64> = bot.work("add", "", None, None, json!({"project": name, "repo": "o/sim", "items": items}))["items"]
        .as_array()
        .unwrap_or_else(|| panic!("KeyError: 'items'"))
        .iter()
        .map(id)
        .collect();
    for &i in &ids {
        bot.work("claim", "shared", None, Some(i), json!({"id": i}));
    }
    let b = &bot;
    for r in 0..ROUNDS {
        let mut jobs: Vec<Job<Value>> = (0..3).map(|_| job(move || b.work("touch", "shared", None, None, json!({})))).collect();
        jobs.extend(ids[ids.len() - 3..].iter().map(|&i| job(move || b.work("claim", "shared", None, Some(i), json!({"id": i})))));
        jobs.extend(ids[..3].iter().map(|&i| {
            job(move || b.work("post", "shared", None, Some(i), json!({"id": i, "text": format!("{r} 기록 {i}"), "fields": {}})))
        }));
        let acts = race(ctx, jobs);
        ctx.expect(acts.iter().all(|a| a.status == St::Code(200)), format!("W3 결과가 다르다 {:?}", statuses(&acts)));
    }
}

pub(super) fn work_same_words(ctx: &Ctx) {
    let (a, b) = (ctx.bot_on("bot-01", "cli"), ctx.bot("bot-02"));
    let (name, pid) = work_project(ctx);
    let i = add_work(&b, &name, "같은 글 일", "o/sim");
    let one = BTreeSet::from([i]);
    let stage = || s_of(&work_rows(ctx, pid, &one)[&i]["stage"]);
    let held = || ctx.world.scalar(&format!("select count(*) from core.claims where item_id = {i}"));
    let start =
        || a.work("claim", "s", Some(argv(&[i.to_string(), "--text".into(), "시작".into()])), Some(i), json!({"id": i, "text": "시작"}));
    for r in 0..2 {
        start();
        ctx.expect(stage() == "doing" && held() == "1", format!("W4 {r} 다시 잡아도 진행이 아니다 {} {}", stage(), held()));
        let pr = argv(&[i.to_string(), "--text".into(), "PR 을 열었다".into(), "--pr".into(), "https://x.test/1".into()]);
        a.work("post", "s", Some(pr), Some(i), json!({"id": i, "text": "PR 을 열었다", "fields": {"pr": "https://x.test/1"}}));
        ctx.expect(stage() == "review", format!("W4 {r} 다시 올려도 검토가 아니다 {}", stage()));
    }
    start();
    a.work("release", "s", Some(argv(&[i.to_string(), "--text".into(), "인계".into()])), Some(i), json!({"id": i, "text": "인계"}));
    ctx.expect(held() == "0", format!("W4 내려놓아도 잡기가 남았다 {}", held()));
    start();
    ctx.expect(held() == "1", format!("W4 내려놓은 뒤 다시 잡아도 잡기가 없다 {}", held()));
    a.work("done", "s", Some(argv(&[i.to_string(), "--evidence".into(), "머지".into()])), Some(i), json!({"id": i, "evidence": "머지"}));
    ctx.expect(stage() == "done", format!("W4 끝나지 않았다 {}", stage()));
}

pub(super) const FAKE_GH: &str = r#"#!/bin/sh
case "$3" in
  *0 | *2) echo '{"state": "MERGED", "mergeCommit": {"oid": "c0ffee"}}' ;;
  *1) echo '{"state": "CLOSED", "mergeCommit": null}' ;;
  *) echo '{"state": "OPEN", "mergeCommit": null}' ;;
esac
"#;

pub(super) fn work_settle(ctx: &Ctx) {
    use std::os::unix::fs::PermissionsExt;
    let (a, b) = (ctx.bot_on("bot-01", "cli"), ctx.bot("bot-02"));
    let (name, pid) = work_project(ctx);
    let url = "https://x.test/o/settle/pull/";
    let ids: Vec<i64> = ["머지된 일", "닫힌 일", "고치는 일", "열린 일"].iter().map(|t| add_work(&b, &name, t, "o/settle")).collect();
    for (n, &i) in ids.iter().enumerate() {
        b.work("claim", "s", None, Some(i), json!({"id": i}));
        b.work("post", "s", None, Some(i), json!({"id": i, "text": "PR 을 열었다", "fields": {"pr": format!("{url}{n}")}}));
    }
    let (merged, closed, redo, waiting) = (ids[0], ids[1], ids[2], ids[3]);
    b.work("claim", "s2", None, Some(redo), json!({"id": redo}));
    // 살아 있으면 서버가 따로 막는다
    ctx.world.scalar(&format!("update core.claims set until = now() - interval '1 minute' where item_id = {redo}"));
    let fake = Tmp::new("sim-gh");
    std::fs::write(fake.join("gh"), FAKE_GH).unwrap();
    std::fs::set_permissions(fake.join("gh"), std::fs::Permissions::from_mode(0o755)).unwrap();
    a.prepend_path(fake.path());
    let (status, out) = a.cli(&argv(&["work", "settle", "--repo", "o/settle", "--actor", &a.name, "--session", ""]), b"");
    drop(fake);
    let rows = work_rows(ctx, pid, &ids.iter().copied().collect());
    let len = out.as_array().map_or_else(|| out.as_object().map_or(0, |o| o.len()), Vec::len);
    ctx.expect(status == St::Code(200) && len == 2, format!("W5 settle 이 {status} {out}"));
    ctx.expect(
        rows[&merged]["status"] == "done" && rows[&merged]["props"]["evidence"] == json!(format!("머지 c0ffee {url}0")),
        format!("W5 머지된 일 {}", rows[&merged]),
    );
    ctx.expect(rows[&closed]["stage"] == "expired" && !has(&rows[&closed]["props"], "pr"), format!("W5 닫힌 일 {}", rows[&closed]));
    ctx.expect(rows[&redo]["stage"] == "expired" && rows[&redo]["status"] == "todo", format!("W5 재작업을 건드렸다 {}", rows[&redo]));
    ctx.expect(rows[&waiting]["stage"] == "review", format!("W5 열린 PR 을 건드렸다 {}", rows[&waiting]));
}
