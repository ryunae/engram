CREATE OR REPLACE FUNCTION core.link_send_get(p_module text, p_id bigint)
 RETURNS jsonb
 LANGUAGE sql
 STABLE
AS $function$
  -- 보낸 줄 하나(나간 제목과 본문까지). item_now 는 그 노트의 지금 판과 제목이다(노트를 지웠으면 null).
  -- 없는 줄이면 null.
  select to_jsonb(s) - 'module'
         || jsonb_build_object('item_now', (select jsonb_build_object('version', i.version, 'title', i.title)
                                              from core.items i where i.id = s.item_id))
    from core.link_sends s
   where s.module = p_module and s.id = p_id
$function$;
