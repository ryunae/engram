CREATE OR REPLACE FUNCTION core.link_send_same(p_module text, p_item_id bigint, p_title text, p_body text)
 RETURNS boolean
 LANGUAGE sql
 STABLE
AS $function$
  -- 나갈 글(p_title, p_body)이 그 노트에서 마지막으로 받은 글(done)과 제목, 본문이 똑같은가. 똑같으면 다시 보내지 않는다
  -- (core.link_send_new 의 already_sent, API 확인 화면의 막는 까닭). 받은 적이 없으면 false.
  -- 리베레토 글 목록(core.link_reads 의 posts.read.v1)에서 그 doc 의 마지막 rev 이상을 버렸으면(dropped) 같은 글도 다시 간다
  -- (리베레토는 더 큰 rev 를 받으면 버린 초안을 되살린다).
  select coalesce((
    select s.title = p_title and s.body = p_body
           and not exists (select 1
                             from core.link_reads r, jsonb_array_elements(coalesce(r.answer -> 'posts', '[]'::jsonb)) p
                            where r.module = p_module and r.kind = 'posts.read.v1'
                              and p ->> 'doc' = s.doc and p ->> 'state' = 'dropped'
                              and coalesce((p ->> 'rev')::bigint, 0) >= s.rev)
      from core.link_sends s
     where s.module = p_module and s.item_id = p_item_id and s.state = 'done'
     order by s.id desc
     limit 1), false)
$function$;
