-- 기억(틀 「기억」)의 확인은 주인만 한다(2026-12-19). 판정은 여기 하나다. 쓰기 길(PUT /item, 접수, 태그 바꾸기·합치기,
-- 연결, 앞으로 생길 길)을 가리지 않고 core.items 와 core.links 의 트리거로 돈다.
-- 주인인지는 API 가 owner 범위 토큰의 쓰기에서만 켜는 engram.owner 로 본다(트랜잭션 안에서만 산다). 안 켰으면 주인이 아니다.
-- 항목: 확인된 기억(틀 기억, 확인필요 없음)이 새로 생기거나 그쪽으로 바뀌는 것, 기억 제안에서 확인필요를 떼는 것을 거절한다.
--   이미 확인된 기억을 고치는 것과 기억에서 빼는 것(지식 떼기, 휴지통)은 막지 않는다.
-- 연결: supersedes 는 가리키는 쪽(from)이 확인필요가 붙은 제안일 때만 주인 아닌 쓰기가 걸고 뗀다. 확인된 쪽에서 나간
--   supersedes 는 옛 기억을 다른 봇에게서 가린다(core.memory_hidden). 지우기(purge)가 함께 지우는 연결은 막지 않는다.
CREATE OR REPLACE FUNCTION core.memory_confirm()
 RETURNS trigger
 LANGUAGE plpgsql
AS $function$
begin
  if current_setting('engram.owner', true) = 'on' then
    return case when tg_op = 'DELETE' then old else new end;
  end if;
  if tg_table_name = 'items' then
    if (new.type = '기억' and not '확인필요' = any (new.tags)
        and (tg_op = 'INSERT' or old.type is distinct from '기억' or '확인필요' = any (old.tags)))
       or (tg_op = 'UPDATE' and old.type = '기억' and '확인필요' = any (old.tags) and not '확인필요' = any (new.tags)) then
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
create trigger memory_confirm before insert or update of type, tags on core.items
  for each row execute function core.memory_confirm ();
drop trigger if exists memory_confirm_add on core.links;
create trigger memory_confirm_add before insert on core.links
  for each row when (new.kind = 'supersedes') execute function core.memory_confirm ();
drop trigger if exists memory_confirm_remove on core.links;
create trigger memory_confirm_remove before delete on core.links
  for each row when (old.kind = 'supersedes') execute function core.memory_confirm ();
