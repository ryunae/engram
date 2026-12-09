CREATE OR REPLACE FUNCTION core.section_refs()
 RETURNS jsonb
 LANGUAGE sql
 STABLE
AS $function$
  -- 노트 본문의 [[이름#절]] 중 이름이 글 하나로 잡히는 것과 그 글의 본문 앞부분. {refs:[{id,title,ref,target}], targets:[{id,title,kind,body}]}
  -- 같은 노트 안 [[#절]](숫자가 아닌 절, [[#12#절]] 도)은 부른 노트 자신이 대상이다(화면 mdhtml wiki_link 와 같다).
  -- 절이 그 글의 제목에 있는지는 화면(mdhtml heading_id)이 가린다. 같은 규칙을 SQL 로 두 번 쓰지 않으려는 것이다.
  -- 본문은 통째로 준다. 절이 어느 쪽에 있든 노트 화면이 그 쪽을 열므로, API 가 /item 과 같은 쪽으로 모두 나눠 화면에 준다.
  -- 부르는 쪽·이름 규칙은 dangling_refs 와 같다(active 노트만, body_refs·ref_name·ref_leaf, 대상은 취소한 글의 제목·별칭도).
  -- 이름이 없는 것은 dangling_refs 가 내고, 둘 이상의 글에 맞는 이름과 [[#번호]] 는 뺀다.
  -- 같은 노트가 같은 원문을 여러 번 불러도 한 줄이다.
  with live as materialized (
    select id, kind, title, body, status from core.state_at('infinity')
  ),
  named as (
    select distinct c.id, c.title, r.ref, core.ref_name(r.ref) as name
      from live c
      cross join lateral unnest(core.body_refs(c.body)) as r(ref)
     where c.kind = 'note' and c.status = 'active' and strpos(r.ref, '#') > 0 and r.ref !~ '^#[0-9]{1,18}$'
  ),
  wanted as (
    select distinct name from named where name <> ''
  ),
  live_names as (
    select title as name, id from live where title <> ''
    union
    select a.alias, a.item_id from core.aliases a
      join live i on i.id = a.item_id
     where a.alias <> ''
  ),
  whole as (
    select w.name, array_agg(distinct l.id) as ids
      from wanted w join live_names l on l.name = w.name
     group by w.name
  ),
  leaf as (
    -- 이름 그대로 없을 때만 경로의 마지막 조각으로
    select w.name, array_agg(distinct l.id) as ids
      from wanted w join live_names l on l.name = core.ref_leaf(w.name)
     where not exists (select 1 from whole h where h.name = w.name)
     group by w.name
  ),
  target as (
    select name, ids[1] as id from (select * from whole union all select * from leaf) x where cardinality(ids) = 1
  ),
  map as (
    -- 이름 → 대상 표 하나로 찾는다. 조인으로 두면 대상 수를 작게 어림해 줄마다 대상을 다 훑는다(대상 3000개에서 2초)
    select coalesce(jsonb_object_agg(name, id), '{}'::jsonb) as m from target
  ),
  pairs as (
    select n.id, n.title, n.ref, (map.m ->> n.name)::bigint as target from named n, map where map.m ? n.name
    union all
    select id, title, ref, id from named where name = ''
  )
  select jsonb_build_object(
    'refs', (select coalesce(jsonb_agg(jsonb_build_object('id', p.id, 'title', p.title, 'ref', p.ref, 'target', p.target)
                                       order by p.ref, p.id), '[]'::jsonb)
               from pairs p),
    'targets', (select coalesce(jsonb_agg(jsonb_build_object('id', l.id, 'title', l.title, 'kind', l.kind, 'body', l.body)
                                          order by l.id), '[]'::jsonb)
                  from live l where l.id in (select target from pairs)))
$function$;
