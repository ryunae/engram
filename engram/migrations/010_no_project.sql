-- 프로젝트 없는 할 일 묶음 (없음). 할 일 대부분이 아직 프로젝트 없이 남아서 목록·보기에서 빠지면 안 된다.
create function core.no_project_page() returns jsonb
language plpgsql as $$
begin
  perform set_config('TimeZone', core.tz(), true);
  return jsonb_build_object('project', null)
    || (select jsonb_object_agg(st, '[]'::jsonb) from unnest(core.statuses('task', null)) st)
    || coalesce((select jsonb_object_agg(g.status, g.items) from (
                   select t.status, jsonb_agg(to_jsonb(t) order by t.day nulls last, t.id) as items
                     from core.state_at('infinity') t where t.kind = 'task' and t.project is null group by t.status) g), '{}');
end $$;

-- 예약 이름 (없음) 은 프로젝트 이름·별칭 어디로도 쓸 수 없다. 모든 이름이 지나는 이 한 곳에서 막는다.
create or replace function core.claim_alias(p_item_id bigint, p_alias text, p_actor text) returns void
language plpgsql as $$
begin
  perform core.assert_gated();
  if coalesce(core.norm_name(p_alias), '') = '' or core.norm_name(p_alias) = core.norm_name('(없음)') then
    raise exception 'kb_reject:invalid_change';
  end if;
  with added as (insert into core.aliases (alias, item_id, created_by) values (btrim(normalize(p_alias, NFC)), p_item_id, p_actor)
                 on conflict ((core.norm_name(alias))) do nothing
                 returning alias)
  insert into core.alias_events (op, alias, item_id, actor) select 'add', alias, p_item_id, p_actor from added;
  if (select item_id from core.aliases where core.norm_name(alias) = core.norm_name(p_alias)) is distinct from p_item_id then
    raise exception 'kb_reject:alias_taken';
  end if;
end $$;
