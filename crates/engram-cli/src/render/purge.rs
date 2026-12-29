//! 지우기 답 글(`purge`, `purge-item`, `clear-history`, 지우지 못한 얽힌 것).

use super::*;

fn entangled_lines(rows: &Value) -> R<Vec<String>> {
    items(rows)?
        .iter()
        .map(|r| {
            let why = at(r, "why")?;
            let said = match why {
                Value::Str(w) if w == "event_on_other_item" => "이 원문의 기록이 바꾼 항목".to_owned(),
                Value::Str(w) if w == "project_of" => "이 원문의 프로젝트에 속한 항목".to_owned(),
                Value::Str(w) if w == "parent_of" => "이 원문의 프로젝트를 부모로 둔 하위 프로젝트".to_owned(),
                Value::Str(w) if w == "area_of" => "이 원문의 영역에 붙은 항목".to_owned(),
                w => str_of(w),
            };
            Ok(format!("- 얽힘: id {} | {said}", text(r, "item_id")?))
        })
        .collect()
}

fn id_list(v: &Value) -> R<String> {
    Ok(items(v)?.iter().map(|i| format!("id {}", str_of(i))).collect::<Vec<_>>().join(", "))
}

fn count_line(d: &Value, labels: &[(&str, &str)]) -> R<String> {
    let counts = at(d, "counts")?;
    let parts: Vec<String> = labels.iter().map(|(k, label)| Ok(format!("{label} {}", text(counts, k)?))).collect::<R<_>>()?;
    Ok(format!("- 행 수: {}", parts.join(" | ")))
}

pub fn render_purge(d: &Value) -> R<String> {
    let doc = text(d, "document_id")?;
    let head = if yes(d, "applied")? {
        format!("## 지웠어요 (원문 #{doc} | 지운 기록 {})", text(d, "purge_id")?)
    } else {
        format!("## 지우기 미리 보기 (원문 #{doc}): 아무것도 지우지 않았어요")
    };
    let ids = id_list(at(d, "items")?)?;
    let mut out = vec![head, format!("- 항목: {}", if ids.is_empty() { "없음" } else { &ids }), count_line(d, &PURGE_COUNTS)?];
    let mut lines = entangled_lines(at(d, "entangled")?)?;
    if lines.is_empty() {
        lines.push("- 얽힘: 없음".to_owned());
    }
    out.append(&mut lines);
    Ok(out.join("\n"))
}

pub fn render_purge_item(d: &Value) -> R<String> {
    let it = at(d, "item")?;
    let (title, id) = (text(it, "title")?, text(it, "id")?);
    let head = if yes(d, "applied")? {
        format!("## 지웠어요 ({title} #{id} | 지운 기록 {})", text(d, "purge_id")?)
    } else {
        format!("## 완전 삭제 미리 보기 ({title} #{id}): 아무것도 지우지 않았어요")
    };
    let mut out = vec![head, format!("- 항목: {}", id_list(at(d, "items")?)?)];
    if yes(d, "inside")? {
        out.push(format!("- 안의 항목: {}개", text(d, "inside")?));
    }
    if yes(d, "moved")? {
        out.push(format!("- 인박스로 옮길 항목: {}개", len(at(d, "moved")?)?));
    }
    let mut labels = PURGE_COUNTS.to_vec();
    labels.push(("documents", "원문"));
    out.push(count_line(d, &labels)?);
    Ok(out.join("\n"))
}

pub fn render_clear_history(d: &Value) -> R<String> {
    let n = at(d, "counts")?;
    let pid = get_or(d, "purge_id")?;
    let head = if truthy(pid) {
        format!("## 기록을 지웠어요 (지운 기록 {})", str_of(pid))
    } else {
        "## 기록 지우기 미리 보기: 아무것도 지우지 않았어요".to_owned()
    };
    Ok(format!(
        "{head}\n- 항목 {} | 지울 줄 {} | 줄인 줄 {} | 남는 줄 {} | 원문 {}",
        text(n, "items")?,
        text(n, "item_events")?,
        text(n, "trimmed")?,
        text(n, "kept")?,
        text(n, "documents")?
    ))
}

pub fn render_entangled(rows: &Value) -> R<String> {
    let mut out = vec!["## 지우지 않음: 얽힌 것이 있어요".to_owned()];
    out.extend(entangled_lines(rows)?);
    Ok(out.join("\n"))
}
