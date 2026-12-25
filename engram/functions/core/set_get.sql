-- 봇 묶음 하나(마이그레이션 117). 바뀐 항목마다 지금 제목·종류·상태, 묶음이 만들었는지(made), 바꾼 칸(fields)과
-- 연결 변경(더함·뗌, 연결 종류 이름, 양쪽 항목 제목)을 늦은 것부터 낸다. 본문은 싣지 않는다.
CREATE OR REPLACE FUNCTION core.set_get(p_id bigint)
 RETURNS jsonb
 LANGUAGE plpgsql
 STABLE
AS $function$
declare s core.change_sets;
begin
  perform set_config('TimeZone', core.tz(), true);
  select * into s from core.change_sets where id = p_id;
  if not found then raise exception 'kb_reject:not_found'; end if;
  return core.set_head(to_jsonb(s)) || jsonb_build_object(
    'items', coalesce((
      select jsonb_agg(jsonb_build_object('item_id', g.item_id, 'title', a.title, 'kind', a.kind, 'status', a.status,
                                          'version', a.version, 'made', g.made, 'fields', g.fields, 'at', g.at)
                       order by g.at desc, g.item_id)
        from (select x.item_id, bool_or(x.version = 1) as made, max(x.received_at) as at,
                     coalesce((select jsonb_agg(distinct k order by k) from core.item_events y, jsonb_object_keys(y.changes) k
                                where y.set_id = p_id and y.item_id = x.item_id and y.version > 1), '[]') as fields
                from core.item_events x where x.set_id = p_id group by x.item_id) g
        cross join lateral (select * from core.state_at('infinity') z where z.id = g.item_id) a), '[]'),
    'links', coalesce((
      select jsonb_agg(jsonb_build_object('link_id', l.link_id, 'op', l.op, 'kind', l.kind, 'label', k.label, 'at', l.received_at,
                                          'from', jsonb_build_object('id', l.from_id, 'title', f.title, 'kind', f.kind),
                                          'to', jsonb_build_object('id', l.to_id, 'title', t.title, 'kind', t.kind))
                       order by l.received_at desc, l.link_id desc)
        from core.link_events l join core.items f on f.id = l.from_id join core.items t on t.id = l.to_id
        left join core.link_kinds k on k.name = l.kind
       where l.set_id = p_id), '[]'));
end $function$;
