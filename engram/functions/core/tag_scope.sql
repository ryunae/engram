CREATE OR REPLACE FUNCTION core.tag_scope(p_op text, p_tags text[], p_target text, p_scope text[], p_q text)
 RETURNS TABLE(id bigint, kind text, title text, tags text[], version integer)
 LANGUAGE plpgsql
 STABLE
AS $function$
declare
  term text := nullif(btrim(regexp_replace(coalesce(p_q, ''), '[?"]', '', 'g')), '');
begin
  if p_op = 'add' then
    return query execute $sql$
      select i.id, i.kind, i.title, i.tags, i.version from core.items i
       where i.tags @> $1 and not i.tags @> array[$2]
         and ($3 is null or i.title &@~ pgroonga_query_escape($3) or i.body &@~ pgroonga_query_escape($3))
       order by i.id
    $sql$ using p_scope, p_target, term;
  else
    return query select i.id, i.kind, i.title, i.tags, i.version from core.items i where i.tags && p_tags order by i.id;
  end if;
end $function$;
