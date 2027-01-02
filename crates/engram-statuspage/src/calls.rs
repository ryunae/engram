//! `--calls`: 표준 입력의 JSON 한 줄을 Rust 함수로 돌리고 표준 출력에 JSON 한 줄을 쓴다. 시험 전용이다.
//!
//! 입력 `{"fn": "mdhtml.render", "args": [...], "kw": {...}}`, 출력 `{"ok": 값}`, `{"refused": {...}}`, `{"crash": "글"}`.
//! 함수를 더하려면 `run` 의 match 에 이름 하나를 더한다. 바이트는 정수 목록, `None` 은 `null` 이다.

use std::io::{BufRead, Write};
use std::path::Path;

use engram_core::json::{self, Value};
use indexmap::IndexMap;

use crate::date::Date;
use crate::edits::{self, Edit, Fail, Lit, Op, Refused};
use crate::ops::API_TIMEOUT;
use crate::pages::{self, Doc};
use crate::v::{R, Stop, at, crash, get, items, s_of};
use crate::{assets, devscan, mdhtml, opens, screen, tailnet};

struct Args<'a> {
    args: &'a [Value],
    kw: &'a Value,
}

impl Args<'_> {
    /// 위치 인자, 없으면 이름 인자, 없으면 `Null`.
    fn of(&self, i: usize, name: &str) -> R<&Value> {
        match self.args.get(i) {
            Some(v) => Ok(v),
            None => get(self.kw, name),
        }
    }

    fn text(&self, i: usize, name: &str) -> R<&str> {
        s_of(self.of(i, name)?)
    }

    fn opt(&self, i: usize, name: &str) -> R<Option<&str>> {
        let v = self.of(i, name)?;
        if matches!(v, Value::Null) { Ok(None) } else { s_of(v).map(Some) }
    }

    fn day(&self, i: usize, name: &str) -> R<Date> {
        Date::of(self.text(i, name)?)
    }

    fn day_opt(&self, i: usize, name: &str) -> R<Option<Date>> {
        self.opt(i, name)?.map(Date::of).transpose()
    }

    fn flag(&self, i: usize, name: &str) -> R<bool> {
        Ok(engram_core::py::truthy(self.of(i, name)?))
    }

    fn int(&self, i: usize, name: &str, default: i64) -> R<i64> {
        let v = self.of(i, name)?;
        if matches!(v, Value::Null) { Ok(default) } else { Ok(crate::v::num(v)? as i64) }
    }
}

fn strs(v: &Value) -> R<Vec<String>> {
    items(v)?.iter().map(|x| s_of(x).map(str::to_owned)).collect()
}

fn path_or_none(v: &Value) -> R<Option<String>> {
    if matches!(v, Value::Null) { Ok(None) } else { s_of(v).map(|s| Some(s.to_owned())) }
}

fn list_of(names: &[&str]) -> Value {
    Value::List(names.iter().map(|n| Value::str(*n)).collect())
}

fn edit_of(v: &Value) -> R<Edit> {
    let Value::Dict(changes) = at(v, "changes")? else { return Err(crash("TypeError: changes")) };
    Ok(Edit {
        op: s_of(at(v, "op")?)?.to_owned(),
        id: get(v, "id")?.clone(),
        version: get(v, "version")?.clone(),
        changes: changes.clone(),
        request_id: get(v, "request_id")?.clone(),
    })
}

fn edit_value(e: Edit) -> Value {
    Value::dict([
        ("op", Value::Str(e.op)),
        ("id", e.id),
        ("version", e.version),
        ("changes", Value::Dict(e.changes)),
        ("request_id", e.request_id),
    ])
}

fn op_value(op: &Op) -> Value {
    let fixed = op.fixed.iter().map(|(k, v): &(&str, Lit)| ((*k).to_owned(), v.value())).collect();
    let renames = op.renames.iter().map(|(a, b)| ((*a).to_owned(), Value::str(*b))).collect();
    Value::dict([
        ("name", Value::str(op.name)),
        ("needs", list_of(op.needs)),
        ("may", list_of(op.may)),
        ("fixed", Value::Dict(fixed)),
        ("kinds", list_of(op.kinds)),
        ("kept", list_of(op.kept)),
        ("renames", Value::Dict(renames)),
    ])
}

