CREATE OR REPLACE FUNCTION core.area_shelved(p_id bigint, p_type text)
 RETURNS boolean
 LANGUAGE sql
 STABLE
AS $function$
  -- 영역의 지금 상태가 단계 「보관」인가. 상태는 마지막 상태 이벤트다(core.state_at 과 같은 순서)
  select coalesce(core.stage_of(p_type, (
    select e.changes_slim ->> 'status' from core.item_events e
     where e.item_id = p_id and e.changes_slim ? 'status'
     order by e.occurred_at desc, e.version desc limit 1)) = '보관', false)
$function$;
