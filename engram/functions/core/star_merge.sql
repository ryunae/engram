-- 별 합치기(새 화면 별 판, 2026-12-27). 주인 쓰기(engram.owner)만 한다. 봇은 합치기를 제안만 한다(다음 판, 화면이 막는다).
-- 겹치는 별 둘 가운데 p_from 을 p_into 에 합친다. 무엇을 옮기는지와 거절 까닭은 core.star_merge_plan 이 정한다:
--   from 에 이은 영역 연결은 into 로 옮긴다(이미 into 에도 붙은 것은 from 연결만 뗀다). from 에 사는 옛 항목(028 앞의 project_id)은
--   사는 곳을 두고 into 영역 연결을 더한다(사는 곳을 바꾸면 노션 프로젝트 칸이 바뀐다). from 밑의 프로젝트·서랍과 살아 있는
--   아래 별은 into 밑으로 옮긴다(아래 별이 있으면 into 는 맨 위 별이어야 한다). 그 밖의 연결(출처, 관련, 글 속 언급)과 별칭은 둔다.
--   from 은 지우지 않고 보관한다(그 틀의 보관 상태). 옛 이름은 from 의 별칭으로 남고, 보관한 별 판이 into 로 안내한다.
-- 옮기지 못한 연결은(다른 쓰기가 막음) 그 연결만 from 에 두고 skipped 에 남긴다.
-- 합치기 하나는 묶음(core.change_sets) 하나다(core.set_assign 이 engram.owner_set 의 묶음에 넣는다). 묶음 화면과 알림의 되돌리기
-- (core.set_revert)로 통째로 되돌린다: into 에 붙인 연결을 떼고, 뗀 연결은 처음 붙인 묶음 것으로 다시 붙이고, from 을 살린다.
-- 봇 묶음과 엉키지 않는다: 봇이 붙인 from 연결은 사람이 옮긴 것이라 그 봇 묶음을 되돌려도 into 연결은 남고, 합치기를 먼저 되돌리면
-- 봇 연결은 다시 그 봇 묶음 것이 된다. 고정(star_pins)은 고치지 않는다: 지도가 합친 별로 따라가고 되돌리면 저절로 돌아온다.
-- 기록은 core.star_merges 한 줄이다. p_source 는 묶음의 어디서(없으면 '별 합치기')다.
CREATE OR REPLACE FUNCTION core.star_merge(p_self_host text, p_epoch integer, p_actor text, p_from bigint, p_into bigint, p_source text)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
declare
  v_plan jsonb; v_set bigint; v_from core.items; v_stop text; r record; v_err text;
  v_moved integer := 0; v_dropped integer := 0; v_added integer := 0; v_parents integer := 0; v_skip jsonb := '[]';
  s core.change_sets;
