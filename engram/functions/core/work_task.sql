CREATE OR REPLACE FUNCTION core.work_task(p_id bigint)
 RETURNS boolean
 LANGUAGE sql
 STABLE
AS $function$
  select exists (
    select 1 from core.items i
     where i.id = p_id
       and (i.props ? 'repo' or nullif(btrim(i.props ->> 'for'), '') is not null)
  )
$function$;
