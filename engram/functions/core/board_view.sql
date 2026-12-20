CREATE OR REPLACE FUNCTION core.board_view(p_root bigint)
 RETURNS jsonb
 LANGUAGE plpgsql
 STABLE
AS $function$
begin
  -- 서랍은 노트 묶음이라 판이 없다(판에서 만드는 할 일을 서랍이 못 받는다)
  if not exists (select 1 from core.items where id = p_root and kind = 'project'
                                           and subkind <> all (core.who_kinds() || 'drawer'::text)) then
    raise exception 'kb_reject:not_found';
  end if;
  return (
    with s as materialized (
      select a.id, a.kind, a.title, a.tags, a.status, a.day, a.version, a.project_id, a.occurred_at
        from core.state_at('infinity') a
       where a.kind in ('project', 'task', 'note')),
    root as materialized (
      select p.id, p.title as name, i.subkind, core.stage_of(i.type, p.status) as stage, p.day as due
        from s p join core.items i on i.id = p.id where p.id = p_root),
    kids as materialized (
      select c.id, c.title as name, i.subkind, core.stage_of(i.type, c.status) as stage, c.day as due, l.id as parent_link
        from (select distinct on (x.from_id) x.from_id, x.id from core.links x
               where x.to_id = p_root and x.kind in ('parent', 'area') order by x.from_id, x.id) l
        join s c on c.id = l.from_id join core.items i on i.id = c.id
       where c.kind = 'project' and core.stage_of(i.type, c.status) in ('계획중', '진행중')
         and i.subkind is distinct from 'repo' and i.subkind is distinct from 'drawer'),
    grand as materialized (
      -- 손주(하위의 하위)는 줄이 없다. 그 일은 부모 하위 줄의 카드로 들고, lives 가 손주다
      -- 작은 영역에 area 로 이은 프로젝트도 손주다. 작은 영역 둘에 이어도 줄 하나에만 놓는다(연결 id 가 작은 쪽)
      select distinct on (g.id) g.id, g.title as name, l.to_id as kid
        from core.links l join s g on g.id = l.from_id join core.items gi on gi.id = g.id
       where l.kind in ('parent', 'area') and l.to_id in (select id from kids) and g.kind = 'project'
         and g.id not in (select id from kids)
         and core.stage_of(gi.type, g.status) in ('계획중', '진행중') and gi.subkind is distinct from 'repo' and gi.subkind is distinct from 'drawer'
       order by g.id, l.id),
    pool as materialized (
      -- project_id 는 판에서 놓일 구역이다. 영역에 이어져 판에 든 일은 판의 주인 구역에 놓이고, lives 가 실제로 사는 프로젝트다.
      select t.id, t.kind, t.title, t.tags, t.status, t.day, t.version, t.occurred_at, t.project_id as lives, a.id as area_link, a.to_id as area_to,
             case when t.project_id = p_root or t.project_id in (select id from kids) then t.project_id
                  when t.project_id in (select id from grand) then (select g.kid from grand g where g.id = t.project_id)
                  else coalesce(a.to_id, p_root) end as project_id,
             (select g.name from grand g where g.id = t.project_id) as lives_name,
             case when t.kind = 'note' then 1 when t.status in ('todo', 'blocked') then 0 else 2 end as class
        -- 판 주인이나 작은 영역(영역인 줄)에 바로 붙은 일. 둘 다면 연결 id 가 작은 쪽 하나만
        from s t left join lateral (
               select x.id, x.to_id from core.links x
                where x.from_id = t.id and x.kind = 'area'
                  and (x.to_id = p_root or x.to_id in (select id from kids where subkind = 'area'))
                order by x.id limit 1) a on true
       where t.kind in ('task', 'note') and t.status is distinct from 'cancelled'
         and (t.project_id = p_root or t.project_id in (select id from kids) or t.project_id in (select id from grand) or a.id is not null)),
    ranked as materialized (
      select p.*, row_number() over (partition by p.project_id, p.class
                                     order by case when p.class = 0 then p.day end nulls last, p.occurred_at desc, p.id desc) as n
        from pool p),
    placed as materialized (
      select substr(k, 2)::bigint as id from core.board_spots b, jsonb_object_keys(b.spots) k
       where b.root = p_root and k ~ '^c[0-9]{1,18}$'),
    shown as materialized (
      -- 사람이 자리를 준 카드는 상한 밖이어도 판에 나온다. 놓아 둔 카드가 새 카드에 밀려 사라지지 않는다.
      select * from ranked
       where n <= case when project_id = p_root then (array[60, 30, 12])[class + 1] else (array[30, 15, 12])[class + 1] end
          or id in (select id from placed)),
    counts as materialized (
      select r.project_id,
             count(*) filter (where r.class = 0) as open, count(*) filter (where r.class = 1) as notes,
             count(*) filter (where r.class = 2) as done, count(*) - (select count(*) from shown k where k.project_id = r.project_id) as more
        from ranked r group by r.project_id)
    select jsonb_build_object(
      'root', (select to_jsonb(q) from (
        select r.*, coalesce(c.open, 0) as open, coalesce(c.notes, 0) as notes, coalesce(c.done, 0) as done, coalesce(c.more, 0) as more,
               (select jsonb_build_object('id', u.id, 'name', u.title) from core.links l join core.items u on u.id = l.to_id
                 where l.from_id = r.id and l.kind = 'parent') as parent
          from root r left join counts c on c.project_id = r.id) q),
      'children', (select coalesce(jsonb_agg(to_jsonb(q) order by q.name, q.id), '[]') from (
        select k.*, coalesce(c.open, 0) as open, coalesce(c.notes, 0) as notes, coalesce(c.done, 0) as done, coalesce(c.more, 0) as more,
               -- 화이트보드 줄을 펼칠지: 남은 일이 있거나, 14일 안에 그 줄 항목이 생기거나 바뀌었거나, 사람이 놓아 둔 카드가 있다
               (coalesce(c.open, 0) > 0
                or exists (select 1 from pool p where p.project_id = k.id
                             and (p.occurred_at > now() - interval '14 days'
                                  or exists (select 1 from core.item_events e where e.item_id = p.id and e.occurred_at > now() - interval '14 days')))
                or exists (select 1 from pool p where p.project_id = k.id and p.id in (select id from placed))) as active
          from kids k left join counts c on c.project_id = k.id) q),
      'cards', (select coalesce(jsonb_agg(jsonb_build_object('id', k.id, 'kind', k.kind, 'title', k.title, 'tags', k.tags, 'status', k.status,
                                                             'day', k.day, 'version', k.version, 'project_id', k.project_id,
                                                             'lives', k.lives, 'area_link', k.area_link, 'area_to', k.area_to, 'lives_name', k.lives_name,
                                                             'done_at', case when k.status = 'done' then
                                                               (select max(e.occurred_at) from core.item_events e where e.item_id = k.id and e.changes ? 'status') end)
                                          order by k.project_id, k.class, k.n), '[]') from shown k),
      'links', (select coalesce(jsonb_agg(jsonb_build_object('id', l.id, 'from', l.from_id, 'to', l.to_id, 'kind', l.kind, 'label', k.label, 'props', l.props)
                                          order by l.id), '[]')
                  from core.links l join core.link_kinds k on k.name = l.kind
                 where l.kind <> 'parent'
                   and l.from_id in (select id from shown union all select id from kids)
                   and l.to_id in (select id from shown union all select id from kids))));
end $function$;
