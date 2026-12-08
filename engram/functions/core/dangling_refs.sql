CREATE OR REPLACE FUNCTION core.dangling_refs(p_limit integer)
 RETURNS jsonb
 LANGUAGE sql
 STABLE
AS $function$
  -- 노트 본문의 [[이름]] 중 살아있는 제목·별칭이 없는 것. [{name, n, items:[{id,title}]}]
  -- 이름은 100개까지(부른 많은 순, 같으면 이름순). 부른 글은 이름마다 20개만 보이고 n 은 전체 수다.
  -- 부르는 쪽은 status 가 active 인 노트만(note_list 와 같음). 할 일·일정 본문과 취소한 노트는 세지 않는다.
  -- 대상은 취소가 아닌 항목의 제목·별칭(노트 말고 할 일·일정도). 취소한 제목만 있으면 없는 이름이다.
  -- 이름 규칙은 body_refs·ref_name·ref_leaf 와 같다. 코드 울타리와 ![[임베드]] 는 body_refs 가 빼 둔다.
  -- 경로([[폴더/이름]])는 통째로 없으면 마지막 조각으로 찾고, 묶을 때는 적은 이름 그대로다.
  -- [[#번호]] 는 그 항목이 없거나 취소면 번호 문자열로 묶는다. 같은 이름이 둘 이상이거나 자기 제목, 관련 연결은
  -- ref_target 이 비어도 여기선 빼지 않는다. 가리킬 이름이 살아 있기 때문이다.
  with lim as (
    select least(greatest(coalesce(p_limit, 100), 1), 100) as n
  ),
  live as materialized (
    select id, kind, title, body, status from core.state_at('infinity')
  ),
  callers as (
    select id, title, body from live where kind = 'note' and status = 'active'
  ),
  refs as (
    select c.id, c.title,
           case when btrim(r.ref) ~ '^#[0-9]{1,18}$' then btrim(r.ref) else core.ref_name(r.ref) end as name
      from callers c
      cross join lateral unnest(core.body_refs(c.body)) as r(ref)
  ),
  named as (
    select distinct id, title, name from refs where name is not null and btrim(name) <> ''
  ),
  live_names as (
    select title as name from live where status is distinct from 'cancelled' and title <> ''
    union
    select a.alias from core.aliases a
      join live i on i.id = a.item_id
     where i.status is distinct from 'cancelled' and a.alias <> ''
  ),
  dangling as (
    select n.*
      from named n
     where case
       when n.name ~ '^#[0-9]{1,18}$' then
         case when substr(n.name, 2)::numeric > 9223372036854775807 then true
              else not exists (select 1 from live i
                                where i.id = substr(n.name, 2)::bigint
                                  and i.status is distinct from 'cancelled') end
       else not exists (select 1 from live_names l where l.name = n.name)
        and not exists (select 1 from live_names l
                         where core.ref_leaf(n.name) is not null and l.name = core.ref_leaf(n.name))
     end
  ),
  grouped as (
    select name, count(*)::int as n from dangling group by name
  ),
  top as (
    select name, n from grouped order by n desc, name limit (select n from lim)
  )
  select coalesce(jsonb_agg(jsonb_build_object(
           'name', t.name, 'n', t.n,
           'items', (select coalesce(jsonb_agg(jsonb_build_object('id', d.id, 'title', d.title) order by d.id), '[]'::jsonb)
                       from (select id, title from dangling d where d.name = t.name order by id limit 20) d))
           order by t.n desc, t.name), '[]'::jsonb)
    from top t
$function$;
