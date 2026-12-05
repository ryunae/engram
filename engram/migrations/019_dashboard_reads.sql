create index items_text_pgroonga on core.items using pgroonga (title, body);

-- 결과 {"total", "tags": [{"tag", "n", "last_day", "last_day_n"}], "items": [{"id", "title", "body", "tags", "day", "occurred_at", "created_by", "project"}]}
create function core.note_list(p_tag text, p_q text, p_limit integer) returns jsonb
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
      select a.id, a.title, a.body, a.tags, a.day, a.occurred_at, a.created_by, a.project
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
      'items', (select coalesce(jsonb_agg(to_jsonb(x) - 'score' order by x.score desc nulls last, x.occurred_at desc, x.id desc), '[]')
                  from (select * from picked order by score desc nulls last, occurred_at desc, id desc limit n) x)));
end $$;

-- 결과 [{"id", "title", "body", "tags", "day", "occurred_at", "created_by"}]
create function core.item_journal(p_id bigint) returns jsonb
language plpgsql as $$
begin
  perform set_config('TimeZone', core.tz(), true);
  return (
    select coalesce(jsonb_agg(jsonb_build_object('id', n.id, 'title', n.title, 'body', n.body, 'tags', n.tags, 'day', n.day,
                                                 'occurred_at', n.occurred_at, 'created_by', n.created_by)
                              order by n.occurred_at, n.id), '[]')
      from core.state_at('infinity') n
     where n.id in (select to_id from core.links where from_id = p_id union select from_id from core.links where to_id = p_id)
       and n.kind = 'note' and n.status = 'active' and '작업일지' = any (n.tags));
end $$;

-- 결과 {"out", "in": [{"id", "kind", "props", "label", "item": {"id", "kind", "title", "status"}}]}
create or replace function core.links_of(p_id bigint) returns jsonb
language sql stable as $$
  select jsonb_build_object('out', coalesce(jsonb_agg(x.v order by x.kind, x.id) filter (where x.out), '[]'),
                            'in', coalesce(jsonb_agg(x.v order by x.kind, x.id) filter (where not x.out), '[]'))
    from (select l.id, l.kind, l.from_id = p_id as out,
                 jsonb_build_object('id', l.id, 'kind', l.kind, 'props', l.props,
                                    'label', case when l.from_id = p_id then k.label else k.inverse_label end,
                                    'item', jsonb_build_object('id', i.id, 'kind', i.kind, 'title', i.title, 'status', i.status)) as v
            from core.links l join core.link_kinds k on k.name = l.kind
            join core.state_at('infinity') i on i.id = case when l.from_id = p_id then l.to_id else l.from_id end
           where p_id in (l.from_id, l.to_id)) x
$$;

-- 결과 [{"type": "event", "received_at", "occurred_at", "actor", "item_id", "kind", "title", "version", "document_id", "changes"}]
create function core.item_changes(p_id bigint, p_limit integer) returns jsonb
language plpgsql as $$
begin
  perform set_config('TimeZone', core.tz(), true);
  return (
    select coalesce(jsonb_agg(jsonb_build_object('type', 'event', 'received_at', e.received_at, 'occurred_at', e.occurred_at,
                                                 'actor', e.actor, 'item_id', e.item_id, 'kind', i.kind, 'title', i.title,
                                                 'version', e.version, 'document_id', e.document_id,
                                                 'changes', case when e.changes ? 'project_id' then (e.changes - 'project_id')
                                                   || jsonb_build_object('project', (select p.title from core.items p
                                                                                      where p.id = (e.changes ->> 'project_id')::bigint))
                                                   else e.changes end)
                              order by e.received_at desc, e.item_id desc, e.version desc), '[]')
      from (select e.* from core.item_events e join core.items i on i.id = e.item_id
             where i.id = p_id or i.project_id = p_id
             order by e.received_at desc, e.item_id desc, e.version desc limit p_limit) e
      join core.items i on i.id = e.item_id);
end $$;

-- 결과 [{"actor", "total", "today", "last_at", "rows"}]
create function core.activity(p_days integer, p_per_actor integer, p_actor text) returns jsonb
language plpgsql as $$
declare
  v_today date := (now() at time zone core.tz())::date;
  lo timestamptz := (v_today - (p_days - 1))::timestamp at time zone core.tz();
  day0 timestamptz := v_today::timestamp at time zone core.tz();
begin
  perform set_config('TimeZone', core.tz(), true);
  return (
    with r as (
      select d.actor, d.received_at, 0 as ord, d.id, 0 as version from core.documents d
       where d.received_at >= lo and (p_actor is null or d.actor = p_actor)
      union all
      select e.actor, e.received_at, 1, e.item_id, e.version from core.item_events e
       where e.received_at >= lo and (p_actor is null or e.actor = p_actor)
      union all
      select x.document_actor, x.purged_at, 2, x.id, 0 from core.purges x
       where x.purged_at >= lo and (p_actor is null or x.document_actor = p_actor)),
    ranked as (
      select r.*, row_number() over (partition by r.actor order by r.received_at desc, r.ord desc, r.id desc, r.version desc) as n
        from r),
    shown as (
      select k.actor, jsonb_agg(case k.ord
        when 0 then jsonb_build_object('type', 'document', 'received_at', d.received_at, 'occurred_at', d.occurred_at,
                                       'actor', d.actor, 'document_id', d.id, 'said_by', d.said_by, 'text', d.text)
        when 1 then jsonb_build_object('type', 'event', 'received_at', e.received_at, 'occurred_at', e.occurred_at,
                                       'actor', e.actor, 'item_id', e.item_id, 'kind', i.kind, 'title', i.title,
                                       'version', e.version, 'document_id', e.document_id,
                                       'changes', case when e.changes ? 'project_id' then (e.changes - 'project_id')
                                         || jsonb_build_object('project', (select p.title from core.items p
                                                                            where p.id = (e.changes ->> 'project_id')::bigint))
                                         else e.changes end)
        else jsonb_build_object('type', 'purge', 'received_at', x.purged_at, 'occurred_at', x.purged_at, 'actor', x.document_actor,
                                'said_by', x.document_said_by, 'purged_by', x.actor, 'document_id', x.document_id,
                                'items', cardinality(x.item_ids), 'reason', x.reason, 'purge_id', x.id)
        end order by k.n) as rows
        from ranked k
        left join core.documents d on k.ord = 0 and d.id = k.id
        left join core.item_events e on k.ord = 1 and e.item_id = k.id and e.version = k.version
        left join core.items i on i.id = e.item_id
        left join core.purges x on k.ord = 2 and x.id = k.id
       where k.n <= p_per_actor
       group by k.actor),
    g as (
      select r.actor, count(*) as total, count(*) filter (where r.received_at >= day0) as today, max(r.received_at) as last_at
        from r group by r.actor)
    select coalesce(jsonb_agg(jsonb_build_object('actor', g.actor, 'total', g.total, 'today', g.today, 'last_at', g.last_at,
                                                 'rows', s.rows) order by g.last_at desc, g.actor), '[]')
      from g join shown s on s.actor = g.actor);
end $$;
