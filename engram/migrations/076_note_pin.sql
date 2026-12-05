-- 076: 노트 고정. 태그 「고정」이 붙은 노트를 노트 목록 맨 위에 둔다. 표와 데이터는 그대로다.
-- core.note_list 의 차례에 한 줄만 더했다. 인자와 답의 모양은 그대로라 옛 실행 파일도 그대로 부른다.
-- 낱말로 찾을 때는 고정을 따지지 않고 점수 차례 그대로다. 고정한 노트끼리는 전처럼 새 것이 먼저다.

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
      select a.*, (hits ->> a.id::text)::double precision as score, hits is null and a.tags @> array['고정'] as pinned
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
      'items', (select coalesce(jsonb_agg(to_jsonb(x) - 'score' - 'pinned' || jsonb_build_object('body', i.body, 'said_by', d.said_by)
                                          order by x.pinned desc, x.score desc nulls last, x.occurred_at desc, x.id desc), '[]')
                  from (select * from picked order by pinned desc, score desc nulls last, occurred_at desc, id desc limit n offset skip) x
                  join core.items i on i.id = x.id left join core.documents d on d.id = i.document_id)));
end $$;
