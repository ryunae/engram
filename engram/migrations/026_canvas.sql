-- 026: 카드 판. 항목을 판 위 자리에 놓는다. 카드의 글은 항목 그대로이고 판은 자리만 갖는다
-- 자리 바꾸기는 바뀐 기록에 남기지 않는다(끌 때마다 쌓이면 기록이 묻힌다). 프로젝트 이동과 연결은 지금처럼 남는다
create table core.canvases (
  id         bigint generated always as identity primary key,
  name       text not null check (btrim(name) <> ''),
  created_by text not null check (created_by <> ''),
  created_at timestamptz not null default now()
);
insert into core.canvases (name, created_by) values ('전체 판', 'system');

-- hidden: 프로젝트와 카드는 저절로 깔리므로, 「판에서 빼기」는 행을 지우지 않고 뺐다고 적어야 다시 안 나온다
create table core.canvas_cards (
  canvas_id  bigint not null references core.canvases (id),
  item_id    bigint not null references core.items (id) on delete cascade,  -- 항목을 지우면(purge) 자리도 사라진다
  x          integer,
  y          integer,
  w          integer,
  h          integer,
  hidden     boolean not null default false,
  updated_by text not null check (updated_by <> ''),
  updated_at timestamptz not null default now(),
  primary key (canvas_id, item_id),
  check (hidden or (x is not null and y is not null)),
  check ((w is null) = (h is null)),
  check (w is null or (w > 0 and h > 0))
);
create index canvas_cards_item on core.canvas_cards (item_id);

create function core.canvas_of(p_canvas bigint) returns bigint
language plpgsql stable as $$
declare v_id bigint;
begin
  select id into v_id from core.canvases where id = coalesce(p_canvas, (select min(id) from core.canvases));
  if not found then raise exception 'kb_reject:not_found'; end if;
  return v_id;
end $$;

-- 구역: 손으로 놓은 프로젝트, 그리고 안 뺀 진행 중·계획 중 프로젝트
-- 카드: 손으로 놓은 것 먼저, 그다음 남은 할 일, 최근 노트, 끝낸 일 순서로 구역마다 12장
create function core.canvas_view(p_canvas bigint) returns jsonb
language plpgsql stable as $$
declare v_id bigint := core.canvas_of(p_canvas);
begin
  return (
    with s as materialized (
      select a.id, a.kind, a.title, a.tags, a.status, a.day, a.version, a.project, a.project_id, a.occurred_at
        from core.state_at('infinity') a
       where a.kind in ('project', 'task', 'note', 'event')),
    r as materialized (select * from core.canvas_cards where canvas_id = v_id),
    sec as materialized (
      select p.id, p.title as name, i.subkind, core.stage_of(i.type, p.status) as stage, p.day as due, r.x, r.y, r.w, r.h
        from s p join core.items i on i.id = p.id left join r on r.item_id = p.id
       where p.kind = 'project'
         and case when r.item_id is null then i.subkind = 'project' and core.stage_of(i.type, p.status) in ('계획중', '진행중')
                  else not r.hidden end),
    pool as materialized (
      select t.*, r.x, r.y, r.item_id is not null and not r.hidden as placed,
             case when t.kind = 'task' and t.status in ('todo', 'blocked') then 0 when t.kind = 'note' then 1 when t.kind = 'task' then 2 else 3 end as class
        from s t left join r on r.item_id = t.id
       where t.kind <> 'project' and t.status is distinct from 'cancelled' and r.hidden is not true
         and (t.project_id in (select id from sec) or r.item_id is not null)),
    ranked as materialized (
      select p.*, row_number() over (partition by p.project_id
                                     order by p.placed desc, p.class, case when p.class = 0 then p.day end nulls last,
                                              p.occurred_at desc, p.id desc) as n
        from pool p
       where p.placed or p.kind in ('task', 'note')),
    shown as materialized (select * from ranked where placed or n <= 12)
    select jsonb_build_object(
      'id', v_id,
      'name', (select name from core.canvases where id = v_id),
      'sections', (select coalesce(jsonb_agg(to_jsonb(q) order by q.name, q.id), '[]') from (
        select c.*, c.x is not null as placed,
               (select count(*) from ranked k where k.project_id = c.id and k.class = 0) as open,
               (select count(*) from ranked k where k.project_id = c.id and k.class = 1) as notes,
               (select count(*) from ranked k where k.project_id = c.id and k.class = 2) as done,
               (select count(*) from ranked k where k.project_id = c.id)
                 - (select count(*) from shown k where k.project_id = c.id) as more
          from sec c) q),
      'cards', (select coalesce(jsonb_agg(to_jsonb(q) - 'n' order by q.project_id nulls last, q.n), '[]') from (
        select k.id, k.kind, k.title, k.tags, k.status, k.day, k.version, k.project, k.project_id, k.x, k.y, k.placed, k.n
          from shown k) q),
      'links', (select coalesce(jsonb_agg(jsonb_build_object('id', l.id, 'from', l.from_id, 'to', l.to_id, 'kind', l.kind, 'label', k.label)
                                          order by l.id), '[]')
                  from core.links l join core.link_kinds k on k.name = l.kind
                 where l.from_id in (select id from shown union all select id from sec)
                   and l.to_id in (select id from shown union all select id from sec))));
