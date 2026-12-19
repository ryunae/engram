-- 기억(틀 「기억」)의 확인은 주인만 한다(2026-12-19). 판정은 여기 하나다. 쓰기 길(PUT /item, 접수, 태그 바꾸기·합치기,
-- 연결, 앞으로 생길 길)을 가리지 않고 core.items·core.links·core.item_events 의 트리거로 돈다.
-- 주인인지는 API 가 owner 범위 토큰의 쓰기에서만 켜는 engram.owner 로 본다(트랜잭션 안에서만 산다). 안 켰으면 주인이 아니다.
-- 항목: 확인된 기억(틀 기억, 확인필요 없음)이 새로 생기거나 그쪽으로 바뀌는 것, 기억 제안에서 확인필요를 떼는 것을 거절한다.
--   확인된 기억은 주인 아닌 쓰기가 바꾸지도 없애지도 못한다(작업판 7940): 제목·본문·칸(props)·틀 바꾸기, 지식 떼기,
--   확인필요·바깥에서 받음 붙이기(core.memory_hidden 으로 숨기기). 봇은 고칠 것이 있으면 새 제안을 남기고 supersedes 로 건다.
--   어디에 보이는지도 주인만 바꾼다(작업판 8137): 민감 붙이기·떼기(바깥 문에서 가린다, core.area_hidden), 프로젝트 바꾸기.
--   그 밖의 태그는 된다. 규칙 노트(설정 brief_rules 가 가리키는 노트)도 제목·본문·칸·틀·프로젝트·민감은 주인만 바꾼다.
--   영역과 프로젝트 항목(사람·장소는 뺀다)의 민감 붙이기·떼기도 주인만 한다. 붙이면 그 안의 글이 모두 바깥 문에서 빠지고,
--   떼면 가린 글이 바깥으로 나간다. 확인 안 된 제안과 그 밖의 항목에는 누구나 민감을 붙인다(떼기는 core.hidden_exit).
--   칸 「고정」은 확인 안 된 제안에서도 주인만 켠다(작업판 8182). 켜 둔 제안을 주인이 그냥 수락하면 시작 안내 맨 앞에 실린다.
-- 변경 기록: 상태(status)는 core.items 가 아니라 변경 기록에만 간다. 확인된 기억과 규칙 노트의 상태 바꾸기(휴지통 넣기·꺼내기)는
--   주인만 한다. 기록 비우기(clear_history)가 다시 넣는 줄은 지우기 표시(engram.purge)로 지난다.
-- 연결: supersedes 는 가리키는 쪽(from)이 확인필요가 붙은 제안일 때만 주인 아닌 쓰기가 걸고 뗀다. 확인된 쪽에서 나간
--   supersedes 는 옛 기억을 다른 봇에게서 가린다(core.memory_hidden). 지우기(purge)가 함께 지우는 연결은 막지 않는다.
--   제안에서 나가는 supersedes 도 그 제안을 만든 이름표만 건다(작업판 8182). 남의 제안에 얹으면 주인이 그 제안을 수락할 때 옛 기억이 숨는다.
--   area·parent 는 확인된 기억과 규칙 노트에서 나가는 것을 주인만 걸고 뗀다(가린 영역으로 옮기면 바깥 문에서 빠진다).
--   영역·프로젝트 항목에서 나가는 area·parent 는 닿는 쪽이 가려져 있을 때(core.area_hidden: 그 영역이나 큰 영역에 민감) 주인만
--   걸고 뗀다(작업판 8182). 걸면 그 안의 글이 모두 바깥 문에서 빠지고, 떼면 가린 글이 바깥으로 나간다. 민감의 주인 검사와 같은 범위다.
--   가려지지 않은 영역에 프로젝트를 걸고 떼는 것, 할 일·노트를 가린 영역에 넣는 것은 누구나 한다.
--   가려진 할 일·노트·일정을 밖으로 빼는 것(영역 연결 떼기, 프로젝트 바꾸기, 민감 떼기)은 core.hidden_exit 이 주인만으로 막는다.
CREATE OR REPLACE FUNCTION core.memory_confirm()
 RETURNS trigger
 LANGUAGE plpgsql
