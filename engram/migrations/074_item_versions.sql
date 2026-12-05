-- 074: 노트 옛 판 읽기. 읽는 함수 둘을 더한다. 표와 데이터는 그대로다.
-- 본문을 고칠 때마다 그때의 본문 전체가 변경 기록(core.item_events 의 changes.body)에 남는다. 이 함수들은 그것을 판 번호로 꺼낸다.
-- 판 번호는 항목의 version 이다. 본문이 바뀐 판만 센다(제목·태그만 고친 판은 본문이 그 앞 판과 같다).
-- 「기록 지우기」나 완전 삭제로 본문이 지워진 판은 나오지 않는다. 되돌리기는 쓰는 함수(core.update_item)가 그대로 한다.

-- 본문이 바뀐 판의 목록. 새 판이 먼저다.
create or replace function core.item_versions(p_id bigint, p_limit integer) returns jsonb
language plpgsql as $$
begin
  perform set_config('TimeZone', core.tz(), true);
  return (
    select coalesce(jsonb_agg(jsonb_build_object('version', t.version, 'actor', t.actor, 'at', t.received_at,
                                                 'chars', char_length(t.changes ->> 'body'))
                              order by t.version desc), '[]')
      from (select e.version, e.actor, e.received_at, e.changes
              from core.item_events e
             where e.item_id = p_id and jsonb_typeof(e.changes -> 'body') = 'string'
             order by e.version desc limit p_limit) t);
end $$;

-- p_version 때의 본문. 그 판이 본문을 바꾸지 않았으면 그 앞에서 마지막으로 바뀐 본문이다. 없으면 null.
-- current 는 항목의 지금 판, version 은 이 본문이 적힌 판이다.
create or replace function core.item_version(p_id bigint, p_version integer) returns jsonb
language plpgsql as $$
begin
  perform set_config('TimeZone', core.tz(), true);
  return (
    select jsonb_build_object('id', i.id, 'kind', i.kind, 'title', i.title, 'current', i.version,
                              'version', e.version, 'actor', e.actor, 'at', e.received_at, 'body', e.changes ->> 'body')
      from core.items i
      join lateral (select v.version, v.actor, v.received_at, v.changes
                      from core.item_events v
                     where v.item_id = i.id and v.version <= p_version and jsonb_typeof(v.changes -> 'body') = 'string'
                     order by v.version desc limit 1) e on true
     where i.id = p_id);
end $$;
