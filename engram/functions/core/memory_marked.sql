CREATE OR REPLACE FUNCTION core.memory_marked(p_tag text, p_hide text[])
 RETURNS jsonb
 LANGUAGE sql
 STABLE
AS $function$
  -- 론도 토큰(범위 rondo)의 기억 목록(GET /memories). 시작 안내가 싣는 것과 같은 확인된 기억(틀 기억 + 지식,
  -- core.memory_hidden 이 아니고 그만두지 않은 것) 가운데 태그 p_tag 가 붙은 것만, 번호·제목·태그만 준다.
  -- 가릴 태그(p_hide)가 붙었거나 가린 영역(core.area_hidden)의 기억은 뺀다. 프로젝트 전용도 모두 든다(어디에 실을지는 시작 안내가 정한다).
  -- 본문·틀 칸·남긴 쪽·영역은 주지 않는다. 주인 화면의 목록(core.memory_list)과 달리 확인 안 된 제안은 안 든다.
  with picked as (
    select i.id, i.title, i.tags
      from core.items i
     where i.kind = 'note' and i.type = '기억' and '지식' = any (i.tags) and p_tag = any (i.tags)
       and coalesce((select s.changes_slim ->> 'status' from core.item_events s
                      where s.item_id = i.id and s.changes_slim ? 'status'
                      order by s.occurred_at desc, s.version desc limit 1), '') <> 'cancelled'
       and not core.memory_hidden(i.id)
       and not core.area_hidden(i.id, p_hide))
  select jsonb_build_object(
    'total', (select count(*) from picked),
    'items', (select coalesce(jsonb_agg(jsonb_build_object('id', p.id, 'title', p.title, 'tags', p.tags) order by p.id desc), '[]')
                from picked p))
$function$;
