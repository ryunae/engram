-- 나눌 거리(2026-12-26). 별의 아래 별 밖 노트(core.star_own)를 틀과 태그로 묶어 많은 차례로 6개까지 낸다(2개 넘는 묶음만,
-- 확인필요 태그는 뺀다). 묶음마다 by(type, tag), value, count, 새것 제목 셋(titles)과 이름 후보(name, 그 틀·태그 이름)를 싣는다.
-- best 는 첫 묶음이 아래 별 밖 노트의 다섯에 하나 이상일 때 그 묶음이다(화면이 「이렇게 나눌까요」로 먼저 권한다).
-- 이름 후보가 별 이름으로 못 쓰는 글자면(core.star_name_ok) name 은 비운다. 봇과 화면이 같은 거리를 본다.
CREATE OR REPLACE FUNCTION core.star_suggest(p_star bigint)
 RETURNS jsonb
 LANGUAGE plpgsql
 STABLE
AS $function$
declare v_groups jsonb; v_own integer;
begin
  with own as materialized (
    select i.id, i.type, coalesce(i.tags, '{}') as tags, t.title, t.occurred_at
      from core.star_own(p_star) o(id) join core.items i on i.id = o.id join core.state_at('infinity') t on t.id = o.id),
  g as (
    select 'type'::text as by, o.type as value, count(*)::integer as n from own o where o.type is not null group by o.type
    union all
    select 'tag', x.t, count(*)::integer from own o cross join lateral unnest(o.tags) x(t) where x.t <> '확인필요' group by x.t),
  top as (select * from g where n >= 2 order by n desc, by desc, value collate "C" limit 6)
  select (select count(*)::integer from own),
         coalesce(jsonb_agg(jsonb_build_object(
           'by', t.by, 'value', t.value, 'count', t.n,
           'name', case when core.star_name_ok(btrim(t.value)) then btrim(t.value) end,
           'titles', (select coalesce(jsonb_agg(z.title order by z.occurred_at desc, z.id desc), '[]')
                        from (select o.id, o.title, o.occurred_at from own o
                               where (t.by = 'type' and o.type = t.value) or (t.by = 'tag' and t.value = any (o.tags))
                               order by o.occurred_at desc, o.id desc limit 3) z))
           order by t.n desc, t.by desc, t.value collate "C"), '[]')
    into v_own, v_groups from top t;
  return jsonb_build_object('groups', v_groups,
    'best', case when jsonb_array_length(v_groups) > 0 and (v_groups -> 0 ->> 'count')::integer * 5 >= v_own then v_groups -> 0 end);
end $function$;
