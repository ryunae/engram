CREATE OR REPLACE FUNCTION core.link_state(p_module text)
 RETURNS jsonb
 LANGUAGE sql
 STABLE
AS $function$
  -- 보내는 연결(리베레토)의 지금 상태: 스위치(core.module_switch)와 보낸 줄의 상태별 수, 마지막으로 받은 때,
  -- 끝나지 않은 줄의 마지막 실패(error, status, at). 받는 쪽 주소와 토큰이 있는지는 API 가 더한다.
  -- reads: 그 모듈에서 읽어 온 것의 머리(core.link_read_get, 목록 없이), 읽기 종류마다. 읽은 적 없으면 빈 객체.
  select core.module_switch(p_module) || jsonb_build_object(
    'counts', (select jsonb_build_object(
                 'sending', count(*) filter (where s.state = 'sending'),
                 'retry', count(*) filter (where s.state = 'retry'),
                 'off', count(*) filter (where s.state = 'off'),
                 'stopped', count(*) filter (where s.state = 'stopped'),
                 'done', count(*) filter (where s.state = 'done'),
                 'cancelled', count(*) filter (where s.state = 'cancelled'))
                 from core.link_sends s where s.module = p_module),
    'last_done', (select max(s.done_at) from core.link_sends s where s.module = p_module and s.state = 'done'),
    'last_error', (select jsonb_build_object('error', s.error, 'status', s.status, 'at', s.tried_at)
                     from core.link_sends s
                    where s.module = p_module and s.error is not null and s.state in ('retry', 'off', 'stopped')
                    order by s.tried_at desc nulls last, s.id desc limit 1),
    'reads', (select coalesce(jsonb_object_agg(r.kind, core.link_read_get(p_module, r.kind, -1) order by r.kind), '{}'::jsonb)
                from core.link_reads r where r.module = p_module))
$function$;
