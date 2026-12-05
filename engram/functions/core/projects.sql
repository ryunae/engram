CREATE OR REPLACE FUNCTION core.projects()
 RETURNS jsonb
 LANGUAGE sql
 STABLE
AS $function$
  with s as materialized (select kind, project, status from core.state_at('infinity'))
  select coalesce(jsonb_agg(to_jsonb(p) order by p.name = '(없음)', p.name), '[]') from (
    select coalesce(s.project, '(없음)') as name,
           count(*) filter (where s.kind = 'task' and s.status = 'todo') as todo,
           count(*) filter (where s.kind = 'task' and s.status = 'blocked') as blocked,
           count(*) filter (where s.kind = 'task' and s.status = 'done') as done,
           count(*) filter (where s.kind = 'task' and s.status = 'cancelled') as cancelled
      from s
     where s.kind = 'task' or s.project is not null
     group by 1) p
$function$;
