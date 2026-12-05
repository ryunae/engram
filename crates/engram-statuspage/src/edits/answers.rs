//! API 답에서 화면에 돌려줄 것만 고른다.

use super::*;

pub(super) fn put_answer(out: &Value) -> R<Value> {
    Ok(Value::dict([("item", at(out, "item")?.clone())]))
}

pub(super) fn with_replayed(item: Value, replayed: bool) -> Value {
    let mut d = vec![("item", item)];
    if replayed {
        d.push(("replayed", Value::Bool(true)));
    }
    merged(d, &Changes::new())
}

pub(super) fn capture_answer(out: &Value) -> R<Value> {
    let first = items(at(out, "items")?)?.first().cloned().ok_or_else(|| crash("IndexError: items"))?;
    Ok(with_replayed(first, truthy(at(out, "replayed")?)))
}

pub(super) fn project_answer(out: &Value) -> R<Value> {
    Ok(with_replayed(at(out, "project")?.clone(), truthy(get(out, "replayed")?)))
}

pub(super) fn link_answer(out: &Value) -> R<Value> {
    let Value::Dict(d) = out else { return Err(crash("TypeError: 답")) };
    Ok(Value::dict([("link", d.get("id").map_or_else(|| at(out, "link").cloned(), |v| Ok(v.clone()))?)]))
}

pub(super) fn purge_answer(out: &Value) -> R<Value> {
    Ok(out.clone())
}

pub(super) fn plain_answer(_out: &Value) -> R<Value> {
    Ok(Value::Dict(Changes::new()))
}

pub(super) fn routine_answer(out: &Value) -> R<Value> {
    Ok(Value::dict([
        ("version", at(out, "version")?.clone()),
        ("routine", at(out, "routine")?.clone()),
        ("noop", at(out, "noop")?.clone()),
    ]))
}
