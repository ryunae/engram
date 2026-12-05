//! 모듈 작업판(`work`)의 화면: `/dev` 개발 보드와 그 자료(`/dev.json`). 대시보드·봇 화면의 작업판 칸은 코어가 `work_read` 로 읽는다.

use super::*;
use crate::devscan;
use engram_core::expand;

pub(super) fn route(c: &Ctx<'_>, path: &str) -> Option<R<Out>> {
    if path != "/dev" {
        return None;
    }
    Some(dev(c))
}

fn dev(c: &Ctx<'_>) -> R<Out> {
    let (ops, qs, get) = (c.ops, c.qs, c.get);
    let Some(repo) = first(qs, "repo") else {
        let (got, scans) = dev_scans(ops, get)?;
        return page("개발", pages::dev_picker_page(&devscan::repo_cards(at(&got, "overview")?, &scans)?)?);
    };
    match dev_board(ops, get, repo)? {
        // 보드는 devboard.js 가 1분마다 /dev.json 으로 다시 그린다. 화면 전체 새로 고침은 그 그림을 지우므로 끈다
        Ok(data) => Ok(Out::Page(Drawn {
            code: 200,
            title: "개발".to_owned(),
            body: pages::dev_board_page(&data)?,
            refresh: false,
            edit: false,

            here: None,
            write: false,
        })),
        Err(to) => Ok(Out::Moved(to)),
    }
}

/// 개발 화면의 재료: 작업판 확인 대기, 작업판 개요, 이 맥의 저장소 폴더 검사.
fn dev_scans(ops: &Ops, get: Get<'_>) -> R<(Value, devscan::Scans)> {
    let got = fetch_concurrently(jobs![
        "work" => || work_read(get, "/work/now"),
        "overview" => || work_read(get, "/work/overview"),
    ])?;
    let roots = match ops.cfg.status("dev_root")? {
        Some(Value::Str(root)) if !root.is_empty() => devscan::repos_under(&expand(root).to_string_lossy()),
        _ => Vec::new(),
    };
    let mut paths = Vec::new();
    let overview = at(&got, "overview")?;
    if truthy(overview) {
        for r in items(at(overview, "lanes")?)? {
            if let Value::Str(p) = at(r, "dev_path")? {
                paths.push(Some(p.clone()));
            }
        }
    }
    paths.extend(roots.iter().cloned().map(Some));
    let scans = devscan::scan_all(&paths, today());
    Ok((got, scans))
}

/// 개발 보드 자료. 저장소가 목록에 없으면 고르기 화면 주소를 `Err` 로 준다.
/// 작업판을 못 읽으면 board 가 null 이고 git 줄은 그대로 그린다.
fn dev_board(ops: &Ops, get: Get<'_>, repo: &str) -> R<Result<Value, String>> {
    let (got, scans) = dev_scans(ops, get)?;
    let mut data = match devscan::board_data(at(&got, "overview")?, &scans, at(&got, "work")?, repo, today())? {
        Ok(d) => d,
        Err(to) => return Ok(Err(to)),
    };
    let r = s_of(at(&data, "repo")?)?.to_owned();
    let board = work_read(get, &format!("/work/board?{}", urlencode(&[("repo", r.as_str())])))?;
    if let Value::Dict(m) = &mut data {
        m.insert("board".into(), board);
    }
    Ok(Ok(data))
}

/// `/dev.json?repo=`: 개발 보드가 1분마다 다시 받는 자료. 저장소가 목록에 없으면 404.
pub fn dev_json(ops: &Ops, get: Get<'_>, query: &str) -> R<(u16, Value)> {
    let qs = parse_qs(query);
    Ok(match dev_board(ops, get, first(&qs, "repo").unwrap_or(""))? {
        Ok(d) => (200, d),
        Err(_) => (404, Value::dict([("error", Value::str("unknown_repo"))])),
    })
}
