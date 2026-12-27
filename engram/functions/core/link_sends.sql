CREATE OR REPLACE FUNCTION core.link_sends(p_module text, p_item_id bigint, p_open boolean, p_limit integer)
 RETURNS jsonb
 LANGUAGE sql
 STABLE
AS $function$
  -- 보낸 줄 목록, 새것부터. 본문은 빼고 글자 수(chars)만 싣는다. p_item_id 가 있으면 그 노트만,
  -- p_open 이면 끝나지 않은 줄(sending, retry, off, stopped)만. p_limit 은 1~200(없으면 50).
  select coalesce(jsonb_agg(x.j order by x.id desc), '[]'::jsonb)
    from (select s.id,
                 to_jsonb(s) - 'module' - 'body'
                 || jsonb_build_object('chars', length(s.body),
                                       'item_now', (select jsonb_build_object('version', i.version, 'title', i.title)
                                                      from core.items i where i.id = s.item_id)) as j
            from core.link_sends s
           where s.module = p_module
             and (p_item_id is null or s.item_id = p_item_id)
             and (not coalesce(p_open, false) or s.state in ('sending', 'retry', 'off', 'stopped'))
           order by s.id desc
           limit greatest(1, least(coalesce(p_limit, 50), 200))) x
$function$;
