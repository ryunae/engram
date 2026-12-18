CREATE OR REPLACE FUNCTION core.brief(p_hide text[])
 RETURNS jsonb
 LANGUAGE sql
 STABLE
AS $function$
  -- 봇이 붙자마자 읽는 한 장(GET /brief)의 자료 칸. 이름표·범위는 API 가 토큰에서 붙인다.
  -- areas: 보관 안 한 영역 전부 「큰 › 작은」. rules: 설정 brief_rules 가 가리키는 노트(없거나 휴지통이면 null).
  -- decisions: 결정 장부(작업일지 + 태그 결정기록)의 최근 10개, 제목·날짜·번호만.
  -- 가릴 태그(p_hide, 바깥 문)가 있으면 core.area_hidden 으로 가린 영역, 거기 붙은 규칙·결정, 가릴 태그가 붙은 글을 뺀다.
  with areas as (
    select a.id, coalesce(b.title || ' › ', '') || a.title as name
      from core.items a
      left join core.links l on l.from_id = a.id and l.kind = 'parent'
      left join core.items b on b.id = l.to_id and b.subkind = 'area'
     where a.subkind = 'area' and not core.area_shelved(a.id, a.type) and not core.area_hidden(a.id, p_hide)),
  decisions as (
    select i.id, i.title, (i.occurred_at at time zone core.tz())::date as day
      from core.items i
     where i.kind = 'log' and '결정기록' = any (i.tags) and not core.area_hidden(i.id, p_hide)
     order by i.occurred_at desc, i.id desc limit 10)
  select jsonb_build_object(
    'today', (now() at time zone core.tz())::date,
    'areas', (select coalesce(jsonb_agg(jsonb_build_object('id', id, 'name', name) order by name, id), '[]') from areas),
    'rules', (select jsonb_build_object('id', i.id, 'title', i.title, 'body', i.body)
                from core.items i
               where i.id = (select (value #>> '{}')::bigint from core.prefs where name = 'brief_rules' and jsonb_typeof(value) = 'number')
                 and i.kind = 'note' and not core.area_hidden(i.id, p_hide)
                 -- 휴지통(cancelled)에 든 노트는 없는 것과 같다(find_items 와 같은 판정)
                 and coalesce((select s.changes_slim ->> 'status' from core.item_events s
                                where s.item_id = i.id and s.changes_slim ? 'status'
                                order by s.occurred_at desc, s.version desc limit 1), '') <> 'cancelled'),
    'decisions', (select coalesce(jsonb_agg(jsonb_build_object('id', id, 'title', title, 'day', day) order by day desc, id desc), '[]')
                    from decisions))
$function$;