AS $function$
declare
  v_rules bigint := (select (p.value #>> '{}')::bigint from core.prefs p where p.name = 'brief_rules' and jsonb_typeof(p.value) = 'number');
  v_from bigint; v_to bigint; v_kind text; v_by text;
begin
  if current_setting('engram.owner', true) = 'on' then
    return case when tg_op = 'DELETE' then old else new end;
  end if;
  if tg_table_name = 'items' then
    if (new.type = '기억' and not '확인필요' = any (new.tags)
        and (tg_op = 'INSERT' or old.type is distinct from '기억' or '확인필요' = any (old.tags)))
       or (tg_op = 'UPDATE' and old.type = '기억' and '확인필요' = any (old.tags) and not '확인필요' = any (new.tags))
       or (tg_op = 'UPDATE' and old.type = '기억' and not '확인필요' = any (old.tags)
           and ((new.title, new.body, new.props, new.type, new.project_id)
                  is distinct from (old.title, old.body, old.props, old.type, old.project_id)
                or ('지식' = any (old.tags) and not '지식' = any (new.tags))
                or (new.tags && '{확인필요,바깥에서 받음}'::text[] and not old.tags && '{확인필요,바깥에서 받음}'::text[])))
       or (tg_op = 'UPDATE' and old.id = v_rules
           and (new.title, new.body, new.props, new.type, new.project_id)
                 is distinct from (old.title, old.body, old.props, old.type, old.project_id))
       or (tg_op = 'UPDATE' and ('민감' = any (new.tags)) <> ('민감' = any (old.tags))
           and (old.id = v_rules or (old.type = '기억' and not '확인필요' = any (old.tags))
                or (old.kind = 'project' and old.subkind <> all (core.who_kinds()))))
       or (new.type = '기억' and new.props -> '고정' = 'true'
           and (tg_op = 'INSERT' or old.type is distinct from '기억' or old.props -> '고정' is distinct from 'true')) then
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
    v_from := old.from_id; v_to := old.to_id; v_kind := old.kind;
  else
    v_from := new.from_id; v_to := new.to_id; v_kind := new.kind; v_by := new.created_by;
  end if;
  -- v_by 는 걸 때만 있다. 떼는 쪽은 누가 떼는지 여기서 모른다.
  if (v_kind = 'supersedes'
      and not exists (select 1 from core.items i
                       where i.id = v_from and '확인필요' = any (i.tags) and (v_by is null or i.created_by = v_by)))
     or (v_kind <> 'supersedes'
         and exists (select 1 from core.items i
                      where i.id = v_from
                        and (i.id = v_rules or (i.type = '기억' and not '확인필요' = any (i.tags))
                             or (i.kind = 'project' and core.area_hidden(v_to, array['민감']))))) then
    raise exception 'kb_reject:memory_owner_only';
  end if;
  return case when tg_op = 'DELETE' then old else new end;
end $function$;

drop trigger if exists memory_confirm on core.items;
create trigger memory_confirm before insert or update of type, tags, title, body, props, project_id on core.items
  for each row execute function core.memory_confirm ();
drop trigger if exists memory_confirm_add on core.links;
create trigger memory_confirm_add before insert on core.links
  for each row when (new.kind in ('supersedes', 'area', 'parent')) execute function core.memory_confirm ();
drop trigger if exists memory_confirm_remove on core.links;
create trigger memory_confirm_remove before delete on core.links
  for each row when (old.kind in ('supersedes', 'area', 'parent')) execute function core.memory_confirm ();
drop trigger if exists memory_confirm_status on core.item_events;
create trigger memory_confirm_status before insert on core.item_events
  for each row when (new.changes ? 'status') execute function core.memory_confirm ();
