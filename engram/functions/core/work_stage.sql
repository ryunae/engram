CREATE OR REPLACE FUNCTION core.work_stage(p_status text, p_pr text, p_assignee text, p_live boolean, p_waiting boolean)
 RETURNS text
 LANGUAGE sql
 IMMUTABLE
AS $function$
  select case
    when p_status in ('done', 'cancelled', 'blocked') then p_status
    when p_live then 'doing'
    when coalesce(p_pr, '') <> '' then 'review'
    when coalesce(p_assignee, '') <> '' then 'expired'
    when p_waiting then 'waiting'
    else 'ready' end
$function$;
