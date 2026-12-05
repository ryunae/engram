CREATE OR REPLACE FUNCTION manuscript.episode_target(p_id bigint)
 RETURNS numeric
 LANGUAGE sql
 STABLE
AS $function$
  with recursive up (id) as (select p_id union all select l.to_id from core.links l join up on l.from_id = up.id and l.kind = 'in')
  select coalesce((select manuscript.pos_num(b.props -> 'episode_target')
                     from up u join core.items b on b.id = u.id
                    where b.kind = 'project' and not exists (select 1 from core.links l where l.from_id = u.id and l.kind = 'in')), 5000)
$function$;
