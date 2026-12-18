CREATE OR REPLACE FUNCTION core.memory_hidden(p_id bigint)
 RETURNS boolean
 LANGUAGE sql
 STABLE
AS $function$
  -- 다른 봇에게 내지 않을 기억인가(지식 노트만 본다). 확인 안 된 제안(확인필요), 바깥에서 받은 글, 확인된 새 기억이
  -- supersedes 로 가리킨 옛 기억이면 참이다. 가리키는 쪽도 기억(틀 기억)이어야 한다(틀 없는 노트로 가리지 못하게, 작업판 7940).
  -- 확인 안 된 제안이나 휴지통에 든 기억의 supersedes 로는 옛 기억을 가리지 않는다
  -- (봇이 제안 하나로 확인된 기억을 숨기지 못하게). 시작 안내(brief)·「알아 둘 것」(work_start)·낡음 경보(drift_days)·
  -- 찾기(find_items)가 모두 이 판정 하나를 쓴다. 지식 노트가 아니면 늘 거짓이다.
  select exists (
    select 1 from core.items i
     where i.id = p_id and i.kind = 'note' and '지식' = any (i.tags)
       and (i.tags && '{확인필요,바깥에서 받음}'::text[]
            or exists (select 1 from core.links l join core.items n on n.id = l.from_id
                        where l.to_id = i.id and l.kind = 'supersedes'
                          and n.type = '기억' and not (n.tags && '{확인필요,바깥에서 받음}'::text[])
                          and coalesce((select s.changes_slim ->> 'status' from core.item_events s
                                         where s.item_id = n.id and s.changes_slim ? 'status'
                                         order by s.occurred_at desc, s.version desc limit 1), '') <> 'cancelled')))
$function$;
