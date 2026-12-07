CREATE OR REPLACE FUNCTION core.note_list(p_tags text[], p_q text, p_limit integer, p_offset integer DEFAULT 0, p_who text DEFAULT NULL::text, p_owner text DEFAULT NULL::text, p_kind text DEFAULT 'note'::text)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
declare
  cleaned text := nullif(btrim(regexp_replace(coalesce(p_q, ''), '[?"]', '', 'g')), '');
  n integer := least(greatest(coalesce(p_limit, 50), 1), 200);
  skip integer := least(greatest(coalesce(p_offset, 0), 0), 1000000);
  hits jsonb;
  who text := nullif(p_who, '');
  k text := coalesce(nullif(p_kind, ''), 'note');
begin
  perform set_config('TimeZone', core.tz(), true);
  -- 쓴 사람 거르개. mine 은 주인(p_owner)이 쓴 노트, bots 는 그 밖의 이름표가 쓴 노트다. 비면 모두.
  if who is not null and (who not in ('mine', 'bots') or nullif(p_owner, '') is null) then
    raise exception 'kb_reject:bad_who';
  end if;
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
    matched as (
      -- 태그·낱말로 거른 것. 숨김(봇용, 업무, 회고 태그와 하루 기록)은 아래에서 본다. 봇 기록은 숨김도 보인다.
      select a.*, coalesce(a.created_by = p_owner, false) as mine,
             cardinality(p_tags) <> 0 or not a.hidden as shown
        from active a
       where (cardinality(p_tags) = 0 or a.tags @> p_tags)
         and (hits is null or hits ? a.id::text)),
    picked as (
      select m.*, (hits ->> m.id::text)::double precision as score, hits is null and m.tags @> array['고정'] as pinned
        from matched m
       where case who when 'mine' then m.mine and m.shown when 'bots' then not m.mine else m.shown end),
    per_day as (
      select t.tag, a.day, count(*) as c from active a, unnest(a.tags) t(tag)
       where (who is null or (who = 'mine') = coalesce(a.created_by = p_owner, false))
         and (t.tag = any (array['봇용', '업무', '회고'])
              or case when cardinality(p_tags) <> 0 then a.tags @> p_tags else who = 'bots' or not a.hidden end)
       group by t.tag, a.day),
    per_tag as (
      select tag, sum(c)::integer as n, max(day) as last_day, (array_agg(c order by day desc nulls last))[1] as last_day_n
        from per_day group by tag)
    select jsonb_build_object(
      'total', (select count(*) from picked),
      'who', jsonb_build_object('mine', (select count(*) from matched where mine and shown),
                                'bots', (select count(*) from matched where not mine)),
      'tags', (select coalesce(jsonb_agg(to_jsonb(t) order by t.n desc, t.tag), '[]') from per_tag t),
      'items', (select coalesce(jsonb_agg(to_jsonb(x) - 'score' - 'pinned' - 'mine' - 'shown' || jsonb_build_object('body', i.body, 'said_by', d.said_by)
                                          order by x.pinned desc, x.score desc nulls last, x.occurred_at desc, x.id desc), '[]')
                  from (select * from picked order by pinned desc, score desc nulls last, occurred_at desc, id desc limit n offset skip) x
                  join core.items i on i.id = x.id left join core.documents d on d.id = i.document_id)));
end $function$;
