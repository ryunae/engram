create or replace function core.change_row(p_ord integer, p_id bigint, p_version integer) returns jsonb
language sql stable as $$
  select case p_ord
    when 0 then (select jsonb_build_object('type', 'document', 'received_at', d.received_at, 'occurred_at', d.occurred_at,
                                           'actor', d.actor, 'document_id', d.id, 'said_by', d.said_by, 'text', left(d.text, 301))
                   from core.documents d where d.id = p_id)
    when 1 then (select jsonb_build_object('type', 'event', 'received_at', e.received_at, 'occurred_at', e.occurred_at,
                                           'actor', e.actor, 'item_id', e.item_id, 'kind', i.kind, 'title', i.title,
                                           'version', e.version, 'document_id', e.document_id, 'said_by', d.said_by,
                                           'changes', (e.changes_slim - 'project_id')
                                             || jsonb_strip_nulls(jsonb_build_object('body', left(e.changes ->> 'body', 301)))
                                             || case when e.changes_slim ? 'project_id' then jsonb_build_object('project',
                                                  (select p.title from core.items p where p.id = (e.changes_slim ->> 'project_id')::bigint))
                                                else '{}' end)
                   from core.item_events e join core.items i on i.id = e.item_id
                   left join core.documents d on d.id = e.document_id
                  where e.item_id = p_id and e.version = p_version)
    when 2 then (select jsonb_build_object('type', 'purge', 'received_at', x.purged_at, 'occurred_at', x.purged_at,
                                           'actor', x.document_actor, 'said_by', x.document_said_by, 'purged_by', x.actor,
                                           'document_id', x.document_id, 'items', cardinality(x.item_ids), 'reason', x.reason,
                                           'purge_id', x.id)
                   from core.purges x where x.id = p_id)
  end
$$;

create or replace function core.item(p_id bigint) returns jsonb
language plpgsql as $$
begin
  perform set_config('TimeZone', core.tz(), true);
  return (select (to_jsonb(i) - 'raw_frontmatter') || to_jsonb(s) || jsonb_build_object('said_by', d.said_by)
            from core.state_at('infinity') s join core.items i on i.id = s.id left join core.documents d on d.id = i.document_id
           where s.id = p_id);
end $$;

create or replace function core.item_journal(p_id bigint) returns jsonb
language plpgsql as $$
begin
  perform set_config('TimeZone', core.tz(), true);
  return (
    select coalesce(jsonb_agg(jsonb_build_object('id', n.id, 'title', n.title, 'body', n.body, 'tags', n.tags, 'day', n.day,
                                                 'occurred_at', n.occurred_at, 'created_by', n.created_by, 'said_by', d.said_by)
                              order by n.occurred_at, n.id), '[]')
      from core.state_at('infinity') n left join core.documents d on d.id = n.document_id
     where n.id in (select to_id from core.links where from_id = p_id union select from_id from core.links where to_id = p_id)
       and n.kind = 'note' and n.status = 'active' and '작업일지' = any (n.tags));
end $$;

create or replace function core.note_list(p_tag text, p_q text, p_limit integer) returns jsonb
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
      select a.id, a.title, a.tags, a.day, a.occurred_at, a.created_by, a.project
        from core.state_at('infinity') a
       where a.kind = 'note' and a.status = 'active'),
    picked as (
      select a.*, (hits ->> a.id::text)::double precision as score
        from active a
       where (p_tag is null or p_tag = any (a.tags)) and (hits is null or hits ? a.id::text)),
    per_day as (
      select t.tag, a.day, count(*) as c from active a, unnest(a.tags) t(tag) group by t.tag, a.day),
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

create or replace function core.day_view(p_day date, p_changes_limit integer default 200) returns jsonb
language plpgsql as $$
declare
  lo timestamptz := p_day::timestamp at time zone core.tz();
  hi timestamptz := (p_day + 1)::timestamp at time zone core.tz();
