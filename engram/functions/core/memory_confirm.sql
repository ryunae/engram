-- 기억(틀 「기억」)의 확인은 주인만 한다(2026-12-19). 판정은 여기 하나다. 쓰기 길(PUT /item, 접수, 태그 바꾸기·합치기,
-- 연결, 앞으로 생길 길)을 가리지 않고 core.items·core.links·core.item_events 의 트리거로 돈다.
-- 주인인지는 API 가 owner 범위 토큰의 쓰기에서만 켜는 engram.owner 로 본다(트랜잭션 안에서만 산다). 안 켰으면 주인이 아니다.
-- 항목: 확인된 기억(틀 기억, 확인필요 없음)이 새로 생기거나 그쪽으로 바뀌는 것, 기억 제안에서 확인필요를 떼는 것을 거절한다.
--   확인된 기억은 주인 아닌 쓰기가 바꾸지도 없애지도 못한다(작업판 7940): 제목·본문·칸(props)·틀 바꾸기, 지식 떼기,
--   확인필요·바깥에서 받음 붙이기(core.memory_hidden 으로 숨기기). 봇은 고칠 것이 있으면 새 제안을 남기고 supersedes 로 건다.
--   그 밖의 태그(민감 포함)·고정은 된다. 규칙 노트(설정 brief_rules 가 가리키는 노트)도 제목·본문·칸·틀은 주인만 바꾼다.
-- 변경 기록: 상태(status)는 core.items 가 아니라 변경 기록에만 간다. 확인된 기억과 규칙 노트의 상태 바꾸기(휴지통 넣기·꺼내기)는
--   주인만 한다. 기록 비우기(clear_history)가 다시 넣는 줄은 지우기 표시(engram.purge)로 지난다.
-- 연결: supersedes 는 가리키는 쪽(from)이 확인필요가 붙은 제안일 때만 주인 아닌 쓰기가 걸고 뗀다. 확인된 쪽에서 나간
--   supersedes 는 옛 기억을 다른 봇에게서 가린다(core.memory_hidden). 지우기(purge)가 함께 지우는 연결은 막지 않는다.
CREATE OR REPLACE FUNCTION core.memory_confirm()
 RETURNS trigger
 LANGUAGE plpgsql
AS $function$
declare
  v_rules bigint := (select (p.value #>> '{}')::bigint from core.prefs p where p.name = 'brief_rules' and jsonb_typeof(p.value) = 'number');
begin
  if current_setting('engram.owner', true) = 'on' then
    return case when tg_op = 'DELETE' then old else new end;
  end if;
  if tg_table_name = 'items' then
    if (new.type = '기억' and not '확인필요' = any (new.tags)
        and (tg_op = 'INSERT' or old.type is distinct from '기억' or '확인필요' = any (old.tags)))
       or (tg_op = 'UPDATE' and old.type = '기억' and '확인필요' = any (old.tags) and not '확인필요' = any (new.tags))
       or (tg_op = 'UPDATE' and old.type = '기억' and not '확인필요' = any (old.tags)
           and ((new.title, new.body, new.props, new.type) is distinct from (old.title, old.body, old.props, old.type)
                or ('지식' = any (old.tags) and not '지식' = any (new.tags))
                or (new.tags && '{확인필요,바깥에서 받음}'::text[] and not old.tags && '{확인필요,바깥에서 받음}'::text[])))
       or (tg_op = 'UPDATE' and old.id = v_rules
           and (new.title, new.body, new.props, new.type) is distinct from (old.title, old.body, old.props, old.type)) then
      raise exception 'kb_reject:memory_owner_only';
    end if;
    return new;
  end if;
  if tg_table_name = 'item_events' then
    if current_setting('engram.purge', true) is distinct from txid_current()::text
       and exists (select 1 from core.items i
                    where i.id = new.item_id and (i.id = v_rules or (i.type = '기억' and not '확인필요' = any (i.tags)))) then
      raise exception 'kb_reject:memory_owner_only';
    end if;
    return new;
  end if;
  if tg_op = 'DELETE' then
    if current_setting('engram.purge', true) = txid_current()::text then return old; end if;
    if not exists (select 1 from core.items i where i.id = old.from_id and '확인필요' = any (i.tags)) then
      raise exception 'kb_reject:memory_owner_only';
    end if;
    return old;
  end if;
  if not exists (select 1 from core.items i where i.id = new.from_id and '확인필요' = any (i.tags)) then
    raise exception 'kb_reject:memory_owner_only';
  end if;
  return new;
end $function$;

drop trigger if exists memory_confirm on core.items;
create trigger memory_confirm before insert or update of type, tags, title, body, props on core.items
  for each row execute function core.memory_confirm ();
drop trigger if exists memory_confirm_add on core.links;
create trigger memory_confirm_add before insert on core.links
  for each row when (new.kind = 'supersedes') execute function core.memory_confirm ();
drop trigger if exists memory_confirm_remove on core.links;
create trigger memory_confirm_remove before delete on core.links
  for each row when (old.kind = 'supersedes') execute function core.memory_confirm ();
drop trigger if exists memory_confirm_status on core.item_events;
create trigger memory_confirm_status before insert on core.item_events
  for each row when (new.changes ? 'status') execute function core.memory_confirm ();
