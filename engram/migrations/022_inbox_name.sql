do $$
begin
  if exists (select 1 from core.items where kind = 'project' and core.norm_name(title) = core.norm_name('인박스'))
     or exists (select 1 from core.aliases where core.norm_name(alias) = core.norm_name('인박스')) then
    raise exception '인박스 를 이름이나 별칭으로 쓰는 프로젝트가 있어서 멈춘다';
  end if;
end $$;

create or replace function core.claim_alias(p_item_id bigint, p_alias text, p_actor text) returns void
language plpgsql as $$
begin
  perform core.assert_gated();
  if coalesce(core.norm_name(p_alias), '') = '' or core.norm_name(p_alias) in (core.norm_name('(없음)'), core.norm_name('인박스')) then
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

create or replace function core.no_project_page() returns jsonb
language plpgsql as $$
declare
  closed_rows constant integer := 50;
begin
  perform set_config('TimeZone', core.tz(), true);
  return (
    with t as materialized (select s.id, s.status from core.state_at('infinity') s where s.kind = 'task' and s.project is null),
         ids as (select id from t where status in ('todo', 'blocked')
                 union all (select id from t where status = 'done' order by id desc limit closed_rows)
                 union all (select id from t where status = 'cancelled' order by id desc limit closed_rows))
    select jsonb_build_object('project', null,
                              'done_total', (select count(*) from t where t.status = 'done'),
                              'cancelled_total', (select count(*) from t where t.status = 'cancelled'))
        || (select jsonb_object_agg(st, '[]'::jsonb) from unnest(core.statuses('task', null)) st)
        || coalesce((select jsonb_object_agg(g.status, g.items) from (
                       select x.status, jsonb_agg(to_jsonb(x) order by x.day nulls last, x.id) as items
                         from core.state_at('infinity') x where x.id in (select id from ids) group by x.status) g), '{}'));
end $$;
