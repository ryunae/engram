CREATE OR REPLACE FUNCTION manuscript.ctx_job(p_job text)
 RETURNS TABLE(keys text[], budget integer)
 LANGUAGE sql
 IMMUTABLE
AS $function$
  select j.keys, j.budget from (values
    ('draft', '{book,arcs,sheets,state,threads,recent,past,now}'::text[], 24000),
    ('polish', '{book,now}'::text[], 8000),
    ('check', '{book,sheets,state,threads,past,now}'::text[], 30000),
    ('digest', '{sheets,state,threads,now}'::text[], 12000)) j(job, keys, budget)
   where j.job = p_job
$function$;
