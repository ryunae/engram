CREATE OR REPLACE FUNCTION core.highlights(p_day date, p_limit integer)
 RETURNS jsonb
 LANGUAGE sql
 STABLE
AS $function$
  -- 다시 보기: 살아 있는 노트 본문의 ==강조== 글 몇 개. [{id, title, text}]
  -- 날짜를 씨앗으로 섞어 같은 날에는 같은 것이 나온다. 저장하는 상태는 없다.
  -- 200자를 넘는 강조와 봇용·민감 노트는 뺀다. == 가 든 노트만 먼저 걸러 본문을 훑는다.
  select coalesce(jsonb_agg(jsonb_build_object('id', t.id, 'title', t.title, 'text', t.mark) order by t.k), '[]'::jsonb)
    from (
      select a.id, a.title, m.mark, md5(p_day::text || ':' || a.id::text || ':' || m.ord::text) as k
        from core.state_at('infinity') a
        cross join lateral unnest(core.body_marks(a.body)) with ordinality as m(mark, ord)
       where a.kind = 'note' and a.status = 'active' and a.body like '%==%'
         and not (a.tags && array['봇용', '민감']) and char_length(m.mark) <= 200
       order by k
       limit least(greatest(coalesce(p_limit, 3), 1), 10)
    ) t
$function$;