begin
  perform set_config('TimeZone', core.tz(), true);
  return (
    with s as materialized (select * from core.state_at(hi)),
    ev as materialized (select * from core.state_at('infinity')),
    ch as (select d.received_at, 0 as ord, d.id, 0 as version
             from core.documents d where d.received_at >= lo and d.received_at < hi
              and d.id not in (select e.document_id from core.item_events e join core.items i on i.id = e.item_id
                                where i.kind = 'project' and e.document_id is not null and e.received_at >= lo and e.received_at < hi)
           union all
           select e.received_at, 1, e.item_id, e.version
             from core.item_events e join core.items i on i.id = e.item_id
            where e.received_at >= lo and e.received_at < hi and i.kind <> 'project'),
    top as (select * from ch order by received_at desc, ord desc, id desc, version desc limit p_changes_limit)
    select jsonb_build_object(
      'date', p_day,
      'done', (select coalesce(jsonb_agg(to_jsonb(s) || jsonb_build_object('done_at', d.occurred_at, 'done_by', d.actor,
                                                                           'done_said_by', w.said_by)
                                         order by d.occurred_at, s.id), '[]')
                 from s
                 left join lateral (select n.occurred_at, n.version from core.item_events n
                                     where n.item_id = s.id and n.changes_slim ? 'status' and n.occurred_at < hi
                                       and n.changes_slim ->> 'status' <> 'done'
                                     order by n.occurred_at desc, n.version desc limit 1) nd on true
                 cross join lateral (select e.occurred_at, e.actor, e.document_id from core.item_events e
                                      where e.item_id = s.id and e.changes_slim ? 'status' and e.occurred_at < hi
                                        and e.changes_slim ->> 'status' = 'done'
                                        and (nd.occurred_at is null or (e.occurred_at, e.version) > (nd.occurred_at, nd.version))
                                      order by e.occurred_at, e.version limit 1) d
                 left join core.documents w on w.id = d.document_id
                where s.kind = 'task' and s.status = 'done' and d.occurred_at >= lo),
      'open', (select coalesce(jsonb_agg(to_jsonb(s) || jsonb_build_object('overdue', s.day < p_day, 'blocked', s.status = 'blocked')
                                         order by s.project nulls last, s.id), '[]')
                 from s where s.kind = 'task' and s.status in ('todo', 'blocked') and s.day <= p_day),
      'notes', (select coalesce(jsonb_agg(to_jsonb(s) || jsonb_build_object('said_by', d.said_by) order by s.occurred_at, s.id), '[]')
                  from s join core.documents d on d.id = s.document_id
                 where s.kind = 'note' and s.status = 'active' and s.day = p_day),
      'events', (select coalesce(jsonb_agg(to_jsonb(ev) order by ev.starts_at nulls first, ev.id), '[]')
                   from ev where ev.kind = 'event' and ev.status = 'active' and ev.day = p_day),
      'changes', (select coalesce(jsonb_agg(core.change_row(t.ord, t.id, t.version)
                                            order by t.received_at desc, t.ord desc, t.id desc, t.version desc), '[]')
                    from top t),
      'changes_total', (select count(*) from ch),
      'undated', (select count(*) from s where s.kind = 'task' and s.status in ('todo', 'blocked') and s.day is null))
  );
end $$;

create or replace function core.activity(p_days integer, p_per_actor integer, p_actor text) returns jsonb
language plpgsql as $$
declare
  v_today date := (now() at time zone core.tz())::date;
  lo timestamptz := (v_today - (p_days - 1))::timestamp at time zone core.tz();
  day0 timestamptz := v_today::timestamp at time zone core.tz();
