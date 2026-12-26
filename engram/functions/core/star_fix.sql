-- 잘못 붙은 별 고치기(새 화면 별 판과 항목 화면, 2026-12-26). 주인 쓰기(engram.owner)만 한다. 봇은 제안만 한다(화면이 막는다).
-- p_items(노트, 할 일 같은 프로젝트 밖 항목) 마다 별 p_from 에 이은 영역 연결을 떼고, p_to 가 있으면 그 별에 붙인다(옮기기).
-- p_deep 이면 p_from 마다 그 아래 별까지 뗀다(별 판: 큰 별 판에는 아래 별 노트도 보여서). 항목 화면은 고른 별만 뗀다.
-- p_to 가 뗄 범위 안이면(큰 별에서 그 아래 별로) 그 연결은 두고 나머지만 뗀다.
-- 떼지 못하는 항목은 건너뛰고 skipped 에 남긴다: not_linked(영역 연결이 아니라 프로젝트로 붙음), already_there(옮길 별에만 있음).
-- 할 것이 하나도 없으면 nothing_to_fix 로 거절한다(빈 묶음을 남기지 않게).
-- 고치기 하나는 묶음(core.change_sets) 하나다(core.set_assign 이 engram.owner_set 의 묶음에 넣는다). 그래서 알림과 묶음 화면의
-- 되돌리기(core.set_revert)로 통째로 되돌린다: 붙인 연결을 떼고, 뗀 연결은 처음 붙인 묶음 것으로 다시 붙인다.
-- 봇 묶음과 엉키지 않는다: 봇이 붙인 연결을 사람이 뗀 뒤 그 봇 묶음을 되돌리면 이미 없는 연결은 건너뛰고, 사람이 붙인 연결은
-- 봇 묶음 것이 아니라 그대로 남는다.
CREATE OR REPLACE FUNCTION core.star_fix(p_self_host text, p_epoch integer, p_actor text, p_items bigint[], p_from bigint[], p_to bigint, p_deep boolean, p_source text)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
declare
  v_items bigint[]; v_from bigint[]; v_scope bigint[]; v_set bigint; v_to text; v_names text; v_word text;
  v_skip jsonb := '[]'; v_do bigint[] := '{}'; r record; v_link record; v_removed integer := 0; v_added integer := 0;
  s core.change_sets;
begin
  perform core.gate(p_self_host, p_epoch);
  if current_setting('engram.owner', true) is distinct from 'on' then raise exception 'kb_reject:not_owner'; end if;
  v_items := array(select distinct x from unnest(coalesce(p_items, '{}')) x where x is not null order by x);
  v_from := array(select distinct x from unnest(coalesce(p_from, '{}')) x where x is not null order by x);
  if cardinality(v_items) not between 1 and 200 or cardinality(v_from) not between 1 and 20 then
    raise exception 'kb_reject:invalid_change';
  end if;
  if (select count(*) from core.items where id = any (v_from) and kind = 'project' and subkind = 'area') <> cardinality(v_from) then
    raise exception 'kb_reject:not_found';
  end if;
  if (select count(*) from core.items where id = any (v_items)) <> cardinality(v_items) then raise exception 'kb_reject:not_found'; end if;
  if exists (select 1 from core.items where id = any (v_items) and kind = 'project') then raise exception 'kb_reject:invalid_change'; end if;
  if p_to is not null then
    select a.title into v_to from core.items a where a.id = p_to and a.kind = 'project' and a.subkind = 'area';
    if not found then raise exception 'kb_reject:not_found'; end if;
    if p_to = any (v_from) then raise exception 'kb_reject:same_star'; end if;
    if not exists (select 1 from core.items a join core.state_at('infinity') t on t.id = a.id
                    where a.id = p_to and core.stage_of(a.type, t.status) in ('계획중', '진행중')) then
      raise exception 'kb_reject:star_not_live';
    end if;
  end if;
  v_scope := case when coalesce(p_deep, false) then array(select distinct x from unnest(v_from) f, core.area_scope(f) x)
                  else v_from end;
  -- 먼저 셈을 본다. 뗄 연결이 없는 항목은 건너뛴다
  for r in select i.id, i.title,
                  exists (select 1 from core.links l where l.from_id = i.id and l.kind = 'area' and l.to_id = any (v_scope)
                            and l.to_id is distinct from p_to) as has,
                  exists (select 1 from core.links l where l.from_id = i.id and l.kind = 'area' and l.to_id = p_to) as there
             from core.items i where i.id = any (v_items) order by i.id loop
    if r.has then
      v_do := v_do || r.id;
    else
      v_skip := v_skip || jsonb_build_array(jsonb_build_object('id', r.id, 'title', r.title,
                  'why', case when r.there then 'already_there' else 'not_linked' end));
    end if;
  end loop;
  if cardinality(v_do) = 0 then raise exception 'kb_reject:nothing_to_fix'; end if;
  v_names := (select format('''%s''', a.title) from core.items a where a.id = v_from[1])
             || case when cardinality(v_from) > 1 then format(' 외 %s개', cardinality(v_from) - 1) else '' end;
  v_word := case when (select bool_and(kind = 'note') from core.items where id = any (v_do)) then '노트' else '항목' end;
  insert into core.change_sets (actor, why, source)
  values (p_actor,
          left(case when p_to is null then format('%s 떼기: %s %s개', v_names, v_word, cardinality(v_do))
                    else format('%s 떼고 ''%s'' 붙이기: %s %s개', v_names, v_to, v_word, cardinality(v_do)) end, 500),
          left(coalesce(nullif(btrim(p_source), ''), '별 고치기'), 200))
  returning id into v_set;
  perform set_config('engram.owner_set', v_set::text, true);
  for v_link in select x.id from core.links x where x.from_id = any (v_do) and x.kind = 'area' and x.to_id = any (v_scope)
              and x.to_id is distinct from p_to order by x.id loop
    perform core.remove_link(p_self_host, p_epoch, p_actor, v_link.id, null);
    v_removed := v_removed + 1;
  end loop;
  if p_to is not null then
    for r in select x from unnest(v_do) x order by x loop
      if not exists (select 1 from core.links where from_id = r.x and to_id = p_to and kind = 'area') then
        perform core.add_link(p_self_host, p_epoch, p_actor, r.x, p_to, 'area', '{}', null);
        v_added := v_added + 1;
      end if;
    end loop;
  end if;
  perform set_config('engram.owner_set', '', true);
  select * into s from core.change_sets where id = v_set;
  return jsonb_build_object('set', core.set_head(to_jsonb(s)), 'items', cardinality(v_do), 'removed', v_removed, 'added', v_added,
                            'skipped', v_skip,
                            'from', (select jsonb_agg(jsonb_build_object('id', a.id, 'name', a.title) order by a.id)
                                       from core.items a where a.id = any (v_from)),
                            'to', case when p_to is null then null else jsonb_build_object('id', p_to, 'name', v_to) end);
end $function$;
