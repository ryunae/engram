CREATE OR REPLACE FUNCTION ops.drift_days(p_days integer)
 RETURNS jsonb
 LANGUAGE sql
 STABLE
AS $function$
  -- 조용히 낡거나 바뀌는 것(2026-12-18). 30일 넘게 안 고친 살아 있는 지식 노트 수와, 칸 채우기(daily: 로 만든 노트)가
  -- 본문을 바꾼 횟수(fills)·긴 노트 덮어쓰기 거절 수(cuts)를 하루씩(빈 날은 0). 이벤트는 실제로 바뀐 칸만 담으니 changes ? 'body' 가 본문이 바뀐 것이다
  with d as (select (now() at time zone core.tz())::date - g as day from generate_series(0, p_days - 1) g),
       f as (select (e.received_at at time zone core.tz())::date as day, count(*) as n
               from core.item_events e
               join core.items i on i.id = e.item_id
               join core.documents doc on doc.id = i.document_id
              where e.version > 1 and e.changes ? 'body' and i.kind = 'note' and doc.source_key like 'daily:%'
                and e.received_at >= ((now() at time zone core.tz())::date - (p_days - 1))::timestamp at time zone core.tz()
              group by 1),
       -- 긴 노트를 첫 쪽만 읽고 덮으려다 거절된 저장(long_body_cut, D-7701). 거절 장부는 90일만 남는다
       c as (select (r.at at time zone core.tz())::date as day, count(*) as n
               from ops.rejections r
              where r.reason = 'long_body_cut'
                and r.at >= ((now() at time zone core.tz())::date - (p_days - 1))::timestamp at time zone core.tz()
              group by 1)
  select jsonb_build_object(
    'days', p_days,
    'old_knowledge', (select count(*) from core.state_at('infinity') s
                       where s.kind = 'note' and s.status = 'active' and '지식' = any (s.tags)
                         and not core.memory_hidden(s.id)
                         -- 시작 요약 「알아 둘 것」과 같은 범위: 저장소 일이 있는 프로젝트의 지식 노트만(2026-12-18)
                         and s.project_id in (select i.project_id from core.items i
                                               where i.kind = 'task' and i.props ? 'repo' and i.project_id is not null)
                         and (select max(e.occurred_at) from core.item_events e where e.item_id = s.id) < now() - interval '30 days'),
    'rows', (select jsonb_agg(jsonb_build_object('day', to_char(d.day, 'YYYY-MM-DD'), 'fills', coalesce(f.n, 0), 'cuts', coalesce(c.n, 0)) order by d.day desc)
               from d left join f using (day) left join c using (day)));
$function$;