fn wiki_of(v: &Value) -> R<Option<IndexMap<String, String>>> {
    match v {
        Value::Null => Ok(None),
        Value::Dict(d) => d.iter().map(|(k, x)| Ok((k.clone(), s_of(x)?.to_owned()))).collect::<R<_>>().map(Some),
        _ => Err(crash("TypeError: wiki")),
    }
}

fn bytes_of(v: &Value) -> R<Option<Vec<u8>>> {
    if matches!(v, Value::Null) {
        return Ok(None);
    }
    items(v)?.iter().map(|n| Ok(crate::v::num(n)? as u8)).collect::<R<Vec<u8>>>().map(Some)
}

fn to_toml(v: &Value) -> Option<toml::Value> {
    Some(match v {
        Value::Null => return None,
        Value::Bool(b) => toml::Value::Boolean(*b),
        Value::Int(n) => toml::Value::Integer(n.parse().ok()?),
        Value::Float(f) => toml::Value::Float(*f),
        Value::Str(s) => toml::Value::String(s.clone()),
        Value::List(x) => toml::Value::Array(x.iter().filter_map(to_toml).collect()),
        Value::Dict(d) => toml::Value::Table(d.iter().filter_map(|(k, x)| Some((k.clone(), to_toml(x)?))).collect()),
    })
}

fn load_value(x: &opens::Load) -> Value {
    Value::List(vec![Value::int(x.at.micros.into()), Value::str(x.place.as_str()), Value::str(x.client.as_str())])
}

fn counts_value(n: opens::Counts) -> Value {
    Value::dict([("all", Value::int(n.all.into())), ("local", Value::int(n.local.into())), ("tailnet", Value::int(n.tailnet.into()))])
}

fn loads_of(v: &Value) -> R<Vec<opens::Load>> {
    let mut out = Vec::new();
    for row in items(v)? {
        let [stamp, place, client] = items(row)? else { return Err(crash("ValueError: 줄")) };
        let at = crate::date::parse_stamp(s_of(stamp)?).ok_or_else(|| crash("ValueError: 시각"))?.0;
        out.push(opens::Load { at, place: s_of(place)?.to_owned(), client: s_of(client)?.to_owned(), page: String::new() });
    }
    Ok(out)
}

fn scans_value(scans: devscan::Scans) -> Value {
    Value::Dict(scans.into_iter().map(|(k, v)| (k.unwrap_or_else(|| "null".to_owned()), v)).collect())
}

fn text_of(v: &Value) -> Option<&str> {
    match v {
        Value::Str(s) => Some(s),
        _ => None,
    }
}

fn pair(a: String, b: String) -> Value {
    Value::List(vec![Value::Str(a), Value::Str(b)])
}

fn tile_row(t: pages::Tile) -> Value {
    Value::List(vec![t.0, Value::Str(t.1), Value::str(t.2)])
}

fn dates(d: (Date, Date)) -> Value {
    pair(d.0.iso(), d.1.iso())
}

fn page_const(name: &str) -> R<Value> {
    Ok(match name {
        "CSS" => Value::str(&*assets::CSS),
        "CANVAS_CSS" => Value::str(assets::CANVAS_CSS),
        "ICON_SPRITE" => Value::str(assets::ICON_SPRITE),
        "NAV_ICONS" => Value::Dict(pages::NAV_ICONS.iter().map(|(k, v)| ((*k).to_owned(), Value::str(*v))).collect()),
        "BOT_TILE" => pages::bot_tile_row(),
        "REFRESH" => Value::str(assets::REFRESH),
        "BUILD" => Value::str(&*pages::BUILD),
        other => return Err(crash(format!("없는 상수: {other}"))),
    })
}

