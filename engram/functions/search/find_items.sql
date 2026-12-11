CREATE OR REPLACE FUNCTION search.find_items(p_query text, p_limit integer)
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
    raise exception 'kb_reject:empty_query';
  end if;
  q := pgroonga_query_escape(cleaned);
  return query execute $sql$
    with hit as (
      select d.id as document_id,
             pgroonga_score(d.tableoid, d.ctid)::double precision as score
        from core.documents d
       where d.text &@~ $1
    ),
    linked as (
      select u.document_id, u.score, u.item_id, u.title
        from (
          select h.document_id, h.score, i.id as item_id, i.title, i.kind
            from hit h
            join core.items i on i.document_id = h.document_id and i.kind <> 'log'
          union
          select h.document_id, h.score, i.id, i.title, i.kind
            from hit h
            join core.item_events e on e.document_id = h.document_id
            join core.items i on i.id = e.item_id and i.kind <> 'log'
           where e.document_id is not null
        ) u
       -- 휴지통(cancelled)에 든 노트와 일정은 찾지 않는다. 취소한 할 일은 남긴다
       where not (u.kind in ('note', 'event')
                  and coalesce((select s.changes_slim ->> 'status' from core.item_events s
                                 where s.item_id = u.item_id and s.changes_slim ? 'status'
                                 order by s.occurred_at desc, s.version desc limit 1), '') = 'cancelled')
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
    )
    select l.item_id, l.document_id, l.title, c.document_text, l.score
      from linked l
      join cut c on c.document_id = l.document_id
     order by l.score desc, l.document_id desc, l.item_id
  $sql$ using q, n, raw;
end $function$;
