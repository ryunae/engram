-- 봇 묶음 목록(마이그레이션 117). 마지막에 쓴 때가 늦은 것부터. p_actor 가 있으면 그 이름표만, p_since 뒤에 쓴 것만.
-- 줄마다 바뀐 항목 수(items), 그중 묶음이 만든 수(made), 연결 바꾼 수(links), 앞의 항목 제목 셋(titles)을 붙인다.
CREATE OR REPLACE FUNCTION core.set_list(p_actor text, p_since timestamp with time zone, p_limit integer)
 RETURNS jsonb
 LANGUAGE plpgsql
 STABLE
AS $function$
declare v_total integer; v_rows jsonb;
begin
  perform set_config('TimeZone', core.tz(), true);
  select count(*)::integer into v_total from core.change_sets s
   where (p_actor is null or s.actor = p_actor) and (p_since is null or s.last_at >= p_since);
  select coalesce(jsonb_agg(core.set_head(to_jsonb(s)) || c.counts order by s.last_at desc, s.id desc), '[]') into v_rows
    from (select * from core.change_sets s
           where (p_actor is null or s.actor = p_actor) and (p_since is null or s.last_at >= p_since)
           order by s.last_at desc, s.id desc limit p_limit) s
    cross join lateral (
      select jsonb_build_object(
        'items', (select count(distinct x.item_id) from core.item_events x where x.set_id = s.id),
        'made', (select count(*) from core.item_events x where x.set_id = s.id and x.version = 1),
        'links', (select count(*) from core.link_events l where l.set_id = s.id),
        'titles', coalesce((select jsonb_agg(t.title order by t.at, t.id)
                              from (select i.id, i.title, min(x.received_at) as at from core.item_events x join core.items i on i.id = x.item_id
                                     where x.set_id = s.id group by i.id, i.title order by min(x.received_at), i.id limit 3) t), '[]')) as counts) c;
  return jsonb_build_object('rows', v_rows, 'total', v_total);
end $function$;
