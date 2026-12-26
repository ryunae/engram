-- 별 나누기(2026-12-26, 사용자 결정: 별은 사람이 언제든 나눈다. 봇은 나누기를 제안만 한다). 주인 쓰기(engram.owner)만 한다.
-- 맨 위 별(core.star_top) p_star 의 아래 별 밖 노트 가운데 p_pick(core.star_pick: 번호·틀·태그)에 맞는 것을 아래 별 p_name 에 붙인다.
-- 그 이름의 아래 별이 있으면 거기에 넣고(보관한 것이면 다시 살린다), 없으면 영역을 새로 만들어 p_star 밑에 둔다. 이름표는
-- 프로젝트·영역·사람이 같이 쓰므로 다른 곳이 쓰는 이름이면 alias_taken 이다. 큰 별에 붙은 연결은 떼지 않는다(아래 별에 있으면 아래 별 밖에서 빠진다).
-- 떼지 않는 까닭: 봇 묶음(core.set_revert)이 붙인 큰 별 연결을 나중에 되돌려도 노트가 사람이 나눈 아래 별에 남고,
-- 나누기를 되돌려도 봇이 붙였다 되돌린 연결을 되살리지 않는다.
-- 나누기 하나는 묶음(core.change_sets) 하나다(주인 쓰기라도 core.set_assign 이 engram.owner_set 의 묶음에 넣는다). 그래서 묶음
-- 화면과 core.set_revert 로 7일 안에 통째로 되돌린다: 붙인 연결을 떼고, 새로 만든 아래 별은 보관하고, 다시 살린 아래 별은 보관으로
-- 돌린다. 나누면 그 별의 넘기기 기록은 지운다.
-- p_source 는 묶음의 어디서(없으면 '별 나누기', 제안을 받아들였으면 '제안 <번호>')다.
CREATE OR REPLACE FUNCTION core.star_split(p_self_host text, p_epoch integer, p_actor text, p_star bigint, p_name text, p_pick jsonb, p_source text)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
declare
  v_name text := btrim(coalesce(p_name, '')); v_ids bigint[]; v_set bigint; v_to bigint; v_made boolean := false;
  v_big text; v_out jsonb; v_id bigint; v_n integer := 0; s core.change_sets; v_live boolean; v_under boolean; v_c core.items;
begin
  perform core.gate(p_self_host, p_epoch);
  if current_setting('engram.owner', true) is distinct from 'on' then raise exception 'kb_reject:not_owner'; end if;
  select title into v_big from core.items where id = p_star and kind = 'project' and subkind = 'area';
  if not found then raise exception 'kb_reject:not_found'; end if;
  if not core.star_top(p_star) then raise exception 'kb_reject:not_top_star'; end if;
  if not core.star_name_ok(v_name) then raise exception 'kb_reject:bad_star_name'; end if;
  if p_pick is null or not core.star_pick_ok(p_pick) then raise exception 'kb_reject:invalid_change'; end if;
  -- 나누는 동안 같은 별을 두 번 나누지 않게
  perform pg_advisory_xact_lock(hashtextextended('core.star_split:' || p_star, 0));
  v_ids := array(select x from core.star_pick(p_star, p_pick) x order by x);
  if cardinality(v_ids) = 0 then raise exception 'kb_reject:nothing_to_split'; end if;
  -- 같은 이름의 아래 별. 이 별 밑의 것(살아 있는 것 먼저)이나, 나누기로 만들었다가 되돌려 보관하고 떨어진 영역이다
  -- (되돌리기가 parent 연결도 떼므로). 다른 영역은 고르지 않는다: 옛 영역을 살리면 거기 붙은 노트가 딸려 온다
  select c.id, core.stage_of(c.type, t.status) in ('계획중', '진행중'),
         exists (select 1 from core.links l where l.from_id = c.id and l.to_id = p_star and l.kind = 'parent')
    into v_to, v_live, v_under
    from core.items c join core.state_at('infinity') t on t.id = c.id
   where c.kind = 'project' and c.subkind = 'area' and core.norm_name(c.title) = core.norm_name(v_name)
     and (exists (select 1 from core.links l where l.from_id = c.id and l.to_id = p_star and l.kind = 'parent')
          or (core.stage_of(c.type, t.status) is distinct from '계획중' and core.stage_of(c.type, t.status) is distinct from '진행중'
              and not exists (select 1 from core.links l where l.from_id = c.id and l.kind = 'parent')
              and exists (select 1 from core.documents d where d.id = c.document_id and d.source_key like 'star\_split:%')))
   order by 3 desc, 2 desc, c.id limit 1;
  insert into core.change_sets (actor, why, source)
  values (p_actor, left(format('''%s'' 나누기: ''%s'' 노트 %s개', v_big, v_name, cardinality(v_ids)), 500),
          left(coalesce(nullif(btrim(p_source), ''), '별 나누기'), 200))
  returning id into v_set;
  perform set_config('engram.owner_set', v_set::text, true);
  if v_to is not null and not v_live then
    select * into v_c from core.items where id = v_to;
    perform core.update_item(p_self_host, p_epoch, p_actor, v_c.id, v_c.version,
                             jsonb_build_object('status', (select t.value from core.type_statuses(v_c.type) t
                                                          where t.stage in ('계획중', '진행중') order by t.n limit 1)), null, null, null, 'user');
  end if;
  if v_to is not null and not v_under then
    perform core.add_link(p_self_host, p_epoch, p_actor, v_to, p_star, 'parent', '{}', null);
  end if;
  if v_to is null then
    v_out := core.create_project(p_self_host, p_epoch, p_actor, v_name, 'area', null, null, null, null, null, p_star, null, null, null, null,
                                 'star_split:' || v_set, null);
    v_to := (v_out #>> '{project,id}')::bigint;
    v_made := true;
  end if;
  foreach v_id in array v_ids loop
    perform core.add_link(p_self_host, p_epoch, p_actor, v_id, v_to, 'area', '{}', null);
    v_n := v_n + 1;
  end loop;
  perform set_config('engram.owner_set', '', true);
  update core.prefs set value = value - p_star::text, updated_at = now()
   where name = 'star_split_skip' and jsonb_typeof(value) = 'object' and value ? p_star::text;
  select * into s from core.change_sets where id = v_set;
  return jsonb_build_object('set', core.set_head(to_jsonb(s)), 'moved', v_n, 'made', v_made,
                            'star', jsonb_build_object('id', v_to, 'name', (select title from core.items where id = v_to)),
                            'parent', jsonb_build_object('id', p_star, 'name', v_big));
end $function$;
