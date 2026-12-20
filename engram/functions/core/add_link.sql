CREATE OR REPLACE FUNCTION core.add_link(p_self_host text, p_epoch integer, p_actor text, p_from bigint, p_to bigint, p_kind text, p_props jsonb, p_occurred_at text)
 RETURNS bigint
 LANGUAGE plpgsql
AS $function$
declare lk core.link_kinds; v_id bigint; v_occ timestamptz; v_props jsonb := coalesce(p_props, '{}');
begin
  perform core.gate(p_self_host, p_epoch);
  v_occ := core.occurred(p_occurred_at);
  -- ponytail: 연결 쓰기를 잠금 하나로 줄 세워 부모 하나·고리 검사가 동시 요청에도 맞는다. 연결 쓰기가 몰리면 종류별 잠금으로 나눈다.
  perform pg_advisory_xact_lock(hashtext('core.links'));
  select * into lk from core.link_kinds where name = p_kind;
  if not found or p_kind = 'mention' or p_from = p_to or jsonb_typeof(v_props) <> 'object'
     or not exists (select 1 from core.items where id = p_from and kind = any (lk.from_kinds))
     or not exists (select 1 from core.items where id = p_to and kind = any (lk.to_kinds)) then
    raise exception 'kb_reject:invalid_link';
  end if;
  if p_kind = 'area' and (not exists (select 1 from core.items where id = p_to and subkind = 'area')
                          or exists (select 1 from core.items where id = p_from and subkind = 'area')) then
    raise exception 'kb_reject:invalid_link';
  end if;
  -- 사람, 장소(who_kinds)는 일이 사는 곳이 아니다. with 연결은 그쪽만 가리키고, 부모와 영역 연결은 그쪽에 닿지 않는다.
  if (p_kind = 'with' and not exists (select 1 from core.items where id = p_to and subkind = any (core.who_kinds())))
     or (p_kind in ('parent', 'area') and exists (select 1 from core.items where id in (p_from, p_to) and subkind = any (core.who_kinds()))) then
    raise exception 'kb_reject:invalid_link';
  end if;
  -- 서랍은 평면이다: 서랍의 부모는 영역만 되고, 서랍은 누구의 부모도 못 된다. 그래서 서랍과 프로젝트는 서로의 밑에 못 선다.
  if p_kind = 'parent' and (exists (select 1 from core.items where id = p_to and subkind = 'drawer')
       or (exists (select 1 from core.items where id = p_from and subkind = 'drawer')
           and not exists (select 1 from core.items where id = p_to and subkind = 'area'))) then
    raise exception 'kb_reject:invalid_link';
  end if;
  select id into v_id from core.links where from_id = p_from and to_id = p_to and kind = p_kind;
  if found then return v_id; end if;
  if lk.one_per_from and exists (select 1 from core.links where from_id = p_from and kind = p_kind) then
    raise exception 'kb_reject:parent_exists';
  end if;
  if lk.one_per_from or p_kind = 'depends_on' then
    if exists (with recursive up (id) as (select p_to union select l.to_id from core.links l join up on l.from_id = up.id and l.kind = p_kind)
               select 1 from up where id = p_from) then
      raise exception 'kb_reject:link_cycle';
    end if;
  end if;
  -- 영역은 두 단계까지다(고리는 위에서 먼저 link_cycle 로 알린다): 영역의 부모는 맨 위 영역이고, 자식 영역을 가진 영역은 남의 자식이 못 된다.
  if p_kind = 'parent' and exists (select 1 from core.items where id = p_from and subkind = 'area')
     and not core.area_nest_ok(p_from, 'area', p_to) then
    raise exception 'kb_reject:invalid_link';
  end if;
  insert into core.links (from_id, to_id, kind, props, created_by, occurred_at)
  values (p_from, p_to, p_kind, v_props, p_actor, v_occ)
  returning id into v_id;
  insert into core.link_events (link_id, op, from_id, to_id, kind, props, actor, occurred_at)
  values (v_id, 'add', p_from, p_to, p_kind, v_props, p_actor, v_occ);
  return v_id;
end $function$;