begin
  perform set_config('TimeZone', core.tz(), true);
  return (
    with r as (
      select d.actor, d.received_at, 0 as ord, d.id, 0 as version, d.said_by from core.documents d
       where d.received_at >= lo and (p_actor is null or d.actor = p_actor)
      union all
      select e.actor, e.received_at, 1, e.item_id, e.version, d.said_by
        from core.item_events e left join core.documents d on d.id = e.document_id
       where e.received_at >= lo and (p_actor is null or e.actor = p_actor)
      union all
      select x.document_actor, x.purged_at, 2, x.id, 0, x.document_said_by from core.purges x
       where x.purged_at >= lo and (p_actor is null or x.document_actor = p_actor)),
    ranked as (
      select r.*, row_number() over (partition by r.actor order by r.received_at desc, r.ord desc, r.id desc, r.version desc) as n
        from r),
    shown as (
      select k.actor, jsonb_agg(core.change_row(k.ord, k.id, k.version) order by k.n) as rows
        from ranked k
       where k.n <= p_per_actor
       group by k.actor),
    g as (
      select r.actor, count(*) as total, count(*) filter (where r.received_at >= day0) as today, max(r.received_at) as last_at,
             count(*) filter (where r.said_by = 'user') as asked,
             count(*) filter (where r.said_by = 'user' and r.received_at >= day0) as asked_today
        from r group by r.actor)
    select coalesce(jsonb_agg(jsonb_build_object('actor', g.actor, 'total', g.total, 'today', g.today, 'last_at', g.last_at,
                                                 'asked', g.asked, 'asked_today', g.asked_today, 'rows', s.rows)
                              order by g.last_at desc, g.actor), '[]')
      from g join shown s on s.actor = g.actor);
end $$;

create or replace function core.project_page(p_id bigint) returns jsonb
language plpgsql as $$
declare v jsonb;
begin
  perform set_config('TimeZone', core.tz(), true);
  with s as not materialized (select * from core.state_at('infinity'))
  select jsonb_build_object(
    'project', jsonb_build_object(
      'id', p.id, 'name', p.title, 'subkind', i.subkind, 'type', i.type, 'status', p.status,
      'stage', core.stage_of(i.type, p.status), 'due', p.day, 'summary', p.body, 'props', i.props, 'version', p.version,
      'aliases', (select coalesce(jsonb_agg(a.alias order by a.alias), '[]') from core.aliases a
                   where a.item_id = p.id and core.norm_name(a.alias) <> core.norm_name(p.title)),
      'parent', (select jsonb_build_object('id', q.id, 'name', q.title, 'subkind', q.subkind)
                   from core.links l join core.items q on q.id = l.to_id where l.from_id = p.id and l.kind = 'parent'),
      'children', (select coalesce(jsonb_agg(jsonb_build_object('id', q.id, 'name', q.title, 'subkind', qi.subkind, 'status', q.status,
                                                                'stage', core.stage_of(qi.type, q.status)) order by q.title, q.id), '[]')
                     from core.links l join s q on q.id = l.from_id join core.items qi on qi.id = q.id
                    where l.to_id = p.id and l.kind = 'parent')),
    'notes', (select coalesce(jsonb_agg(to_jsonb(n) || jsonb_build_object('said_by', d.said_by) order by n.occurred_at desc, n.id desc), '[]')
                from s n left join core.documents d on d.id = n.document_id
               where n.kind = 'note' and n.status = 'active' and n.project_id = p.id and not '작업일지' = any (n.tags)),
    'journal', (select coalesce(jsonb_agg(to_jsonb(n) || jsonb_build_object('said_by', d.said_by) order by n.occurred_at desc, n.id desc), '[]')
                  from (select * from s n where n.kind = 'note' and n.status = 'active' and n.project_id = p.id and '작업일지' = any (n.tags)
                         order by n.occurred_at desc, n.id desc limit 10) n
                  left join core.documents d on d.id = n.document_id),
    'links', core.links_of(p.id))
    || (select jsonb_object_agg(st, '[]'::jsonb) from unnest(core.statuses('task', null)) st)
    || coalesce((select jsonb_object_agg(g.status, g.items) from (
                   select t.status, jsonb_agg(to_jsonb(t) order by t.day nulls last, t.id) as items
                     from s t where t.kind = 'task' and t.project_id = p.id group by t.status) g), '{}')
    into v
    from s p join core.items i on i.id = p.id
   where p.id = p_id and p.kind = 'project';
  if v is null then raise exception 'kb_reject:not_found'; end if;
  return v;
end $$;
