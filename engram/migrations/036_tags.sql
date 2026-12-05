-- 노트 목록은 태그를 여럿 받는다. 고른 태그를 모두 가진 노트만 내고, 태그 수는 그 노트들 기준이다.

drop function core.note_list(text, text, integer);

create function core.note_list(p_tags text[], p_q text, p_limit integer) returns jsonb
language plpgsql as $$
declare
  cleaned text := nullif(btrim(regexp_replace(coalesce(p_q, ''), '[?"]', '', 'g')), '');
  n integer := least(greatest(coalesce(p_limit, 50), 1), 200);
  hits jsonb;
begin
  perform set_config('TimeZone', core.tz(), true);
  if cleaned is not null then
    execute $sql$
      select coalesce(jsonb_object_agg(i.id, pgroonga_score(i.tableoid, i.ctid)), '{}')
        from core.items i
       where i.kind = 'note' and (i.title &@~ $1 or i.body &@~ $1)
    $sql$ into hits using pgroonga_query_escape(cleaned);
  end if;
  return (
    with active as materialized (
      select a.id, a.title, a.tags, a.day, a.occurred_at, a.created_by, a.project,
             a.tags && array['봇용', '업무', '회고'] or exists (select 1 from core.items i join core.documents d on d.id = i.document_id
                                                        where i.id = a.id and d.source_key like 'daily:%') as hidden
        from core.state_at('infinity') a
       where a.kind = 'note' and a.status = 'active'),
    picked as (
      select a.*, (hits ->> a.id::text)::double precision as score
        from active a
       where (case when cardinality(p_tags) = 0 then not a.hidden else a.tags @> p_tags end)
         and (hits is null or hits ? a.id::text)),
    per_day as (
      select t.tag, a.day, count(*) as c from active a, unnest(a.tags) t(tag) 
       where t.tag = any (array['봇용', '업무', '회고'])
          or case when cardinality(p_tags) = 0 then not a.hidden else a.tags @> p_tags end
       group by t.tag, a.day),
    per_tag as (
      select tag, sum(c)::integer as n, max(day) as last_day, (array_agg(c order by day desc nulls last))[1] as last_day_n
        from per_day group by tag)
    select jsonb_build_object(
      'total', (select count(*) from picked),
      'tags', (select coalesce(jsonb_agg(to_jsonb(t) order by t.n desc, t.tag), '[]') from per_tag t),
      'items', (select coalesce(jsonb_agg(to_jsonb(x) - 'score' || jsonb_build_object('body', i.body, 'said_by', d.said_by)
                                          order by x.score desc nulls last, x.occurred_at desc, x.id desc), '[]')
                  from (select * from picked order by score desc nulls last, occurred_at desc, id desc limit n) x
                  join core.items i on i.id = x.id left join core.documents d on d.id = i.document_id)));
end $$;

-- 태그 관리. 항목 태그는 core.update_item 으로만 바꿔서 변경 기록이 남는다. 작업 한 번은 tag_ops 한 줄이고 되돌릴 수 있다.
create table core.tag_ops (
  id bigserial primary key,
  op text not null check (op in ('rename', 'merge', 'delete', 'add')),
  actor text not null,
  tags text[] not null,
  target text,
  scope text[] not null default '{}',
  q text,
  created_at timestamptz not null default now(),
  undone_at timestamptz
);

create table core.tag_op_items (
  op_id bigint not null references core.tag_ops (id) on delete cascade,
  item_id bigint not null,
  before text[] not null,
  after text[] not null,
  primary key (op_id, item_id)
);

-- 합친 옛 이름. 쓰기가 옛 이름을 보내면 새 이름으로 바꾼다.
create table core.tag_aliases (
  alias text primary key,
  tag text not null,
  op_id bigint not null references core.tag_ops (id) on delete cascade
);

