CREATE OR REPLACE FUNCTION core.proposal_list(p_limit integer, p_item bigint)
 RETURNS jsonb
 LANGUAGE plpgsql
 STABLE
AS $function$
declare v_total integer; v_rows jsonb;
begin
  perform set_config('TimeZone', core.tz(), true);
  -- 열린 제안 가운데 지금 볼 것: 「나중에」 시각이 지났고, 항목이 살아 있고, 기억 제안은 아직 확인필요가 붙어 있는 것.
  -- 옛 화면이 기억을 먼저 받아들이면(확인필요를 떼면) 그 제안은 여기서 빠진다. 나누기 제안은 별이 맨 위 별일 때만 본다
  select count(*)::integer, coalesce(jsonb_agg(t.r order by t.id) filter (where t.n <= p_limit), '[]')
    into v_total, v_rows
    from (select p.id, row_number() over (order by p.id) as n,
                 core.proposal_head(to_jsonb(p)) || jsonb_build_object('item', jsonb_build_object(
                   'id', s.id, 'title', s.title, 'kind', s.kind, 'type', i.type, 'version', s.version, 'status', s.status)) as r
            from core.proposals p
            join core.items i on i.id = p.item_id
            cross join lateral (select * from core.state_at('infinity') x where x.id = p.item_id) s
           where p.status = 'open' and (p.later_until is null or p.later_until <= now())
             and (p_item is null or p.item_id = p_item)
             and s.status is distinct from 'cancelled'
             and (p.kind <> 'memory' or '확인필요' = any(s.tags))
             and (p.kind <> 'split' or core.star_top(p.item_id))) t;
  return jsonb_build_object('rows', v_rows, 'total', v_total);
end $function$;