/// 이름 → 함수.
fn run(name: &str, a: &Args<'_>) -> Result<Value, Fail> {
    Ok(match name {
        "mdhtml.render" => {
            let wiki = wiki_of(a.of(1, "wiki")?)?;
            let text = a.text(0, "text")?;
            let mark = a.opt(4, "mark")?.unwrap_or("");
            Value::Str(mdhtml::render(text, wiki.as_ref(), a.flag(2, "cont")?, a.flag(3, "cut")?, mark))
        }
        "mdhtml.render_doc" => {
            let wiki = wiki_of(a.of(1, "wiki")?)?;
            let (html, heads) = mdhtml::render_doc(a.text(0, "text")?, wiki.as_ref(), a.flag(2, "cont")?, false);
            let heads = heads.into_iter().map(|h| Value::List(vec![Value::int(h.level as i128), Value::Str(h.id), Value::Str(h.text)]));
            Value::List(vec![Value::Str(html), Value::List(heads.collect())])
        }
        "opens.how" => opens::how(text_of(get(a.of(0, "headers")?, "X-Engram-Seen")?)).map_or(Value::Null, Value::str),
        "opens.read" => {
            let (loads, marks) = opens::read(Path::new(a.text(0, "path")?))?;
            let marks = marks.into_iter().map(|(k, v)| (k, Value::List(v.into_iter().map(Value::Str).collect()))).collect();
            Value::List(vec![Value::List(loads.iter().map(load_value).collect()), Value::Dict(marks)])
        }
        "opens.visits" => {
            let got = opens::visits(&loads_of(a.of(0, "loads")?)?, a.int(1, "gap", opens::GAP_SECS)?)?;
            Value::Dict(got.into_iter().map(|(k, n)| (k, counts_value(n))).collect())
        }
        "opens.table" => opens::table(Path::new(a.text(0, "path")?), a.day(1, "today")?, a.int(2, "rows", opens::ROWS)?)?,
        "devscan.scan" => devscan::scan(a.opt(0, "path")?, a.day(1, "today")?),
        "devscan.road_past" => {
            let (past, more) = devscan::road_past(a.opt(0, "path")?.unwrap_or(""), a.day(1, "today")?);
            Value::dict([("past", Value::List(past)), ("more", Value::int(i128::try_from(more).unwrap_or(0)))])
        }
        "devscan.scan_all" => {
            let paths = items(a.of(0, "paths")?)?.iter().map(path_or_none).collect::<R<Vec<_>>>()?;
            scans_value(devscan::scan_all(&paths, a.day(1, "today")?))
        }
        "devscan.clear_cache" => {
            devscan::clear_cache();
            Value::Null
        }
        "devscan.repos_under" => list_of(&devscan::repos_under(a.text(0, "root")?).iter().map(String::as_str).collect::<Vec<_>>()),
        "edits.parse" => edit_value(edits::parse(a.of(0, "raw")?)?),
        "edits.to_api" => {
            let (method, path, body) = edits::to_api(&edit_of(a.of(0, "edit")?)?, a.text(1, "owner")?)?;
            Value::List(vec![Value::str(method), Value::str(path), body])
        }
        "edits.answer" => edits::answer(&edit_of(a.of(0, "edit")?)?, a.of(1, "out")?)?,
        "edits.for_log" => edit_value(edits::for_log(edit_of(a.of(0, "e")?)?, a.of(1, "item")?, a.of(2, "types")?)?),
        "edits.for_skip" => edit_value(edits::for_skip(edit_of(a.of(0, "e")?)?, a.of(1, "item")?, a.of(2, "types")?)?),
        "edits.for_detach" => edit_value(edits::for_detach(edit_of(a.of(0, "e")?)?, a.of(1, "item")?, a.of(2, "types")?)?),
        "edits.for_project" => edit_value(edits::for_project(edit_of(a.of(0, "e")?)?, a.of(1, "item")?, a.of(2, "types")?)?),
        "edits.for_work_kind" => edit_value(edits::for_work_kind(edit_of(a.of(0, "e")?)?, a.of(1, "item")?, a.of(2, "types")?)?),
        "edits.task_fits" => edit_value(edits::task_fits(edit_of(a.of(0, "e")?)?, a.of(1, "item")?, a.of(2, "types")?)?),
        "edits.item_fits" => edit_value(edits::item_fits(edit_of(a.of(0, "e")?)?, a.of(1, "item")?, a.of(2, "types")?)?),
        "edits.device" => Value::Str(edits::device(&strs(a.of(0, "allowed")?)?, a.text(1, "tailscale")?, a.text(2, "ip")?)?),
        "edits.origin_ok" => {
            let h = a.of(0, "headers")?;
            Value::Bool(edits::origin_ok(text_of(get(h, "Host")?), text_of(get(h, "Origin")?), "http://"))
        }
        "edits.owner" => {
            let Some(toml::Value::Table(raw)) = to_toml(a.of(0, "raw")?) else { return Err(crash("TypeError: raw").into()) };
            Value::Str(edits::owner(&raw)?)
        }
        "edits.load" => edits::load(bytes_of(a.of(0, "body")?)?.as_deref()),
        "edits.loggable" => {
            let (op, id) = edits::loggable(a.of(0, "raw")?);
            pair(op, id)
        }
        "edits.query_id" => edits::query_id(a.text(0, "s")?).map_or(Value::Null, |n| Value::int(n.into())),
        "edits.ops" => Value::List(edits::all_ops().map(op_value).collect()),
        "pages.const" => page_const(a.text(0, "name")?)?,
        "pages.tile" => Value::Str(pages::tile(a.of(0, "t")?, a.of(1, "big")?, a.text(2, "line")?, a.text(3, "cls")?)?),
        "pages.task_tile" => tile_row(pages::task_tile(a.of(0, "d")?)?),
        "pages.event_tile" => tile_row(pages::event_tile(a.of(0, "d")?)?),
        "pages.project_tile" => tile_row(pages::project_tile(a.of(0, "d")?)?),
        "pages.retro_tile" => tile_row(pages::retro_tile(a.of(0, "d")?)?),
        "pages.note_tile" => tile_row(pages::note_tile(a.of(0, "d")?)?),
        "pages.bot_tile" => tile_row(pages::bot_tile(a.of(0, "d")?)?),
        "pages.review_rows" => Value::List(pages::review_rows(a.of(0, "rows")?, a.day(1, "today")?)?.into_iter().cloned().collect()),
        "pages.task_bujo" => {
            let [key, it, badge] = items(a.of(0, "row")?)? else { return Err(crash("TypeError: row").into()) };
            Value::Str(pages::task_bujo(s_of(key)?, it, s_of(badge)?)?)
        }
        "pages.year_md" => Value::Str(pages::year_md(a.text(0, "day")?, a.day(1, "today")?)?),
        "pages.note_li" => Value::Str(pages::note_li(a.of(0, "it")?, a.of(1, "owner")?, a.opt(2, "when")?.map(str::to_owned))?),
        "pages.who" => pages::who(a.of(0, "actor")?, Some(a.of(1, "said_by")?), a.of(2, "owner")?),
        "pages.in_order" => {
            let key = |r: &&Value| items(r).ok().and_then(|x| x.first()).and_then(text_of).unwrap_or("").to_owned();
            let rows: Vec<(String, &Value)> = items(a.of(0, "rows")?)?.iter().map(|r| (key(&r), r)).collect();
            let got = pages::in_order(rows, a.of(1, "saved")?, |r| r.0.as_str())?;
            Value::List(got.into_iter().map(|r| r.1.clone()).collect())
        }
        "pages.fold_line" => {
            let (d, busy) = (a.of(0, "d")?, items(a.of(2, "busy")?)?.len());
            let n = |i, name| Ok::<_, Stop>(a.int(i, name, 0)? as usize);
            let bots = matches!(a.of(4, "bots")?, Value::Null) || a.flag(4, "bots")?; // 기본값이 True 다
            // 일간의 확인할 것 줄(맨 위)과 둘러보기 줄(아래)을 이어서 준다
            let top = pages::attention(d, n(3, "inbox_n")?, n(5, "review")?, n(6, "work_check")?, "")?;
            Value::Str(top + &pages::fold_line(d, get(d, "board_tiles")?, a.text(1, "word")?, busy, bots)?)
        }
        "pages.project_task" => {
            Value::Str(pages::project_task(a.of(0, "it")?, a.text(1, "status")?, a.flag(2, "place")?, a.of(3, "work")?)?)
        }
        "pages.project_names" => {
            list_of(&pages::project_names(a.of(0, "projects")?, &pages::HOMES)?.iter().map(String::as_str).collect::<Vec<_>>())
        }
        "pages.project_select" => Value::Str(pages::project_select(a.of(0, "it")?, a.of(1, "choices")?)?),
        "pages.nav_icon" => Value::Str(pages::nav_icon(a.text(0, "href")?)),
        "pages.icon" => Value::Str(pages::icon(a.text(0, "name")?)),
        "pages.ev_form" => Value::Str(pages::ev_form(a.day(0, "day")?, a.day(1, "today")?)),
        "pages.short_time" => Value::Str(pages::short_time(a.of(0, "iso")?)?),
        "pages.made_line" => Value::Str(pages::made_line(a.of(0, "it")?, a.of(1, "owner")?, a.day(2, "today")?)?),
        "pages.area_rows" => Value::List(pages::area_rows(a.of(0, "it")?, a.of(1, "choices")?)?),
        "pages.area_box" => Value::Str(pages::area_box(a.of(0, "it")?, a.of(1, "choices")?)?),
        "pages.run_rows" => Value::List(pages::run_rows(a.text(0, "title")?, a.of(1, "m")?)?),
        "pages.board_tiles" => pages::board_tiles(a.of(0, "mods")?)?,
        "pages.parse_month" => pages::parse_month(a.text(0, "s")?).map_or(Value::Null, |d| Value::Str(d.iso())),
        "pages.cal_bounds" => dates(pages::cal_bounds(a.day(0, "month")?)?),
        "pages.period_bounds" => dates(pages::period_bounds(a.text(0, "view")?, a.day_opt(1, "at")?, a.day(2, "today")?)?),
        "pages.board" => Value::Str(pages::board(a.of(0, "d")?, a.of(1, "tiles")?)?),
        "pages.search_page" => Value::Str(pages::search_page(a.of(0, "rows")?, a.text(1, "q")?, None, a.day(2, "today")?, None)?),
        "pages.inbox_page" => Value::Str(pages::inbox_page(a.of(0, "page")?, a.day(1, "today")?, a.of(2, "projects")?)?),
        "pages.canvas_picker" => Value::Str(pages::canvas_picker(a.of(0, "groups")?)?),
        "pages.canvas_page" => Value::Str(pages::canvas_page(a.of(0, "data")?)?),
        "pages.routines_page" => Value::Str(pages::routines_page(a.of(0, "d")?)?),
        "pages.tasks_page" => Value::Str(pages::tasks_page(a.of(0, "today")?, a.of(1, "owner")?, a.of(2, "projects")?, &Value::Null, "")?),
        "pages.calendar_page" => {
            let pick = a.of(5, "pick")?;
            let pick = if matches!(pick, Value::Null) { None } else { Some(crate::v::num(pick)? as i64) };
            let cal = pages::Cal {
                at: pages::Span::Month(a.day(2, "month")?),
                today: a.day(3, "today")?,
                sel: a.day_opt(4, "sel")?,
                pick,
                picked: a.of(6, "picked")?,
                late: "",
            };
            Value::Str(pages::calendar_page(a.of(0, "p")?, a.of(1, "ahead")?, &cal)?)
        }
        "pages.projects_page" => {
            let (none, every) = (Value::List(Vec::new()), a.of(2, "every")?); // 기본값이 () 다
            Value::Str(pages::projects_page(
                a.of(0, "rows")?,
                a.day(1, "today")?,
                if matches!(every, Value::Null) { &none } else { every },
                a.opt(3, "kind")?.unwrap_or("project"),
            )?)
        }
        "pages.bots_page" => Value::Str(pages::bots_page(a.of(0, "groups")?, a.of(1, "owner")?, a.flag(2, "one")?, a.of(3, "work")?)?),
        "pages.module_page" => Value::Str(pages::module_page(a.of(0, "t")?, a.of(1, "m")?)?),
        "pages.tags_page" => Value::Str(pages::tags_page(a.of(0, "data")?, a.of(1, "top")?, usize::MAX)?),
        "pages.notes_page" => Value::Str(pages::notes_page(a.of(0, "data")?, &strs(a.of(1, "tags")?)?, a.opt(2, "q")?, a.of(3, "owner")?)?),
        "pages.retro_page" => Value::Str(pages::retro_page(a.of(0, "data")?, a.of(1, "owner")?)?),
        "pages.item_page" => {
            let (no_choices, choices) = (Value::List(Vec::new()), a.of(4, "choices")?);
            let choices = if matches!(choices, Value::Null) { &no_choices } else { choices };
            Value::Str(pages::item_page(a.of(0, "it")?, a.of(1, "links")?, a.of(2, "journal")?, a.of(3, "owner")?, choices)?)
        }
        "pages.project_body" => {
            Value::Str(pages::project_body(a.of(0, "d")?, a.of(1, "owner")?, a.of(2, "types")?, a.day_opt(3, "today")?, a.of(4, "work")?)?)
        }
        "pages.status_body" => {
            Value::Str(pages::status_body(a.of(0, "s")?, a.text(1, "msg")?, a.flag(2, "local")?, a.of(3, "opened")?, &Value::Null)?)
        }
        "pages.purged_page" => Value::Str(pages::purged_page(a.of(0, "p")?, a.of(1, "owner")?)?),
        "pages.asset" => match pages::asset(a.text(0, "path")?) {
            Some((text, ctype, now)) => Value::List(vec![Value::str(text), Value::str(ctype), Value::Bool(now)]),
            None => Value::Null,
        },
        "pages.nav" => Value::Str(pages::nav(
            a.of(0, "tiles")?,
            a.text(1, "path")?,
            a.of(2, "order")?,
            &Value::Null,
            &engram_core::module::Modules::all_on(),
        )?),
        "pages.doc" => {
            let o = Doc {
                refresh: a.flag(3, "refresh")?,
                board: a.flag(4, "board")?,
                seen: a.flag(5, "seen")?,
                scroll: a.flag(6, "scroll")?,
                edit: a.flag(7, "edit")?,
                canvas: a.flag(8, "canvas")?,
                dev: false,
                find: false,
                write: false,
                ledger: false,
                libretto: false,
            };
            let (page, policy) = pages::doc(a.text(0, "title")?, a.text(1, "nav_html")?, a.text(2, "main_html")?, o);
            pair(page, policy)
        }
        "pages.note_form" => Value::Str(pages::note_form(a.opt(0, "tag")?)),
        "pages.pedit_form" => Value::Str(pages::pedit_form_at(a.of(0, "p")?, &strs(a.of(1, "statuses")?)?, false, None)?),
        "pages.iedit_form" => {
            let (no_choices, choices) = (Value::List(Vec::new()), a.of(1, "choices")?);
            let choices = if matches!(choices, Value::Null) { &no_choices } else { choices };
            Value::Str(pages::iedit_form(a.of(0, "it")?, choices, a.opt(2, "body")?.unwrap_or(""))?)
        }
        "pages.statuses_of" => {
            list_of(&pages::statuses_of(a.of(0, "p")?, a.of(1, "types")?)?.iter().map(String::as_str).collect::<Vec<_>>())
        }
        "pages.arrow_a" => Value::Str(pages::arrow_a(a.text(0, "href")?, a.text(1, "text")?)),
        "pages.task_groups" => Value::Str(pages::task_groups(
            a.of(0, "d")?,
            a.of(1, "owner")?,
            a.flag(2, "bare")?,
            a.opt(3, "add")?.unwrap_or(""),
            &Value::Null,
        )?),
        "pages.wiki_targets" => Value::Dict(pages::wiki_targets(a.of(0, "links")?)?.into_iter().map(|(k, v)| (k, Value::Str(v))).collect()),
        "pages.day_record" => Value::Str(pages::day_record(a.of(0, "d")?, a.of(1, "owner")?)?),
        "ops.status" => {
            let cfg = crate::ops::Cfg::load(a.text(0, "config")?).map_err(crash)?;
            crate::ops::Ops::new(cfg).map_err(crash)?.status()?
        }
        "statuspage.utun_ip" => {
            tailnet::utun_ip(a.text(0, "ifconfig")?).map_err(|()| crash("ValueError: 주소"))?.map_or(Value::Null, Value::Str)
        }
        "statuspage.tailscale_ip" => tailnet::tailscale_ip(a.of(0, "raw")?)?.map_or(Value::Null, Value::Str),
        "statuspage.module_data" => screen::module_data(a.text(0, "url")?, a.int(1, "days", 7)?)?,
        "statuspage.module_tiles" => screen::module_tiles(a.of(0, "raw")?)?,
        "statuspage.edit_form" => {
            let api = a.text(0, "api")?;
            let task_id = a.int(1, "task_id", 0)?;
            screen::edit_form(&|p| engram_cli::http::call(api, "GET", p, None, API_TIMEOUT), task_id, a.of(2, "owner")?)?
        }
        "statuspage.api_refusal" => {
            let err = a.of(0, "err")?;
            let status = engram_cli::Status::Code(crate::v::num(at(err, "status")?)? as u16);
            let (code, out) = screen::api_refusal(status, at(err, "body")?, a.opt(1, "op")?.and_then(edits::op_of))?;
            Value::List(vec![Value::int(code.into()), out])
        }
        other => return Err(crash(format!("없는 함수: {other}")).into()),
    })
}

