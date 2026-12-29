//! 넓은 화면(1200 이상)의 세 칸: 왼쪽 지금 선, 가운데 고른 것, 오른쪽 나를 기다리는 것과 봇이 하는 중.
//! 고른 것은 따로 주소를 두지 않고 항목·제안 화면 자체다. 그 화면이 지금 선을 곁에 싣고, 1200 아래에서는 곁을 감춰 지금처럼 본문만 보인다.
//! 노트는 노트 자리에서 연다: 왼쪽 칸이 지금 선 대신 그 노트를 연 노트 목록이고 탭도 「노트」다(오른쪽 칸은 같다).
//! 지금 화면은 가운데에 맨 위 기다림을 연다. HTML 에만 그린다(.md·.json 은 이 페이지의 본문 그대로).

use crate::Web;
use crate::doc::{Block, Close, Doc, Kind, Row, Tab, Tri};
use crate::guard::Caller;
use crate::icons::Icon;
use crate::note_list::Ask as NotesAsk;
use crate::views::{item, note_list, now, proposal};
use crate::words;

fn rows_mut(blocks: &mut [Block]) -> impl Iterator<Item = &mut Row> {
    blocks.iter_mut().flat_map(|b| match b {
        Block::Section(s) => s.groups.iter_mut().flat_map(|g| g.rows.iter_mut()).collect::<Vec<_>>(),
        _ => Vec::new(),
    })
}

/// 가운데에 열린 것과 같은 줄에 표시를 단다.
fn mark(blocks: &mut [Block], id: &str, kinds: &[Kind]) {
    for r in rows_mut(blocks) {
        if r.id.as_deref() == Some(id) && kinds.contains(&r.kind) {
            r.sel = true;
        }
    }
}

const ITEM_KINDS: &[Kind] = &[Kind::Task, Kind::TaskDone, Kind::Note, Kind::Log, Kind::Event];

/// 지금 화면: 맨 위 기다림을 가운데에 연다. 기다림이 없거나 못 읽으면 가운데는 안내 한 줄이다.
pub async fn now_page(web: &Web, who: &Caller, d: &mut Doc) {
    if d.status != 200 {
        return;
    }
    let mut detail = Vec::new();
    if let Some(id) = now::top_waiting(&d.blocks) {
        let p = proposal::load(web, who, &id, &proposal::Ask { edit: false, say: None }, None).await;
        if p.status == 200 {
            detail.extend(p.blocks.into_iter().filter(|b| matches!(b, Block::Proposal(_))));
            mark(&mut d.blocks, &id, &[Kind::Proposal]);
        }
    }
    d.tri = Some(Tri { line: Vec::new(), detail, label: words::DETAIL_TOP, close: None, wide_edit: false });
}

/// 항목 화면: 지금 선을 곁에 싣고 그 항목 줄에 표시를 단다. 지금 선을 못 읽으면 곁 없이 본문만 그린다.
/// 노트는 지금 선 대신 노트 목록(`notes`, 그 노트를 연 목록)을 싣는다(`note_page`).
pub async fn item_page(web: &Web, who: &Caller, d: &mut Doc, id: &str, notes: &NotesAsk) {
    if is_note(d) && note_page(web, who, d, id, notes).await {
        return;
    }
    host(web, who, d, id, ITEM_KINDS, words::DETAIL_ITEM).await;
}

/// 본문이 노트 하나다(작업일지는 노트 목록에 없으니 지금 선을 싣는다).
fn is_note(d: &Doc) -> bool {
    d.blocks.iter().any(|b| matches!(b, Block::Item(it) if it.kind == Kind::Note))
}

/// 노트 본문을 고치는 중이면 가운데 칸을 오른쪽 칸까지 넓힌다(긴 글을 좁은 칸에서 쓰지 않게).
fn editing_body(d: &Doc) -> bool {
    d.blocks.iter().any(|b| {
        matches!(b, Block::Item(it) if matches!(it.kind, Kind::Note | Kind::Log)
            && it.edit.as_ref().is_some_and(|e| e.open && e.body.is_some()))
    })
}

/// 노트 화면: 왼쪽 칸은 그 노트를 연 노트 목록(고른 노트 줄에 표시), 오른쪽 칸은 다른 항목처럼 기다림과 봇이다.
/// 1200 위에서도 탭은 「노트」이고, 가운데 칸 닫기는 그 목록으로 간다. 목록을 못 읽으면 거짓(다른 항목처럼 지금 선을 싣는다).
/// 기다림과 봇을 못 읽으면 오른쪽 칸만 빈다.
async fn note_page(web: &Web, who: &Caller, d: &mut Doc, id: &str, notes: &NotesAsk) -> bool {
    if d.status != 200 {
        return true;
    }
    let (list, line) = tokio::join!(note_list::side(web, who, notes, id), now::line(web, who));
    let Some(list) = list else { return false };
    let mut side: Vec<Block> = line.map(|l| l.into_iter().filter(now::side).collect()).unwrap_or_default();
    item::link_blocks(&mut side);
    let mut cols = vec![Block::Section(list)];
    cols.extend(side);
    let close = Close { href: notes.fresh().href(), label: words::DETAIL_LIST, icon: Icon::Note };
    d.tri = Some(Tri { line: cols, detail: Vec::new(), label: words::DETAIL_NOTE, close: Some(close), wide_edit: editing_body(d) });
    d.wide = false;
    true
}

/// 제안 화면: 지금 선을 곁에 싣고 기다림의 그 카드에 표시를 단다.
pub async fn proposal_page(web: &Web, who: &Caller, d: &mut Doc, id: &str) {
    host(web, who, d, id, &[Kind::Proposal], words::DETAIL_PROPOSAL).await;
}

async fn host(web: &Web, who: &Caller, d: &mut Doc, id: &str, kinds: &[Kind], label: &'static str) {
    if d.status != 200 {
        return;
    }
    let Ok(mut line) = now::line(web, who).await else { return };
    item::link_blocks(&mut line);
    mark(&mut line, id, kinds);
    let close = Close { href: now::PATH.to_owned(), label: words::DETAIL_CLOSE, icon: Icon::Now };
    d.tri = Some(Tri { line, detail: Vec::new(), label, close: Some(close), wide_edit: editing_body(d) });
    // 세 칸에서는 왼쪽이 지금 선이라 「지금」을 켜 보인다(1200 아래는 항목 종류의 탭)
    d.tab_wide = Some(Tab::Now);
    // 여백은 가운데 칸 안에서 본문 아래로 쌓는다(넓은 여백 칸은 세 칸이 맡는다)
    d.wide = false;
}
