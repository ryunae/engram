-- 044: 캔버스의 카드 자리. 029 의 판 자리 줄(core.board_spots)에 카드 열쇠 c<카드 id> 를 구역 열쇠와 함께 담는다.
-- 값은 구역(틀)의 왼쪽 위에서 잰 [x, y] 다. 구역을 옮기면 카드가 같이 간다.
-- 판에서 빠진 카드의 열쇠는 지우지 않는다. 보류한 프로젝트가 돌아오면 카드가 놓았던 자리에 선다.

-- 열쇠 몇 개만 바꾸거나 지운다. 029 의 set_board_spots 는 한 줄을 통째로 바꿔서 탭 둘이 서로의 자리를 지운다.
-- 통째 쓰기는 「자동 정렬」과 그 되돌리기가 쓰니 남긴다.
create function core.patch_board_spots(p_self_host text, p_epoch integer, p_actor text, p_root bigint, p_set jsonb, p_drop jsonb) returns void
language plpgsql as $$
declare
  v_drop text[];
begin
  perform core.gate(p_self_host, p_epoch);
  if not exists (select 1 from core.items where id = p_root and kind = 'project') then
    raise exception 'kb_reject:not_found';
  end if;
  if jsonb_typeof(p_set) <> 'object' or jsonb_typeof(p_drop) <> 'array' then
    raise exception 'kb_reject:invalid_change';
  end if;
  v_drop := array(select jsonb_array_elements_text(p_drop));
  insert into core.board_spots (root, spots, updated_by) values (p_root, p_set - v_drop, p_actor)
  on conflict (root) do update
     set spots = (core.board_spots.spots || p_set) - v_drop, updated_by = excluded.updated_by, updated_at = now();
  delete from core.board_spots where root = p_root and spots = '{}'::jsonb;
  if (select count(*) from core.board_spots b, jsonb_object_keys(b.spots) where b.root = p_root) > 2000 then
    raise exception 'kb_reject:invalid_change';
  end if;
end $$;

-- 028 의 board_view 에 placed 를 더한다. 나머지는 그대로다.
create or replace function core.board_view(p_root bigint) returns jsonb
language plpgsql stable as $$
begin
  if not exists (select 1 from core.items where id = p_root and kind = 'project') then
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
       where c.kind = 'project' and core.stage_of(i.type, c.status) in ('계획중', '진행중')),
    pool as materialized (
      -- project_id 는 판에서 놓일 구역이다. 영역에 이어져 판에 든 일은 판의 주인 구역에 놓이고, lives 가 실제로 사는 프로젝트다.
      select t.id, t.kind, t.title, t.tags, t.status, t.day, t.version, t.occurred_at, t.project_id as lives, a.id as area_link,
             case when t.project_id = p_root or t.project_id in (select id from kids) then t.project_id else p_root end as project_id,
             case when t.kind = 'note' then 1 when t.status in ('todo', 'blocked') then 0 else 2 end as class
        from s t left join core.links a on a.from_id = t.id and a.to_id = p_root and a.kind = 'area'
       where t.kind in ('task', 'note') and t.status is distinct from 'cancelled'
         and (t.project_id = p_root or t.project_id in (select id from kids) or a.id is not null)),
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
       where n <= case when project_id = p_root then (array[60, 30, 12])[class + 1] else (array[8, 4, 2])[class + 1] end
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
        select k.*, coalesce(c.open, 0) as open, coalesce(c.notes, 0) as notes, coalesce(c.done, 0) as done, coalesce(c.more, 0) as more
          from kids k left join counts c on c.project_id = k.id) q),
      'cards', (select coalesce(jsonb_agg(jsonb_build_object('id', k.id, 'kind', k.kind, 'title', k.title, 'tags', k.tags, 'status', k.status,
                                                             'day', k.day, 'version', k.version, 'project_id', k.project_id,
                                                             'lives', k.lives, 'area_link', k.area_link)
                                          order by k.project_id, k.class, k.n), '[]') from shown k),
      'links', (select coalesce(jsonb_agg(jsonb_build_object('id', l.id, 'from', l.from_id, 'to', l.to_id, 'kind', l.kind, 'label', k.label)
                                          order by l.id), '[]')
                  from core.links l join core.link_kinds k on k.name = l.kind
                 where l.kind <> 'parent'
                   and l.from_id in (select id from shown union all select id from kids)
                   and l.to_id in (select id from shown union all select id from kids))));
end $$;
