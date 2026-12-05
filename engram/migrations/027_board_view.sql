-- 027: 카드 판을 프로젝트 하나를 크게 보는 판으로 바꾼다
-- 구역 안 카드는 언제나 자동 정렬이라 자리를 저장하지 않는다. 그래서 026 의 자리 표를 지운다(자리 말고는 담긴 것이 없다)
drop function core.canvas_remove(text, integer, text, bigint, bigint);
drop function core.canvas_place(text, integer, text, bigint, jsonb);
drop function core.canvas_view(bigint);
drop function core.canvas_of(bigint);
drop table core.canvas_cards;
drop table core.canvases;

-- 판의 주인과 그 아래 묶인 프로젝트. 완료·보류·보관 프로젝트는 손대지 않아도 저절로 빠지고 다시 진행하면 돌아온다
-- 카드는 구역마다 남은 일, 노트, 끝낸 일 순서로 상한까지만 준다. 나머지는 more 수로만 알린다
create function core.board_view(p_root bigint) returns jsonb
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
        from core.links l join s c on c.id = l.from_id join core.items i on i.id = c.id
       where l.kind = 'parent' and l.to_id = p_root and core.stage_of(i.type, c.status) in ('계획중', '진행중')),
    pool as materialized (
      select t.*, case when t.kind = 'note' then 1 when t.status in ('todo', 'blocked') then 0 else 2 end as class
        from s t
       where t.kind in ('task', 'note') and t.status is distinct from 'cancelled'
         and (t.project_id = p_root or t.project_id in (select id from kids))),
    ranked as materialized (
      select p.*, row_number() over (partition by p.project_id, p.class
                                     order by case when p.class = 0 then p.day end nulls last, p.occurred_at desc, p.id desc) as n
        from pool p),
    shown as materialized (
      select * from ranked
       where n <= case when project_id = p_root then (array[60, 30, 12])[class + 1] else (array[8, 4, 2])[class + 1] end),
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
                                                             'day', k.day, 'version', k.version, 'project_id', k.project_id)
                                          order by k.project_id, k.class, k.n), '[]') from shown k),
      'links', (select coalesce(jsonb_agg(jsonb_build_object('id', l.id, 'from', l.from_id, 'to', l.to_id, 'kind', l.kind, 'label', k.label)
                                          order by l.id), '[]')
                  from core.links l join core.link_kinds k on k.name = l.kind
                 where l.kind <> 'parent'
                   and l.from_id in (select id from shown union all select id from kids)
                   and l.to_id in (select id from shown union all select id from kids))));
end $$;

-- 프로젝트를 다른 프로젝트 아래로 묶는다. 이미 묶인 곳이 있으면 풀고 묶는다. 고리가 생기면 통째로 거절되어 앞의 묶음이 그대로다
create function core.move_under(p_self_host text, p_epoch integer, p_actor text, p_child bigint, p_parent bigint) returns bigint
language plpgsql as $$
declare v_old core.links;
begin
  perform core.gate(p_self_host, p_epoch);
  select * into v_old from core.links where from_id = p_child and kind = 'parent';
  if found then
    if v_old.to_id = p_parent then return v_old.id; end if;
    perform core.remove_link(p_self_host, p_epoch, p_actor, v_old.id, null);
  end if;
  return core.add_link(p_self_host, p_epoch, p_actor, p_child, p_parent, 'parent', '{}', null);
end $$;