end $$;

-- 한 번에 받는다. 구역을 옮기면 안의 카드도 함께 바뀌므로 묶음이 통째로 저장되거나 통째로 실패해야 한다
create function core.canvas_place(p_self_host text, p_epoch integer, p_actor text, p_canvas bigint, p_cards jsonb) returns integer
language plpgsql as $$
declare v_id bigint; c jsonb; v_kind text; v_w integer; v_h integer;
begin
  perform core.gate(p_self_host, p_epoch);
  v_id := core.canvas_of(p_canvas);
  for c in select * from jsonb_array_elements(p_cards) loop
    select kind into v_kind from core.items where id = (c ->> 'id')::bigint;
    if not found then raise exception 'kb_reject:not_found'; end if;
    v_w := (c ->> 'w')::integer;
    v_h := (c ->> 'h')::integer;
    if (v_w is null) <> (v_h is null) or (v_w is not null and v_kind <> 'project') then
      raise exception 'kb_reject:invalid_canvas';
    end if;
    insert into core.canvas_cards (canvas_id, item_id, x, y, w, h, updated_by)
    values (v_id, (c ->> 'id')::bigint, (c ->> 'x')::integer, (c ->> 'y')::integer, v_w, v_h, p_actor)
    on conflict (canvas_id, item_id) do update
      set x = excluded.x, y = excluded.y, w = coalesce(excluded.w, core.canvas_cards.w), h = coalesce(excluded.h, core.canvas_cards.h),
          hidden = false, updated_by = excluded.updated_by, updated_at = now();
  end loop;
  return jsonb_array_length(p_cards);
end $$;

-- 판에서만 뺀다. 항목은 그대로다. 구역을 빼면 그 프로젝트 카드의 자리도 지워서 구역 없이 떠 있지 않게 한다
create function core.canvas_remove(p_self_host text, p_epoch integer, p_actor text, p_canvas bigint, p_item bigint) returns void
language plpgsql as $$
declare v_id bigint; v_kind text;
begin
  perform core.gate(p_self_host, p_epoch);
  v_id := core.canvas_of(p_canvas);
  select kind into v_kind from core.items where id = p_item;
  if not found then raise exception 'kb_reject:not_found'; end if;
  insert into core.canvas_cards (canvas_id, item_id, hidden, updated_by) values (v_id, p_item, true, p_actor)
  on conflict (canvas_id, item_id) do update set hidden = true, updated_by = excluded.updated_by, updated_at = now();
  if v_kind = 'project' then
    delete from core.canvas_cards c using core.items i where c.canvas_id = v_id and c.item_id = i.id and i.project_id = p_item;
  end if;
end $$;
