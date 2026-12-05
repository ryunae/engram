CREATE OR REPLACE FUNCTION core.day_hidden(p_id bigint, p_tags text[])
 RETURNS boolean
 LANGUAGE sql
 STABLE
AS $function$
  select '봇용' = any (p_tags) or exists (select 1 from core.items i where i.id = p_id and i.type in ('볼트 노트', '원고 글'))
$function$;
