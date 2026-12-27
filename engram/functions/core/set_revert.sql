-- 봇 묶음 되돌리기(마이그레이션 117). 주인은 아무 묶음이나, 봇은 제 묶음만 한다(p_owner). 끝난 뒤 7일이 지난 묶음은 못 한다.
-- 항목: 묶음이 만든 항목은 그만둠으로 둔다(그 뒤 다른 쓰기가 손댔으면 둔다). 프로젝트·영역·사람·장소에는 그만둠이 없어
--       그 틀의 보관 단계 상태로 둔다(보관 단계가 없는 틀이면 두고 kept 에 남긴다). 고친 항목은 묶음이 바꾼 칸마다 묶음 앞의 값으로 돌린다.
--       그 뒤 다른 쓰기가 같은 칸을 고쳤으면 그 칸은 두고 지금 값과 묶음 앞의 값을 kept 에 남긴다(사람이 두 값을 견준다).
--       「손댔다」는 지금 값으로 본다(2026-12-26 별 고치기): 다른 쓰기가 고쳤다가 되돌려 지금 값이 묶음이 남긴 값과 같으면
--       손대지 않은 것이다. 그래야 사람이 바꾼 이름을 되돌린 뒤 봇 묶음을 되돌려도 봇이 바꾼 이름이 남지 않는다.
--       만든 영역은 다른 쓰기가 붙인 영역 연결이 남아 있어도 둔다(linked_after: 사람이 그 별로 옮긴 노트가 보관된 별에 남지 않게).
-- 연결: 늦은 것부터 거꾸로 푼다. 더한 연결은 아직 있으면 떼고, 뗀 연결은 같은 연결이 없으면 다시 붙인다.
--       다시 붙인 줄은 그 연결을 처음 붙인 묶음 것으로 적는다(engram.set_back, core.set_assign). 그 묶음이 이미 되돌렸으면
--       다시 붙이지 않고 kept 에 set_reverted 로 남기고, 이 묶음이 붙였다 뗀 것이면 그냥 둔다.
-- 별칭: 제목을 되돌린 프로젝트에서, 묶음 동안 그 이름표가 더한 별칭(이름을 바꾸면 새 이름이 별칭으로 붙는다)을 뗀다.
--       별칭 기록에는 묶음 번호가 없어 이름표와 묶음의 처음·끝 시각으로 고른다. 지금 제목과 같은 별칭은 두고, 만든 항목의 별칭도 둔다.
-- 되돌리는 쓰기는 묶음에 들지 않는다(engram.set = off). 쓰기 하나가 거절되면 그것만 kept 에 남기고 나머지는 한다.
-- 만든 묶음을 이미 되돌린 항목(그때 이 묶음이 고친 칸 때문에 남겼다)은 이 묶음을 되돌려도 상태를 살리지 않고 그만둠, 보관으로 둔다
-- (2026-12-27 별 합치기: 봇이 만든 별을 합치고 그 봇 묶음을 먼저 되돌린 뒤 합치기를 되돌려도 빈 별이 살아나지 않게. 연결의 set_reverted 와 같다).
-- 별 합치기(core.star_merges)는 그 뒤에 합쳐 넣은 별을 또 합친 것이 남아 있으면 그것을 먼저 되돌려야 한다(merge_later).
CREATE OR REPLACE FUNCTION core.set_revert(p_self_host text, p_epoch integer, p_actor text, p_set bigint, p_owner boolean)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
declare
  v_keep_days constant interval := interval '7 days';
  s core.change_sets; it core.items; r record; e record; f text;
  v_kept jsonb := '[]'; v_restore jsonb; v_now jsonb; v_before jsonb; v_status text;
  v_items integer := 0; v_links integer := 0; v_aliases integer := 0; v_err text; v_last integer; v_first integer;
  v_stop text; v_renamed bigint[] := '{}'; v_end jsonb; v_origin bigint; v_gone boolean; v_why text; v_maker_gone boolean;
