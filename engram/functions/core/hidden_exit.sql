-- 바깥 문에서 가려진 글(core.area_hidden, 가릴 태그 「민감」)을 밖으로 빼는 것은 주인만 한다(작업판 8188).
-- 영역·프로젝트 항목의 민감과 그 연결은 core.memory_confirm 이 지킨다. 여기는 그 안에 든 할 일·노트·일정 쪽이다:
-- 봇이 가린 영역의 글에서 영역 연결을 떼거나 프로젝트를 바꾸면 그 글이 원격 todos·agenda·find·item·brief 에 나왔다.
-- 주인인지는 core.memory_confirm 과 같이 engram.owner 로 본다. 쓰기 길을 가리지 않게 트리거로 돈다(API 밖 SQL 도 같다).
-- 바꾼 뒤(after 트리거)에 그 글이 안 가려져 있고, 이번에 바꾼 것이 가리던 것이면 거절한다(403 not_owner):
--   항목: 자신의 민감 떼기, 가려진 프로젝트·영역에서 project_id 를 다른 데로 바꾸기.
--         가려진 영역 항목을 영역 아닌 것으로 바꾸기(거기 area 로 붙은 글이 core.areas_of 에서 빠진다).
--   연결: 가려진 영역으로 가는 area·parent 떼기. 지우기(purge)가 함께 지우는 연결은 막지 않는다.
-- 다른 것으로 여전히 가려져 있으면(민감이 남았거나 다른 가린 영역에도 붙었으면) 누구나 한다. 가리는 방향(가린 영역에 넣기,
-- 민감 붙이기)과 가려지지 않은 영역·프로젝트 사이의 옮기기도 누구나 한다.
-- 「가리던 것인가」는 그 영역·프로젝트 자신이 가려졌는지로 본다. 영역이 세 단계 이상 겹치면 글보다 넓게 잡혀 더 막는 쪽이다.
CREATE OR REPLACE FUNCTION core.hidden_exit()
 RETURNS trigger
 LANGUAGE plpgsql
AS $function$
declare
  v_hide constant text[] := array['민감'];
begin
  if current_setting('engram.owner', true) = 'on' then return null; end if;
  if tg_table_name = 'links' then
    if current_setting('engram.purge', true) is distinct from txid_current()::text
       and exists (select 1 from core.items a where a.id = old.to_id and a.subkind = 'area')
       and core.area_hidden(old.to_id, v_hide)
       and exists (select 1 from core.items i where i.id = old.from_id)
       and not core.area_hidden(old.from_id, v_hide) then
      raise exception 'kb_reject:not_owner';
    end if;
    return null;
  end if;
  if old.subkind = 'area' and new.subkind is distinct from 'area' and core.area_hidden(new.id, v_hide) then
    raise exception 'kb_reject:not_owner';
  end if;
  if (('민감' = any (old.tags) and not '민감' = any (new.tags))
      or (new.project_id is distinct from old.project_id and core.area_hidden(old.project_id, v_hide)))
     and not core.area_hidden(new.id, v_hide) then
    raise exception 'kb_reject:not_owner';
  end if;
  return null;
end $function$;

drop trigger if exists hidden_exit on core.items;
create trigger hidden_exit after update of tags, project_id, subkind on core.items
  for each row when (old.tags is distinct from new.tags or old.project_id is distinct from new.project_id
                     or old.subkind is distinct from new.subkind)
  execute function core.hidden_exit ();
drop trigger if exists hidden_exit on core.links;
create trigger hidden_exit after delete on core.links
  for each row when (old.kind in ('area', 'parent')) execute function core.hidden_exit ();