fn one(line: &str) -> Value {
    let got = (|| {
        let req = json::loads_marked(line).map_err(|_| crash("ValueError: 입력"))?;
        let no_kw = Value::Dict(IndexMap::new());
        let kw = match get(&req, "kw")? {
            Value::Null => &no_kw,
            kw => kw,
        };
        run(s_of(at(&req, "fn")?)?, &Args { args: items(get(&req, "args")?).unwrap_or(&[]), kw })
    })();
    match got {
        Ok(v) => Value::dict([("ok", v)]),
        Err(Fail::Refused(Refused { code, field, log_note })) => {
            let or_none = |x: Option<String>| x.map_or(Value::Null, Value::Str);
            Value::dict([(
                "refused",
                Value::dict([("code", Value::str(code)), ("field", or_none(field)), ("log_note", or_none(log_note))]),
            )])
        }
        Err(Fail::Stop(stop)) => Value::dict([("crash", Value::Str(stop_text(stop)))]),
    }
}

fn stop_text(stop: Stop) -> String {
    match stop {
        Stop::Input(s) | Stop::Say(s) | Stop::Crash(s) => s,
        Stop::Api(status, _) => format!("Api {}", status.text()),
    }
}

pub fn serve() {
    let mut out = std::io::stdout().lock();
    for line in std::io::stdin().lock().lines() {
        let Ok(line) = line else { return };
        let answer = json::dumps(&one(&line), true, false);
        if writeln!(out, "{answer}").and_then(|()| out.flush()).is_err() {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers_three_shapes() {
        let ok = one(r#"{"fn": "mdhtml.render", "args": ["*가*"], "kw": {"cut": false}}"#);
        assert_eq!(json::dumps(&ok, false, false), r#"{"ok": "<p><em>가</em></p>"}"#);
        let refused = one(r#"{"fn": "edits.parse", "args": [[]]}"#);
        assert_eq!(json::dumps(&refused, false, false), r#"{"refused": {"code": "bad_request", "field": "body", "log_note": null}}"#);
        let crashed = one(r#"{"fn": "없음", "args": []}"#);
        assert!(matches!(at(&crashed, "crash"), Ok(Value::Str(_))));
    }
}
