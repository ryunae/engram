CREATE OR REPLACE FUNCTION core.work_view(p_root bigint, p_repo text)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
declare v_all bigint[]; v_ids bigint[];
begin
  perform set_config('TimeZone', core.tz(), true);
  if p_root is not null and not exists (select 1 from core.items where id = p_root and kind = 'project') then
    raise exception 'kb_reject:not_found';
  end if;
  with recursive tree (id) as (select p_root union select l.from_id from core.links l join tree on l.to_id = tree.id and l.kind = 'parent')
  select array(
    select s.id from core.state_at('infinity') s join core.items i on i.id = s.id
     where s.kind = 'task' and s.status <> 'cancelled'
       and (p_root is null or i.project_id in (select id from tree) or i.id in (select core.member_ids(p_root)))
       and (p_repo is null or i.props ->> 'repo' = p_repo)
     order by s.status = 'done',
              case when s.status = 'done' then (select max(e.occurred_at) from core.item_events e where e.item_id = s.id and e.changes ? 'status') end desc,
              s.id) into v_all;
  v_ids := v_all[1:300];
  return jsonb_build_object(
    'items', (select coalesce(jsonb_agg(to_jsonb(t) order by array_position(v_ids, t.id)), '[]') from core.work_tasks(v_ids) t),
    'outside', (select coalesce(jsonb_agg(jsonb_build_object('id', s.id, 'title', s.title, 'status', s.status) order by s.id), '[]')
                  from core.state_at('infinity') s
                 where s.id in (select l.to_id from core.links l where l.from_id = any (v_ids) and l.kind = 'depends_on')
                   and s.id <> all (v_ids)),
    'more', cardinality(v_all) - cardinality(v_ids));
end $function$;
