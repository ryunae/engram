CREATE OR REPLACE FUNCTION core.note_list(p_tags text[], p_q text, p_limit integer, p_offset integer DEFAULT 0, p_kind text DEFAULT 'note'::text, p_from date DEFAULT NULL::date, p_to date DEFAULT NULL::date, p_by text DEFAULT NULL::text)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
declare
  cleaned text := nullif(btrim(regexp_replace(coalesce(p_q, ''), '[?"]', '', 'g')), '');
  n integer := least(greatest(coalesce(p_limit, 50), 1), 200);
  skip integer := least(greatest(coalesce(p_offset, 0), 0), 1000000);
  hits jsonb;
  k text := coalesce(nullif(p_kind, ''), 'note');
begin
  perform set_config('TimeZone', core.tz(), true);
  -- 종류는 노트(note)나 작업일지(log). 작업일지는 노트 목록에 섞이지 않고 이 인자로만 읽는다.
  if k not in ('note', 'log') then
    raise exception 'kb_reject:bad_kind';
  end if;
  if cleaned is not null then
    execute $sql$
      select coalesce(jsonb_object_agg(i.id, pgroonga_score(i.tableoid, i.ctid)), '{}')
        from core.items i
       where i.kind = $2 and (i.title &@~ $1 or i.body &@~ $1)
    $sql$ into hits using pgroonga_query_escape(cleaned), k;
  end if;
  return (
    with active as materialized (
      select a.id, a.title, a.tags, a.day, a.occurred_at, a.created_by, a.project,
             a.tags && array['봇용', '업무', '회고'] or exists (select 1 from core.items i join core.documents d on d.id = i.document_id
                                                        where i.id = a.id and d.source_key like 'daily:%') as hidden
        from core.state_at('infinity') a
       where a.kind = k and a.status = 'active'
         and not exists (select 1 from core.items i where i.id = a.id and i.type = '원고 글')),
    picked as (
      select a.*, (hits ->> a.id::text)::double precision as score, hits is null and a.tags @> array['고정'] as pinned
        from active a
       where (case when cardinality(p_tags) = 0 then not a.hidden else a.tags @> p_tags end)
         and (hits is null or hits ? a.id::text)
         -- 기간은 그날(day, 없으면 남긴 날), 이름표는 남긴 쪽(created_by). 비면 거르지 않는다
         and (p_from is null or coalesce(a.day, a.occurred_at::date) >= p_from)
         and (p_to is null or coalesce(a.day, a.occurred_at::date) <= p_to)
         and (p_by is null or a.created_by = p_by)),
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
      'items', (select coalesce(jsonb_agg(to_jsonb(x) - 'score' - 'pinned' || jsonb_build_object('body', i.body, 'said_by', d.said_by)
                                          order by x.pinned desc, x.score desc nulls last, x.occurred_at desc, x.id desc), '[]')
                  from (select * from picked order by pinned desc, score desc nulls last, occurred_at desc, id desc limit n offset skip) x
                  join core.items i on i.id = x.id left join core.documents d on d.id = i.document_id)));
end $function$;