-- 화면과 숨김 규칙이 이 이름에 묶여 있다.
create function core.protected_tags() returns text[]
language sql immutable as $$
  select array['메모', '회고', '지식', '작업일지', '확인필요', '봇용', '업무', '민감', '인박스']
$$;

create function core.tag_check(p_op text, p_tags text[], p_target text, p_scope text[], p_q text) returns void
language plpgsql immutable as $$
begin
  if p_op = 'add' then
    if cardinality(p_scope) = 0 and p_q is null then
      raise exception 'kb_reject:tag_no_scope';
    end if;
    if p_target is null then
      raise exception 'kb_reject:invalid_change';
    end if;
    return;
  end if;
  if cardinality(p_tags) = 0 or (p_op <> 'delete' and p_target is null) then
    raise exception 'kb_reject:invalid_change';
  end if;
  if p_tags && core.protected_tags() then
    raise exception 'kb_reject:tag_protected';
  end if;
  if p_op <> 'delete' and p_target = any (p_tags) then
    raise exception 'kb_reject:tag_same';
  end if;
end $$;

-- 작업이 건드릴 항목. 추가는 고른 태그를 모두 가졌고 검색에 맞으며 아직 그 태그가 없는 항목이다.
create function core.tag_scope(p_op text, p_tags text[], p_target text, p_scope text[], p_q text)
returns table (id bigint, kind text, title text, tags text[], version integer)
language plpgsql stable as $$
declare
  term text := nullif(btrim(regexp_replace(coalesce(p_q, ''), '[?"]', '', 'g')), '');
begin
  if p_op = 'add' then
    return query execute $sql$
      select i.id, i.kind, i.title, i.tags, i.version from core.items i
       where i.tags @> $1 and not i.tags @> array[$2]
         and ($3 is null or i.title &@~ pgroonga_query_escape($3) or i.body &@~ pgroonga_query_escape($3))
       order by i.id
    $sql$ using p_scope, p_target, term;
  else
    return query select i.id, i.kind, i.title, i.tags, i.version from core.items i where i.tags && p_tags order by i.id;
  end if;
end $$;

create function core.tag_after(p_op text, p_tags text[], p_target text, p_before text[]) returns text[]
language sql immutable as $$
  select coalesce(array_agg(y.t order by y.n), '{}')
    from (select x.t, min(x.n) as n
            from (select case when p_op in ('rename', 'merge') and u.t = any (p_tags) then p_target else u.t end as t, u.n
                    from unnest(p_before) with ordinality u(t, n)
                   where not (p_op = 'delete' and u.t = any (p_tags))
                  union all
                  select p_target, 1000000 where p_op = 'add') x
           group by x.t) y
$$;

create function core.tag_preview(p_op text, p_tags text[], p_target text, p_scope text[], p_q text) returns jsonb
language plpgsql stable as $$
begin
  perform core.tag_check(p_op, p_tags, p_target, p_scope, p_q);
  return (
    with s as materialized (select * from core.tag_scope(p_op, p_tags, p_target, p_scope, p_q))
    select jsonb_build_object('applied', false, 'count', (select count(*) from s),
      'kinds', (select coalesce(jsonb_object_agg(k.kind, k.n), '{}') from (select s.kind, count(*) as n from s group by s.kind) k),
      'samples', (select coalesce(jsonb_agg(p.title), '[]') from (select s.title from s order by s.id limit 5) p)));
end $$;

create function core.tag_apply(p_self_host text, p_epoch integer, p_actor text, p_op text, p_tags text[], p_target text,
                               p_scope text[], p_q text) returns jsonb
language plpgsql as $$
declare
  op_id bigint;
  n integer := 0;
  r record;
  next_tags text[];
