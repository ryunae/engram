CREATE OR REPLACE FUNCTION core.recent_list()
 RETURNS jsonb
 LANGUAGE sql
 STABLE
AS $function$
  -- 최근 연 항목을 새것부터 [{id, kind, title}] (core.recent_push 가 쌓은 번호). 지워졌거나 취소한(휴지통) 항목은 뺀다.
  select coalesce(jsonb_agg(jsonb_build_object('id', a.id, 'kind', a.kind, 'title', a.title) order by r.o), '[]')
    from core.prefs p
   cross join lateral jsonb_array_elements(case when jsonb_typeof(p.value) = 'array' then p.value else '[]' end) with ordinality r(v, o)
    join core.state_at('infinity') a on a.id = (r.v #>> '{}')::bigint
   where p.name = 'recent' and a.status is distinct from 'cancelled'
$function$;
