-- 사람이 정한 화면 값. 메뉴와 일간 카드 순서처럼 보이는 모양에만 쓰고 항목과는 상관없다.

create table core.prefs (
  name       text primary key,
  value      jsonb not null,
  updated_at timestamptz not null default now()
);

create function core.pref_set(p_self_host text, p_epoch integer, p_actor text, p_name text, p_value jsonb) returns void
language plpgsql as $$
begin
  perform core.gate(p_self_host, p_epoch);
  insert into core.prefs (name, value) values (p_name, p_value)
  on conflict (name) do update set value = excluded.value, updated_at = now();
end $$;

create function core.pref_list() returns jsonb
language sql stable as $$
  select coalesce(jsonb_object_agg(name, value), '{}') from core.prefs
$$;
