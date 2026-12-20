CREATE OR REPLACE FUNCTION core.note_list(p_tags text[], p_q text, p_limit integer, p_offset integer DEFAULT 0, p_kind text DEFAULT 'note'::text, p_from date DEFAULT NULL::date, p_to date DEFAULT NULL::date, p_by text DEFAULT NULL::text, p_sort text DEFAULT NULL::text, p_not_by text DEFAULT NULL::text, p_project bigint DEFAULT NULL::bigint, p_type text DEFAULT NULL::text, p_area bigint DEFAULT NULL::bigint)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
declare
  cleaned text := nullif(btrim(regexp_replace(coalesce(p_q, ''), '[?"]', '', 'g')), '');
  n integer := least(greatest(coalesce(p_limit, 50), 1), 200);
  skip integer := least(greatest(coalesce(p_offset, 0), 0), 1000000);
  hits jsonb;
  k text := coalesce(nullif(p_kind, ''), 'note');
  -- 정렬: made(남긴 때, 기본), edited(마지막으로 고친 때), title(제목), links(연결 수). 고정은 어느 정렬에서나 맨 위다.
  -- 정렬을 주지 않고 찾으면 잘 맞는 순서다. 정렬을 주면 찾을 때도 그 순서다.
  srt text := coalesce(nullif(p_sort, ''), 'made');
  by_score boolean := nullif(p_sort, '') is null;
begin
  perform set_config('TimeZone', core.tz(), true);
  -- 종류는 노트(note)나 작업일지(log). 작업일지는 노트 목록에 섞이지 않고 이 인자로만 읽는다.
  if k not in ('note', 'log') then
    raise exception 'kb_reject:bad_kind';
  end if;
  if srt not in ('made', 'edited', 'title', 'links') then
    raise exception 'kb_reject:bad_sort';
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
      select a.id, a.title, a.tags, a.day, a.occurred_at, a.created_by, a.project, core.tag_paths(a.tags) as paths,
             a.tags && array['봇용', '업무', '회고'] or exists (select 1 from core.items i join core.documents d on d.id = i.document_id
                                                        where i.id = a.id and d.source_key like 'daily:%') as hidden
        from core.state_at('infinity') a
       where a.kind = k and a.status = 'active'
         and not exists (select 1 from core.items i where i.id = a.id and i.type = '원고 글')),
    picked as (
      select a.*, (hits ->> a.id::text)::double precision as score, hits is null and a.tags @> array['고정'] as pinned,
             case when srt = 'edited' then (select max(e.occurred_at) from core.item_events e where e.item_id = a.id) end as edited_at,
             -- 연결 수: 영역 붙이기(분류)와 작업일지가 건 것은 세지 않는다
             case when srt = 'links' then (select count(*) from core.links l where l.from_id = a.id and l.kind <> 'area')
                                        + (select count(*) from core.links l join core.items f on f.id = l.from_id
                                            where l.to_id = a.id and f.kind <> 'log') end as links
        from active a
       -- 태그는 윗가지까지 펴서 맞춘다(core.tag_paths): `요리` 로 거르면 `요리/메인` 도 잡힌다
       where (case when cardinality(p_tags) = 0 then not a.hidden else a.paths @> p_tags end)
         and (hits is null or hits ? a.id::text)
         -- 기간은 그날(day, 없으면 남긴 날), 이름표는 남긴 쪽(created_by). 비면 거르지 않는다
         and (p_from is null or coalesce(a.day, a.occurred_at::date) >= p_from)
         and (p_to is null or coalesce(a.day, a.occurred_at::date) <= p_to)
         and (p_by is null or a.created_by = p_by)
         -- p_not_by 는 그 이름표가 아닌 것 전부(주인 이름표를 주면 봇 글 전체). 프로젝트는 사는 곳(project_id), 영역은 core.member_ids
         and (p_not_by is null or a.created_by <> p_not_by)
         -- p_project 가 0 이면 정리 안 된 것: 사는 곳도, 바로 붙인 영역도 없다(화면 나무의 「정리 안 됨」, core.note_tree 의 loose)
         and (p_project is null
              or case when p_project = 0
                      then not exists (select 1 from core.items i where i.id = a.id and i.project_id is not null)
                           and not exists (select 1 from core.links l where l.from_id = a.id and l.kind = 'area')
                      else exists (select 1 from core.items i where i.id = a.id and i.project_id = p_project) end)
         and (p_type is null or exists (select 1 from core.items i where i.id = a.id and i.type = p_type))
         and (p_area is null or a.id in (select * from core.member_ids(p_area)))),
    -- 태그 수는 윗가지에도 센다(`요리/메인` 노트는 `요리` 에도 하나). 그 칩을 눌렀을 때의 목록과 같은 기준이다
    -- 태그 수는 쓴 쪽(p_by, p_not_by)을 따른다. 「내 글」 목록의 칩이 봇 글까지 세지 않게(2026-12-20)
    per_day as (
      select t.tag, a.day, count(*) as c from active a, unnest(a.paths) t(tag)
       where (t.tag = any (array['봇용', '업무', '회고'])
              or case when cardinality(p_tags) = 0 then not a.hidden else a.paths @> p_tags end)
         and (p_by is null or a.created_by = p_by)
         and (p_not_by is null or a.created_by <> p_not_by)
       group by t.tag, a.day),
    per_tag as (
      select tag, sum(c)::integer as n, max(day) as last_day, (array_agg(c order by day desc nulls last))[1] as last_day_n
        from per_day group by tag)
    select jsonb_build_object(
      'total', (select count(*) from picked),
      'tags', (select coalesce(jsonb_agg(to_jsonb(t) order by t.n desc, t.tag), '[]') from per_tag t),
      -- 정렬에 쓴 값(연결 수, 고친 때)은 그 정렬일 때만 줄에 싣는다
      'items', (select coalesce(jsonb_agg(to_jsonb(x) - array['score', 'pinned', 'edited_at', 'links', 'paths']
                                          || jsonb_build_object('body', i.body, 'said_by', d.said_by)
                                          || case srt when 'links' then jsonb_build_object('links', x.links)
                                                      when 'edited' then jsonb_build_object('edited_at', x.edited_at) else '{}' end
                                          order by x.pinned desc, case when by_score then x.score when srt = 'links' then x.links end desc nulls last,
                                                   case when srt = 'title' then lower(x.title) end, x.edited_at desc nulls last,
                                                   x.occurred_at desc, x.id desc), '[]')
                  from (select * from picked
                         order by pinned desc, case when by_score then score when srt = 'links' then links end desc nulls last,
                                  case when srt = 'title' then lower(title) end, edited_at desc nulls last,
                                  occurred_at desc, id desc limit n offset skip) x
                  join core.items i on i.id = x.id left join core.documents d on d.id = i.document_id)));
end $function$;
