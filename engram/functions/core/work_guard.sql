CREATE OR REPLACE FUNCTION core.work_guard(p_id bigint, p_actor text, p_session text, p_owner boolean)
 RETURNS void
 LANGUAGE plpgsql
 STABLE
AS $function$
declare v_who text; v_stage text;
begin
  if coalesce(p_owner, false) then return; end if;
  if exists (select 1 from core.claims c where c.item_id = p_id and c.until > now()
              and (c.actor <> p_actor or c.session <> p_session)) then
    raise exception 'kb_reject:claimed';
  end if;
  select t.assignee, t.stage into v_who, v_stage from core.work_tasks(array[p_id]) t;
  if v_who is distinct from p_actor and v_stage not in ('review', 'blocked') then
    raise exception 'kb_reject:not_claimed';
  end if;
end $function$;
