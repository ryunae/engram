CREATE OR REPLACE FUNCTION core.resolve_area(p_name text)
 RETURNS jsonb
 LANGUAGE sql
 STABLE
AS $function$
  -- 보관한 영역은 이름으로 풀지 않고 후보에도 넣지 않는다(화면 목록과 같다). 프로젝트 이름 풀기는 상태를 보지 않는다
  select coalesce(
    (select jsonb_build_object('id', a.item_id) from core.aliases a join core.items i on i.id = a.item_id and i.subkind = 'area'
                                    and not core.area_shelved(i.id, i.type)
      where core.norm_name(a.alias) = core.norm_name(p_name)),
    jsonb_build_object('candidates', coalesce((
      select jsonb_agg(jsonb_build_object('id', c.id, 'name', c.title, 'subkind', c.subkind) order by c.d, c.id) from (
        select i.id, i.title, i.subkind, min(abs(length(core.norm_name(a.alias)) - length(core.norm_name(p_name)))) as d
          from core.aliases a join core.items i on i.id = a.item_id and i.subkind = 'area'
                                and not core.area_shelved(i.id, i.type)
         where core.norm_name(p_name) <> ''
           and (position(core.norm_name(p_name) in core.norm_name(a.alias)) > 0
                or position(core.norm_name(a.alias) in core.norm_name(p_name)) > 0)
         group by i.id order by d, i.id limit 3) c), '[]')))
$function$;
