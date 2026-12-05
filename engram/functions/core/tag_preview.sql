CREATE OR REPLACE FUNCTION core.tag_preview(p_op text, p_tags text[], p_target text, p_scope text[], p_q text)
 RETURNS jsonb
 LANGUAGE plpgsql
 STABLE
AS $function$
begin
  perform core.tag_check(p_op, p_tags, p_target, p_scope, p_q);
  return (
    with s as materialized (select * from core.tag_scope(p_op, p_tags, p_target, p_scope, p_q))
    select jsonb_build_object('applied', false, 'count', (select count(*) from s),
      'kinds', (select coalesce(jsonb_object_agg(k.kind, k.n), '{}') from (select s.kind, count(*) as n from s group by s.kind) k),
      'samples', (select coalesce(jsonb_agg(p.title), '[]') from (select s.title from s order by s.id limit 5) p)));
end $function$;
