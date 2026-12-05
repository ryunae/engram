CREATE OR REPLACE FUNCTION core.project(p_name text)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
begin
  perform set_config('TimeZone', core.tz(), true);
  return (select jsonb_build_object('name', p_name, 'todo', '[]'::jsonb, 'blocked', '[]'::jsonb, 'done', '[]'::jsonb, 'cancelled', '[]'::jsonb)
                 || coalesce(jsonb_object_agg(g.status, g.items), '{}')
            from (select s.status, jsonb_agg(to_jsonb(s) order by s.day nulls last, s.id) as items
                    from core.state_at('infinity') s
                   where s.kind = 'task' and coalesce(s.project, '(없음)') = p_name
                   group by s.status) g);
end $function$;