begin
  perform core.gate(p_self_host, p_epoch);
  if current_setting('engram.owner', true) is distinct from 'on' then raise exception 'kb_reject:not_owner'; end if;
  -- 연결 쓰기와 같은 잠금을 먼저 잡는다(셈과 옮기기 사이에 다른 연결 쓰기가 끼지 않게, core.add_link 가 다시 잡아도 된다)
  perform pg_advisory_xact_lock(hashtext('core.links'));
  v_plan := core.star_merge_plan(p_from, p_into, 0, null);
  if v_plan ->> 'refuse' is not null then raise exception 'kb_reject:%', v_plan ->> 'refuse'; end if;
  select * into v_from from core.items where id = p_from;
  v_stop := (select t.value from core.type_statuses(v_from.type) t where t.stage = '보관' order by t.n limit 1);
  insert into core.change_sets (actor, why, source)
  values (p_actor,
          left(format('''%s'' 합치기: ''%s''에 노트 %s개', v_from.title, v_plan #>> '{into,name}', v_plan #>> '{counts,notes}'), 500),
          left(coalesce(nullif(btrim(p_source), ''), '별 합치기'), 200))
  returning id into v_set;
  perform set_config('engram.owner_set', v_set::text, true);
  -- 영역 연결: into 에 없으면 붙이고 from 것을 뗀다
  for r in select l.id, l.from_id, l.props, i.title,
                  exists (select 1 from core.links x where x.from_id = l.from_id and x.to_id = p_into and x.kind = 'area') as there
             from core.links l join core.items i on i.id = l.from_id
            where l.kind = 'area' and l.to_id = p_from order by l.id loop
    begin
      if not r.there then
        perform core.add_link(p_self_host, p_epoch, p_actor, r.from_id, p_into, 'area', r.props, null);
        v_moved := v_moved + 1;
      else
        v_dropped := v_dropped + 1;
      end if;
      perform core.remove_link(p_self_host, p_epoch, p_actor, r.id, null);
    exception when raise_exception then
      get stacked diagnostics v_err = message_text;
      v_skip := v_skip || jsonb_build_array(jsonb_build_object('id', r.from_id, 'title', r.title,
                  'why', coalesce(substring(v_err from 'kb_reject:([a-z_]+)'), 'refused')));
    end;
  end loop;
  -- from 에 사는 옛 항목: 사는 곳은 두고 into 영역 연결을 더한다
  for r in select i.id, i.title from core.items i
            where i.project_id = p_from and i.kind <> 'project'
              and not exists (select 1 from core.links x where x.from_id = i.id and x.to_id = p_into and x.kind = 'area')
            order by i.id loop
    begin
      perform core.add_link(p_self_host, p_epoch, p_actor, r.id, p_into, 'area', '{}', null);
      v_added := v_added + 1;
    exception when raise_exception then
      get stacked diagnostics v_err = message_text;
      v_skip := v_skip || jsonb_build_array(jsonb_build_object('id', r.id, 'title', r.title,
                  'why', coalesce(substring(v_err from 'kb_reject:([a-z_]+)'), 'refused')));
    end;
  end loop;
  -- 밑의 것: 프로젝트·서랍(상태와 상관없이)과 살아 있는 아래 별을 into 밑으로. 부모는 하나라 먼저 떼고 붙인다
  for r in select l.id, l.from_id, l.props, c.title from core.links l join core.items c on c.id = l.from_id
             join core.state_at('infinity') t on t.id = c.id
            where l.to_id = p_from and l.kind = 'parent'
              and (c.subkind is distinct from 'area' or core.stage_of(c.type, t.status) in ('계획중', '진행중'))
            order by l.id loop
    begin
      perform core.remove_link(p_self_host, p_epoch, p_actor, r.id, null);
      perform core.add_link(p_self_host, p_epoch, p_actor, r.from_id, p_into, 'parent', r.props, null);
      v_parents := v_parents + 1;
    exception when raise_exception then
      get stacked diagnostics v_err = message_text;
      v_skip := v_skip || jsonb_build_array(jsonb_build_object('id', r.from_id, 'title', r.title,
                  'why', coalesce(substring(v_err from 'kb_reject:([a-z_]+)'), 'refused')));
    end;
  end loop;
  -- 판은 다시 읽는다(위의 연결 쓰기가 판을 올렸을 수 있다)
  perform core.update_item(p_self_host, p_epoch, p_actor, v_from.id, (select i.version from core.items i where i.id = p_from),
                           jsonb_build_object('status', v_stop),
                           null, null, null, 'user');
  perform set_config('engram.owner_set', '', true);
  insert into core.star_merges (set_id, from_id, to_id, plan)
  values (v_set, p_from, p_into, (v_plan -> 'counts') || jsonb_build_object('pin', v_plan -> 'pin', 'skipped', jsonb_array_length(v_skip)));
  select * into s from core.change_sets where id = v_set;
  return jsonb_build_object('set', core.set_head(to_jsonb(s)),
                            'from', jsonb_build_object('id', v_from.id, 'name', v_from.title),
                            'into', jsonb_build_object('id', p_into, 'name', v_plan #>> '{into,name}',
                                                       'parent', case when (v_plan #>> '{into,parent,live}')::boolean
                                                                      then (v_plan #> '{into,parent}') - 'live' end),
                            'counts', v_plan -> 'counts', 'pin', v_plan -> 'pin',
                            'moved', v_moved, 'dropped', v_dropped, 'added', v_added, 'parents', v_parents, 'skipped', v_skip);
end $function$;