begin
  perform core.gate(p_self_host, p_epoch);
  perform set_config('TimeZone', core.tz(), true);
  select * into s from core.change_sets where id = p_set for update;
  if not found then raise exception 'kb_reject:not_found'; end if;
  if not p_owner and s.actor <> p_actor then raise exception 'kb_reject:not_owner'; end if;
  if s.reverted_at is not null then raise exception 'kb_reject:set_reverted'; end if;
  if s.last_at < now() - v_keep_days then raise exception 'kb_reject:set_too_old'; end if;
  -- 122 앞의 DB 에 함수 파일만 깔아도 되게 표가 있을 때만 본다(plpgsql 은 그 문장을 돌릴 때 표를 찾는다)
  if to_regclass('core.star_merges') is not null then
    if exists (select 1 from core.star_merges m join core.star_merges l on l.from_id = m.to_id and l.set_id > m.set_id
                 join core.change_sets c on c.id = l.set_id and c.reverted_at is null
                where m.set_id = p_set) then
      raise exception 'kb_reject:merge_later';
    end if;
  end if;
  perform set_config('engram.set', 'off', true);

  for e in select * from core.link_events where set_id = p_set order by received_at desc, link_id desc, op desc loop
    begin
      if e.op = 'add' and exists (select 1 from core.links where id = e.link_id) then
        perform core.remove_link(p_self_host, p_epoch, p_actor, e.link_id, null);
        v_links := v_links + 1;
      elsif e.op = 'remove' and not exists (select 1 from core.links l where l.from_id = e.from_id and l.to_id = e.to_id and l.kind = e.kind) then
        select a.set_id, c.reverted_at is not null into v_origin, v_gone
          from core.link_events a left join core.change_sets c on c.id = a.set_id
         where a.link_id = e.link_id and a.op = 'add';
        if v_origin = p_set then
          null;
        elsif v_gone then
          v_kept := v_kept || jsonb_build_array(jsonb_build_object('link_id', e.link_id, 'from_id', e.from_id, 'to_id', e.to_id,
                      'kind', e.kind, 'op', e.op, 'set', v_origin, 'why', 'set_reverted'));
        else
          perform set_config('engram.set_back', coalesce(v_origin::text, ''), true);
          perform core.add_link(p_self_host, p_epoch, p_actor, e.from_id, e.to_id, e.kind, e.props, null);
          perform set_config('engram.set_back', '', true);
          v_links := v_links + 1;
        end if;
      end if;
    exception when raise_exception then
      get stacked diagnostics v_err = message_text;
      perform set_config('engram.set_back', '', true);
      v_kept := v_kept || jsonb_build_array(jsonb_build_object('link_id', e.link_id, 'from_id', e.from_id, 'to_id', e.to_id,
                  'kind', e.kind, 'op', e.op, 'why', coalesce(substring(v_err from 'kb_reject:([a-z_]+)'), 'refused')));
    end;
  end loop;

  for r in select x.item_id, min(x.version) as first_v from core.item_events x where x.set_id = p_set group by x.item_id order by x.item_id loop
    select * into it from core.items where id = r.item_id;
    if not found then continue; end if;
    select a.status into v_status from core.state_at('infinity') a where a.id = r.item_id;
    v_restore := '{}';
    if r.first_v = 1 then
      -- 묶음이 만든 항목. 다른 쓰기가 남긴 칸이 있거나(지금 값이 이 묶음이 마지막으로 적은 값과 다르다), 다른 쓰기가 붙인
      -- 영역 연결이 남아 있으면 사람이 받아들인 것으로 보고 둔다
      v_why := case
        when exists (
          select 1 from (select distinct k from core.item_events x, jsonb_object_keys(x.changes) k
                          where x.item_id = r.item_id and x.set_id is distinct from p_set) o
           where (select x.changes -> o.k from core.item_events x where x.item_id = r.item_id and x.changes ? o.k
                   order by x.version desc limit 1)
                 is distinct from coalesce((select x.changes -> o.k from core.item_events x
                                             where x.item_id = r.item_id and x.set_id = p_set and x.changes ? o.k
                                             order by x.version desc limit 1),
                                           case o.k when 'props' then '{}'::jsonb when 'tags' then '[]'::jsonb else 'null'::jsonb end))
          then 'changed_after'
        when exists (select 1 from core.links l join core.link_events a on a.link_id = l.id and a.op = 'add'
                      where l.to_id = r.item_id and l.kind = 'area' and a.set_id is distinct from p_set)
          then 'linked_after' end;
      if v_why is not null then
        v_kept := v_kept || jsonb_build_array(jsonb_build_object('item_id', it.id, 'title', it.title, 'kind', it.kind,
                    'field', 'made', 'why', v_why));
      else
        v_stop := case when it.kind = 'project'
                    then (select t.value from core.type_statuses(it.type) t where t.stage = '보관' order by t.n limit 1)
                    else 'cancelled' end;
        if v_stop is null then
          v_kept := v_kept || jsonb_build_array(jsonb_build_object('item_id', it.id, 'title', it.title, 'kind', it.kind,
                      'field', 'made', 'why', 'no_shelf'));
        elsif v_status is distinct from v_stop then
          v_restore := jsonb_build_object('status', v_stop);
        end if;
      end if;
    else
      -- 이 항목을 만든 묶음을 이미 되돌렸나(그때 이 묶음이 고친 칸 때문에 남겼다). 다른 쓰기가 붙인 영역 연결이 (연결을 먼저 푼 뒤에도)
      -- 남아 있으면 사람이 받아들인 별이라 살린다(만든 항목의 linked_after 와 같다)
      select x.set_id, c.reverted_at is not null into v_origin, v_maker_gone
        from core.item_events x join core.change_sets c on c.id = x.set_id where x.item_id = r.item_id and x.version = 1;
      v_maker_gone := coalesce(v_maker_gone, false)
        and not exists (select 1 from core.links l join core.link_events a on a.link_id = l.id and a.op = 'add'
                         where l.to_id = r.item_id and l.kind = 'area' and a.set_id is distinct from v_origin);
      for f in select distinct k from core.item_events x, jsonb_object_keys(x.changes) k
                where x.item_id = r.item_id and x.set_id = p_set order by k loop
        select min(x.version), max(x.version) into v_first, v_last from core.item_events x
         where x.item_id = r.item_id and x.set_id = p_set and x.changes ? f;
        select x.changes -> f into v_before from core.item_events x
         where x.item_id = r.item_id and x.version < v_first and x.changes ? f order by x.version desc limit 1;
        if f = 'props' then v_before := coalesce(v_before, '{}'); elsif f = 'tags' then v_before := coalesce(v_before, '[]'); end if;
        v_before := coalesce(v_before, 'null');
        -- 만든 묶음을 되돌린 항목은 살리지 않는다: 상태는 그 묶음의 되돌리기가 두려던 그만둠, 보관으로
        if f = 'status' and v_maker_gone then
          v_stop := case when it.kind = 'project'
                      then (select t.value from core.type_statuses(it.type) t where t.stage = '보관' order by t.n limit 1)
                      else 'cancelled' end;
          if v_stop is not null then v_before := to_jsonb(v_stop); end if;
        end if;
        select x.changes -> f into v_now from core.item_events x
         where x.item_id = r.item_id and x.changes ? f order by x.version desc limit 1;
        select x.changes -> f into v_end from core.item_events x where x.item_id = r.item_id and x.version = v_last;
        if v_now is distinct from v_end then
          -- 본문은 길어서 두 값을 싣지 않는다(항목 화면에서 본다)
          v_kept := v_kept || jsonb_build_array(jsonb_build_object('item_id', it.id, 'title', it.title, 'kind', it.kind,
                      'field', f, 'now', case when f = 'body' then null else v_now end,
                      'before', case when f = 'body' then null else v_before end, 'why', 'changed_after'));
        elsif v_now is distinct from v_before then
          v_restore := v_restore || jsonb_build_object(f, v_before);
        end if;
      end loop;
    end if;
    if v_restore <> '{}' then
      begin
        perform core.update_item(p_self_host, p_epoch, p_actor, it.id, it.version, v_restore, null, null, null);
        v_items := v_items + 1;
        if it.kind = 'project' and v_restore ? 'title' then v_renamed := v_renamed || it.id; end if;
      exception when raise_exception then
        get stacked diagnostics v_err = message_text;
        v_kept := v_kept || jsonb_build_array(jsonb_build_object('item_id', it.id, 'title', it.title, 'kind', it.kind,
                    'field', '*', 'why', coalesce(substring(v_err from 'kb_reject:([a-z_]+)'), 'refused')));
      end;
    end if;
  end loop;

  for r in select distinct a.item_id, l.alias, i.title from core.alias_events a
             join core.aliases l on l.item_id = a.item_id and core.norm_name(l.alias) = core.norm_name(a.alias)
             join core.items i on i.id = a.item_id
            where a.op = 'add' and a.actor = s.actor and a.item_id = any (v_renamed)
              and a.received_at between s.started_at and s.last_at
              and core.norm_name(l.alias) <> core.norm_name(i.title) loop
    begin
      perform core.remove_alias(p_self_host, p_epoch, p_actor, r.item_id, r.alias);
      v_aliases := v_aliases + 1;
    exception when raise_exception then
      get stacked diagnostics v_err = message_text;
      v_kept := v_kept || jsonb_build_array(jsonb_build_object('item_id', r.item_id, 'title', r.title, 'kind', 'project',
                  'field', '*', 'alias', r.alias, 'why', coalesce(substring(v_err from 'kb_reject:([a-z_]+)'), 'refused')));
    end;
  end loop;

  update core.change_sets set reverted_at = now(), reverted_by = p_actor, kept = v_kept where id = p_set returning * into s;
  return jsonb_build_object('set', core.set_head(to_jsonb(s)), 'items', v_items, 'links', v_links, 'aliases', v_aliases, 'kept', v_kept);
end $function$;
