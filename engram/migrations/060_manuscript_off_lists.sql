-- 060: 원고 글은 노트 목록과 노트 추이에서도 뺀다. 058 은 날짜 화면(하루·기간)에서만 가렸다.
-- 원고 글은 원고 화면(/write)과 /ms 로 본다. 가져온 장면 수백 개가 노트 화면과 대시보드의 노트 수를 덮지 않게.
-- 찾기(core.item_search, /find)는 그대로 둔다. 낱말로 찾으면 원고 글도 나온다.
-- 두 함수 모두 원고 글을 빼는 한 줄만 더했다. 인자와 답의 모양은 그대로다.

create or replace function core.note_list(p_tags text[], p_q text, p_limit integer, p_offset integer default 0) returns jsonb
language plpgsql as $$
declare
  cleaned text := nullif(btrim(regexp_replace(coalesce(p_q, ''), '[?"]', '', 'g')), '');
  n integer := least(greatest(coalesce(p_limit, 50), 1), 200);
  skip integer := least(greatest(coalesce(p_offset, 0), 0), 1000000);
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
       where a.kind = 'note' and a.status = 'active'
         and not exists (select 1 from core.items i where i.id = a.id and i.type = '원고 글')),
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
                  from (select * from picked order by score desc nulls last, occurred_at desc, id desc limit n offset skip) x
                  join core.items i on i.id = x.id left join core.documents d on d.id = i.document_id)));
end $$;

create or replace function core.trend(p_days integer) returns jsonb
language plpgsql stable as $$
declare
  v_today date := (now() at time zone core.tz())::date;
  v_from date := v_today - (p_days - 1);
  lo timestamptz := v_from::timestamp at time zone core.tz();
begin
  perform set_config('TimeZone', core.tz(), true);
  return (
    with d as (select g::date as day from generate_series(v_from, v_today, interval '1 day') g),
    last_status as (
      select distinct on (e.item_id) e.item_id, e.occurred_at, e.changes_slim ->> 'status' as status
        from core.item_events e
       where e.changes_slim ? 'status'
       order by e.item_id, e.occurred_at desc, e.version desc),
    done as (
      select s.occurred_at::date as day, count(*) as n
        from last_status s join core.items i on i.id = s.item_id
       where s.status = 'done' and s.occurred_at >= lo and i.kind = 'task' and not core.work_task(i.id)
       group by 1),
    notes as (
      select i.occurred_at::date as day, count(*) as n
        from core.items i
       where i.kind = 'note' and i.occurred_at >= lo and i.type is distinct from '원고 글'
       group by 1),
    r as (
      select x.actor, x.received_at from core.documents x where x.received_at >= lo
      union all
      select e.actor, e.received_at from core.item_events e where e.received_at >= lo
      union all
      select x.document_actor, x.purged_at from core.purges x where x.purged_at >= lo
      union all
      select e.actor, e.received_at from core.link_events e where e.kind = 'area' and e.received_at >= lo),
    acts as (select r.actor, r.received_at::date as day, count(*) as n from r group by 1, 2),
    by_actor as (
      select a.actor, jsonb_agg(coalesce(c.n, 0) order by d.day) as n
        from (select distinct actor from acts) a cross join d
        left join acts c on c.actor = a.actor and c.day = d.day
       group by a.actor)
    select jsonb_build_object(
      'days', (select jsonb_agg(d.day order by d.day) from d),
      'done', (select jsonb_agg(coalesce(x.n, 0) order by d.day) from d left join done x on x.day = d.day),
      'notes', (select jsonb_agg(coalesce(x.n, 0) order by d.day) from d left join notes x on x.day = d.day),
      'by_actor', (select coalesce(jsonb_agg(jsonb_build_object('actor', b.actor, 'n', b.n) order by b.actor), '[]') from by_actor b)));
end $$;
