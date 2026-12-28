CREATE OR REPLACE FUNCTION core.link_resends(p_module text, p_item_id bigint, p_limit integer)
 RETURNS jsonb
 LANGUAGE sql
 STABLE
AS $function$
  -- 받은 뒤에 고친(판이 커진) 노트. 노트마다 마지막으로 받은 줄(done) 하나이고, 끝나지 않은 보내기가 있거나 휴지통에 든 노트는
  -- 빠진다. 판은 태그만 바꿔도 커지니, 나갈 글이 정말 달라졌는지는 API 가 지금 노트로 나갈 글을 만들어 지난번 글의 지문(print,
  -- 제목 줄바꿈 본문의 sha256)과 견준다.
  -- p_item_id 가 없으면 「이번에는 안 보냄」으로 넘긴 판(skip_version)보다 새 노트만, 마지막으로 고친 때가 새것부터 p_limit(1~200,
  -- 없으면 50)개. p_item_id 가 있으면 그 노트만이고 넘긴 노트도 싣는다(skipped).
  select coalesce(jsonb_agg(x.j order by x.edited_at desc nulls last, x.send desc), '[]'::jsonb)
    from (select s.id as send, e.received_at as edited_at,
                 jsonb_build_object(
                   'send', s.id, 'item_id', i.id, 'version', i.version, 'title', i.title, 'edited_at', e.received_at,
                   'sent_version', s.item_version, 'skip_version', s.skip_version,
                   'skipped', coalesce(i.version <= s.skip_version, false),
                   'doc', s.doc, 'rev', s.rev, 'answer', s.answer, 'url', s.url, 'done_at', s.done_at,
                   'print', encode(sha256(convert_to(s.title || E'\n' || s.body, 'UTF8')), 'hex')) as j
            from (select distinct on (d.item_id) d.*
                    from core.link_sends d
                   where d.module = p_module and d.state = 'done' and d.item_id is not null
                     and (p_item_id is null or d.item_id = p_item_id)
                   order by d.item_id, d.id desc) s
            join core.items i on i.id = s.item_id and i.kind = 'note'
            left join core.item_events e on e.item_id = i.id and e.version = i.version
           where i.version > s.item_version
             and (p_item_id is not null or i.version > coalesce(s.skip_version, 0))
             and not exists (select 1 from core.link_sends o
                              where o.module = p_module and o.item_id = i.id and o.state in ('sending', 'retry', 'off', 'stopped'))
             and (select ev.changes_slim ->> 'status' from core.item_events ev
                   where ev.item_id = i.id and ev.changes_slim ? 'status'
                   order by ev.occurred_at desc, ev.version desc limit 1) is distinct from 'cancelled'
           order by e.received_at desc nulls last, s.id desc
           limit greatest(1, least(coalesce(p_limit, 50), 200))) x
$function$;
