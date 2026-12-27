CREATE OR REPLACE FUNCTION core.link_read_get(p_module text, p_kind text, p_item bigint)
 RETURNS jsonb
 LANGUAGE sql
 STABLE
AS $function$
  -- 바깥 모듈에서 마지막으로 읽어 온 것. 한 번도 묻지 않았으면 모든 칸이 비었다.
  -- 머리: read_at(마지막으로 다 읽은 때), tried_at, done_at, reading(묻는 중, 1분까지), status, error, detail(마지막 실패),
  --   count(목록의 글 수), held(곁에 둔 새 글이 있는 글 수).
  -- p_item: null 이면 답 전체(answer), 노트 번호면 그 노트에서 보낸 doc(core.link_sends)의 글만 answer.posts 에 둔다.
  --   음수면 머리만(answer 없이).
  select jsonb_build_object(
    'read_at', r.read_at, 'tried_at', r.tried_at, 'done_at', r.done_at,
    'reading', coalesce(r.tried_at > coalesce(r.done_at, '-infinity'::timestamptz) and r.tried_at > now() - interval '1 minute', false),
    'status', r.status, 'error', r.error, 'detail', r.detail,
    'count', coalesce(jsonb_array_length(r.answer -> 'posts'), 0),
    'held', (select count(*) from jsonb_array_elements(coalesce(r.answer -> 'posts', '[]'::jsonb)) p
              where p ->> 'held' = 'true'),
    'answer', case
      when p_item is null then r.answer
      when p_item < 0 or r.answer is null then null
      else r.answer || jsonb_build_object('posts', coalesce(
        (select jsonb_agg(p order by o)
           from jsonb_array_elements(r.answer -> 'posts') with ordinality e(p, o)
          where p ->> 'doc' in (select s.doc from core.link_sends s where s.module = p_module and s.item_id = p_item)),
        '[]'::jsonb))
    end)
    from (select null) z
    left join core.link_reads r on r.module = p_module and r.kind = p_kind
$function$;
