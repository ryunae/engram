CREATE OR REPLACE FUNCTION core.area_pick(p_q text, p_hide text[])
 RETURNS jsonb
 LANGUAGE sql
 STABLE
AS $function$
  -- 읽기의 area= 를 영역 하나로 푼다. 숫자면 그 id, 아니면 별칭(core.resolve_area 와 같은 규칙).
  -- 답은 {id, name(「큰 › 작은」)} 이나 {candidates}. 영역이 아닌 id 는 없는 것이다.
  -- 가릴 태그(p_hide)가 붙은 영역과 큰 영역이 가려진 영역도 없는 것으로 치고 후보에도 넣지 않는다. 보관한 영역도 그렇다.
  with seen as (
    select a.id, a.title, coalesce(b.title || ' › ', '') || a.title as name
      from core.items a
      left join core.links l on l.from_id = a.id and l.kind = 'parent'
      left join core.items b on b.id = l.to_id and b.subkind = 'area'
     where a.subkind = 'area' and not core.area_shelved(a.id, a.type) and not (a.tags && p_hide) and not coalesce(b.tags && p_hide, false)),
  hit as (
    -- 숫자 견주기는 글자로 한다(bigint 로 바꾸면 넘치는 숫자에서 질의가 깨진다)
    select s.id, s.name from seen s
     where s.id::text = p_q
        or s.id in (select x.item_id from core.aliases x where core.norm_name(x.alias) = core.norm_name(p_q))
     limit 1)
  select coalesce(
    (select jsonb_build_object('id', id, 'name', name) from hit),
    jsonb_build_object('candidates', coalesce((
      select jsonb_agg(jsonb_build_object('id', c.id, 'name', c.title, 'subkind', 'area') order by c.d, c.id) from (
        select s.id, s.title, min(abs(length(core.norm_name(x.alias)) - length(core.norm_name(p_q)))) as d
          from core.aliases x join seen s on s.id = x.item_id
         where core.norm_name(p_q) <> ''
           and (position(core.norm_name(p_q) in core.norm_name(x.alias)) > 0
                or position(core.norm_name(x.alias) in core.norm_name(p_q)) > 0)
         group by s.id, s.title order by d, s.id limit 3) c), '[]')))
$function$;
