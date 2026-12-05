-- 059: 원고 자유 배치 자리. 그릇(원고·장·폴더)마다 그 바로 아래 글의 x, y 를 둔다.
-- 자유 배치 화면은 아직 없다. .scriv 가져오기가 자리를 채워 두고, 화면이 생기면 이 표를 읽고 쓴다.
-- 자리 바꾸기는 항목 변경 기록에 쌓이지 않는다(core.board_spots 와 같다).
-- 좌표는 스크리브너가 적은 값 그대로다. 단위는 닫힌 샘플로 대조하지 못해 정하지 않았다.
create table manuscript.spots (
  holder     bigint not null references core.items (id) on delete cascade,
  item       bigint not null references core.items (id) on delete cascade,
  x          numeric not null,
  y          numeric not null,
  updated_by text not null check (updated_by <> ''),
  updated_at timestamptz not null default now(),
  primary key (holder, item)
);

-- 그릇의 자리. 지금 그 그릇 바로 아래에 있는 글만 낸다(다른 그릇으로 옮긴 글의 옛 자리는 내지 않는다).
create function manuscript.spots_of(p_holder bigint) returns jsonb
language sql stable as $$
  select jsonb_build_object('holder', p_holder, 'spots', coalesce(jsonb_object_agg(t.item::text, jsonb_build_array(t.x, t.y)), '{}'))
    from manuscript.spots t join manuscript.kids(p_holder) k on k.id = t.item where t.holder = p_holder
$$;

-- p_spots 는 {"<글 id>": [x, y]} 다. 값이 null 이면 그 자리를 지운다. 준 열쇠만 바뀐다. 그 그릇 바로 아래 글만 자리를 가진다.
create function manuscript.put_spots(p_self_host text, p_epoch integer, p_actor text, p_holder bigint, p_spots jsonb) returns jsonb
language plpgsql as $$
begin
  perform core.gate(p_self_host, p_epoch);
  if not exists (select 1 from core.items where id = p_holder) then raise exception 'kb_reject:not_found'; end if;
  if jsonb_typeof(p_spots) is distinct from 'object'
     or exists (select 1 from jsonb_each(p_spots) s
                 where s.key !~ '^[0-9]{1,18}$'
                    or not case jsonb_typeof(s.value)
                             when 'null' then true
                             when 'array' then jsonb_array_length(s.value) = 2 and jsonb_typeof(s.value -> 0) = 'number'
                                               and jsonb_typeof(s.value -> 1) = 'number'
                             else false end) then
    raise exception 'kb_reject:invalid_change';
  end if;
  if exists (select 1 from jsonb_each(p_spots) s
              where s.value <> 'null'
                and not exists (select 1 from core.links l where l.from_id = s.key::bigint and l.to_id = p_holder and l.kind = 'in')) then
    raise exception 'kb_reject:invalid_change';
  end if;
  delete from manuscript.spots t using jsonb_each(p_spots) s where t.holder = p_holder and t.item = s.key::bigint and s.value = 'null';
  insert into manuscript.spots (holder, item, x, y, updated_by)
  select p_holder, s.key::bigint, (s.value ->> 0)::numeric, (s.value ->> 1)::numeric, p_actor
    from jsonb_each(p_spots) s where s.value <> 'null'
  on conflict (holder, item) do update set x = excluded.x, y = excluded.y, updated_by = excluded.updated_by, updated_at = now();
  return manuscript.spots_of(p_holder);
end $$;
