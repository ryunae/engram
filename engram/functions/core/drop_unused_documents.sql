CREATE OR REPLACE FUNCTION core.drop_unused_documents(p_docs bigint[])
 RETURNS integer
 LANGUAGE plpgsql
AS $function$
declare v_gone bigint[];
begin
  v_gone := array(select d from unnest(p_docs) d
                   where not exists (select 1 from core.items i where i.document_id = d)
                     and not exists (select 1 from core.item_events e where e.document_id = d));
  delete from search.embeddings where document_id = any (v_gone);
  delete from core.documents where id = any (v_gone);
  return cardinality(v_gone);
end $function$;
