create index documents_text_pgroonga on core.documents using pgroonga (text);

create function search.find_items(p_query text, p_limit integer)
returns table (item_id bigint, document_id bigint, title text, document_text text, score double precision)
language plpgsql stable as $$
declare
  q text := btrim(p_query);
  n integer := least(greatest(coalesce(p_limit, 20), 1), 50);
begin
  if q is null or q = '' then
    raise exception 'kb_reject:empty_query';
  end if;
  return query execute $sql$
    select i.id, hit.document_id, i.title, hit.document_text, hit.score
      from (
        select d.id as document_id, d.text as document_text,
               pgroonga_score(d.tableoid, d.ctid)::double precision as score
          from core.documents d
         where d.text &@~ $1
         order by score desc, d.id
         limit $2
      ) hit
      join core.items i on i.document_id = hit.document_id
     order by hit.score desc, hit.document_id, i.id
  $sql$ using q, n;
end $$;
