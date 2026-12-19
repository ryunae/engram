CREATE OR REPLACE FUNCTION search.find_items(p_query text, p_limit integer, p_hide text[] DEFAULT '{}'::text[], p_area bigint DEFAULT NULL::bigint, p_filter jsonb DEFAULT NULL::jsonb)
 RETURNS TABLE(item_id bigint, document_id bigint, title text, document_text text, score double precision)
 LANGUAGE plpgsql
 STABLE
AS $function$
declare
  raw text := btrim(p_query);
  cleaned text := btrim(regexp_replace(raw, '[?"]', '', 'g'));
  q text;
  n integer := least(greatest(coalesce(p_limit, 200), 1), 200);
begin
  if raw is null or raw = '' or cleaned is null or cleaned = '' then
    -- 거르기만 있고 찾을 글이 없으면($7) 거르기에 맞는 것을 나중 원문부터 준다(첨부 갈래는 빈 글로는 아무것도 안 낸다)
    -- ponytail: 이때는 원문을 모두 훑는다(항목 8천 개에서 0.5~1초). 느려지면 items 에서 바로 고르는 갈래를 따로 둔다
    if p_filter is null then
      raise exception 'kb_reject:empty_query';
    end if;
    raw := '';
    cleaned := '';
  end if;
  q := pgroonga_query_escape(cleaned);
  return query execute $sql$
    with hit as (
      select d.id as document_id,
             pgroonga_score(d.tableoid, d.ctid)::double precision as score
        from core.documents d
       where ($7 or d.text &@~ $1)
    ),
    -- $5 는 영역(core.member_ids, 큰 영역은 자식 영역 것까지)이다. 후보를 고르기(picked) 전에 거른다
    mem as materialized (select core.member_ids($5) as id where $5 is not null),
    linked as (
      -- 첨부 갈래는 다른 갈래와 같은 항목을 또 낼 수 있어 (항목, 원문)마다 점수 높은 줄 하나만 남긴다
      select distinct on (u.item_id, u.document_id) u.document_id, u.score, u.item_id, u.title, u.kind
        from (
          -- $6 은 검색어 안 거르기다(search.passes). 영역처럼 후보를 고르기 전에, 첨부 갈래까지 모든 갈래에서 거른다
          -- $4 는 가릴 태그다(remote 범위의 찾기). 세 갈래 모두에서 가린 항목(core.area_hidden: 태그, 프로젝트, 영역)을 뺀다
          -- 할 일과 일정은 원문(처음 글과 고친 글)으로 찾는다
          select h.document_id, h.score, i.id as item_id, i.title, i.kind
            from hit h
            join core.items i on i.document_id = h.document_id and i.kind not in ('log', 'note')
           where not core.area_hidden(i.id, $4)
             and ($5 is null or i.id in (select m.id from mem m))
             and ($6 is null or search.passes(i.id, $6))
          union
          select h.document_id, h.score, i.id, i.title, i.kind
            from hit h
            join core.item_events e on e.document_id = h.document_id
            join core.items i on i.id = e.item_id and i.kind not in ('log', 'note')
           where e.document_id is not null and not core.area_hidden(i.id, $4)
             and ($5 is null or i.id in (select m.id from mem m))
             and ($6 is null or search.passes(i.id, $6))
          union all
          -- 노트는 지금 제목·본문으로 찾는다(core.item_search 와 같은 색인). 지운 말로는 안 나오고, 원문 없이 고친 글도 나온다
          -- 확인 안 된 기억 제안, 바깥에서 받은 기억, 대체된 기억은 누구에게도(맥 안, 바깥 문, 남긴 봇) 안 나온다(core.memory_hidden).
          -- 남긴 봇은 시작 안내의 번호로 연다
          select i.document_id, pgroonga_score(i.tableoid, i.ctid)::double precision, i.id, i.title, i.kind
            from core.items i
           where i.kind = 'note' and ($7 or i.title &@~ $1 or i.body &@~ $1) and not core.area_hidden(i.id, $4)
             and not core.memory_hidden(i.id)
             and ($5 is null or i.id in (select m.id from mem m))
             and ($6 is null or search.passes(i.id, $6))
          union all
          -- 첨부(PDF·그림)에서 뽑은 글에 낱말이 있으면 그 첨부를 본문에 건 항목이 나온다(search.attached_hits)
          select i.document_id, a.score, i.id, i.title, i.kind
            from search.attached_hits($1) a
            join core.items i on i.id = a.item_id and i.kind <> 'log'
           where not core.area_hidden(i.id, $4)
             and not core.memory_hidden(i.id)
             and ($5 is null or i.id in (select m.id from mem m))
             and ($6 is null or search.passes(i.id, $6))
        ) u
       -- 휴지통(cancelled)에 든 노트와 일정은 찾지 않는다. 취소한 할 일은 남긴다
       where not (u.kind in ('note', 'event')
                  and coalesce((select s.changes_slim ->> 'status' from core.item_events s
                                 where s.item_id = u.item_id and s.changes_slim ? 'status'
                                 order by s.occurred_at desc, s.version desc limit 1), '') = 'cancelled')
       order by u.item_id, u.document_id, u.score desc
    ),
    picked as (
      select l.document_id
        from linked l
       group by l.document_id
       order by max(l.score) desc, l.document_id desc
       limit $2
    ),
    cut as materialized (
      select p.document_id, search.rank_window(d.text, $3) as document_text
        from picked p
        join core.documents d on d.id = p.document_id
       where exists (select 1 from linked l where l.document_id = p.document_id and l.kind <> 'note')
    ),
    note_cut as materialized (
      select l.item_id, search.rank_window(search.note_text(i.title, i.body), $3) as document_text
        from linked l
        join picked p on p.document_id = l.document_id
        join core.items i on i.id = l.item_id
       where l.kind = 'note'
    )
    select l.item_id, l.document_id, l.title, coalesce(n.document_text, c.document_text), l.score
      from linked l
      join picked p on p.document_id = l.document_id
      left join cut c on c.document_id = l.document_id and l.kind <> 'note'
      left join note_cut n on n.item_id = l.item_id and l.kind = 'note'
     order by l.score desc, l.document_id desc, l.item_id
  $sql$ using q, n, raw, coalesce(p_hide, '{}'::text[]), p_area, p_filter, cleaned = '';
end $function$;
