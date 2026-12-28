CREATE OR REPLACE FUNCTION core.board_read_get(p_module text, p_kind text, p_full boolean)
 RETURNS jsonb
 LANGUAGE sql
 STABLE
AS $function$
  -- 론도 작업실에서 마지막으로 읽어 온 작업 목록. 한 번도 묻지 않았으면 모든 칸이 비었다.
  -- 머리: read_at(마지막으로 다 읽은 때), tried_at, done_at, reading(묻는 중, 1분까지), status, error, detail(마지막 실패),
  --   count(목록의 일 수), groups(묶음마다의 수: me 나를 기다림, on 하는 중, done 끝남), lines(「할 일」에 보이는 줄 수).
  -- p_full 이면 답 전체(answer, engram-link BoardRead::data)도 싣는다.
  select jsonb_build_object(
    'read_at', r.read_at, 'tried_at', r.tried_at, 'done_at', r.done_at,
    'reading', coalesce(r.tried_at > coalesce(r.done_at, '-infinity'::timestamptz) and r.tried_at > now() - interval '1 minute', false),
    'status', r.status, 'error', r.error, 'detail', r.detail,
    'count', coalesce(jsonb_array_length(r.answer -> 'jobs'), 0),
    'groups', (select jsonb_build_object(
                 'me', count(*) filter (where j ->> 'group' = 'me'),
                 'on', count(*) filter (where j ->> 'group' = 'on'),
                 'done', count(*) filter (where j ->> 'group' = 'done'))
                 from jsonb_array_elements(coalesce(r.answer -> 'jobs', '[]'::jsonb)) j),
    'lines', (select count(*) from core.link_jobs l where l.module = p_module and l.shown),
    'answer', case when p_full then r.answer end)
    from (select null) z
    left join core.link_reads r on r.module = p_module and r.kind = p_kind
$function$;