begin
  perform kb.assert_writable(p_self_host, p_epoch);
  perform core.tag_check(p_op, p_tags, p_target, p_scope, p_q);
  insert into core.tag_ops (op, actor, tags, target, scope, q) values (p_op, p_actor, p_tags, p_target, p_scope, p_q) returning id into op_id;
  for r in select * from core.tag_scope(p_op, p_tags, p_target, p_scope, p_q) loop
    next_tags := core.tag_after(p_op, p_tags, p_target, r.tags);
    perform core.update_item(p_self_host, p_epoch, p_actor, r.id, r.version, jsonb_build_object('tags', to_jsonb(next_tags)), null, null, null);
    insert into core.tag_op_items (op_id, item_id, before, after) values (op_id, r.id, r.tags, next_tags);
    n := n + 1;
  end loop;
  if p_op in ('rename', 'merge') then
    delete from core.tag_aliases a where a.alias = p_target;
    update core.tag_aliases a set tag = p_target where a.tag = any (p_tags);
    insert into core.tag_aliases (alias, tag, op_id) select t, p_target, op_id from unnest(p_tags) t
      on conflict (alias) do update set tag = excluded.tag, op_id = excluded.op_id;
  end if;
  return jsonb_build_object('applied', true, 'op_id', op_id, 'count', n);
end $$;

create function core.tag_undo(p_self_host text, p_epoch integer, p_actor text, p_op_id bigint) returns jsonb
language plpgsql as $$
declare
  o core.tag_ops%rowtype;
  n integer := 0;
  r record;
  next_tags text[];
begin
  perform kb.assert_writable(p_self_host, p_epoch);
  select * into o from core.tag_ops t where t.id = p_op_id for update;
  if not found then
    raise exception 'kb_reject:not_found';
  end if;
  if o.undone_at is not null then
    raise exception 'kb_reject:tag_undone';
  end if;
  for r in select x.item_id, x.before, x.after, i.tags as now_tags, i.version
             from core.tag_op_items x join core.items i on i.id = x.item_id where x.op_id = p_op_id order by x.item_id loop
    -- 그 뒤에 사람이 고친 태그는 지키고 이 작업이 바꾼 만큼만 돌린다
    next_tags := array(select t from unnest(r.now_tags) with ordinality u(t, k)
                        where not (t = any (r.after) and not t = any (r.before)) order by k)
                 || array(select t from unnest(r.before) with ordinality u(t, k)
                           where not t = any (r.after) and not t = any (r.now_tags) order by k);
    if next_tags <> r.now_tags then
      perform core.update_item(p_self_host, p_epoch, p_actor, r.item_id, r.version, jsonb_build_object('tags', to_jsonb(next_tags)), null, null, null);
      n := n + 1;
    end if;
  end loop;
  delete from core.tag_aliases a where a.op_id = p_op_id;
  update core.tag_ops t set undone_at = now() where t.id = p_op_id;
  return jsonb_build_object('op_id', p_op_id, 'count', n);
end $$;

create function core.tag_list() returns jsonb
language sql stable as $$
  select jsonb_build_object(
    'tags', (select coalesce(jsonb_agg(jsonb_build_object('tag', c.tag, 'n', c.n, 'notes', c.notes, 'tasks', c.tasks, 'events', c.events,
                                                          'protected', c.tag = any (core.protected_tags())) order by c.n desc, c.tag), '[]')
               from (select t as tag, count(*) as n, count(*) filter (where i.kind = 'note') as notes,
                            count(*) filter (where i.kind = 'task') as tasks, count(*) filter (where i.kind = 'event') as events
                       from core.items i, unnest(i.tags) t group by t) c),
    'aliases', (select coalesce(jsonb_agg(jsonb_build_object('alias', a.alias, 'tag', a.tag) order by a.alias), '[]') from core.tag_aliases a),
    'ops', (select coalesce(jsonb_agg(to_jsonb(o) order by o.id desc), '[]')
              from (select t.id, t.op, t.tags, t.target, t.actor, t.created_at, t.undone_at,
                           (select count(*) from core.tag_op_items x where x.op_id = t.id) as n
                      from core.tag_ops t order by t.id desc limit 20) o))
$$;
