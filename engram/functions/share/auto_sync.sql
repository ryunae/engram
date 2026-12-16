-- 「자동 반영」을 켠 읽는 링크의 사본을 노트 저장 때 다시 뜬다. 항목의 판이 오를 때마다 core.item_events 에 한 줄이 들어가고 그 뒤에 돈다
-- (core.items 가 이미 바뀌었고 휴지통 상태도 보이는 때다). 저장 길(API·CLI·MCP·봇·표에 넣기)을 가리지 않는다. core 함수는 share 를 부르지 않는다.
-- 노트가 「민감」 태그를 달았거나 휴지통(cancelled)으로 갔으면 사본을 뜨지 않고 그 노트의 자동 반영을 끈다.
-- 링크는 막지 않아 마지막 사본이 그대로 보인다. 다시 켜기는 소유자가 직접 한다(태그를 떼도 저절로 다시 나가지 않는다).
-- 사본 뜨기가 실패해도(그림 50장 넘음 등) 노트 저장은 성공한다. 사본은 옛 것 그대로고(목록의 stale), 다음 저장 때 다시 해 본다.
-- 노트의 틀은 만든 뒤 바뀌지 않아(core.normalize 가 type 변경을 프로젝트에만 받는다) 원고 글이 되는 경우는 없다.
-- 자동 반영을 켠 링크가 없는 항목은 색인(share.links item_id) 한 번 보고 끝난다.
CREATE OR REPLACE FUNCTION share.auto_sync()
 RETURNS trigger
 LANGUAGE plpgsql
AS $function$
declare
  it      core.items;
  v_stop  boolean;
  l       record;
begin
  if not exists (select 1 from share.links where item_id = new.item_id and auto) then return null; end if;
  select * into it from core.items where id = new.item_id;
  if not found then return null; end if;
  v_stop := '민감' = any (it.tags)
            or coalesce((select a.status from core.state_at('infinity') a where a.id = it.id) = 'cancelled', false);
  for l in select id, expires_at <= now() as expired from share.links where item_id = it.id and auto for update loop
    if v_stop then
      update share.links set auto = false where id = l.id;
    elsif l.expired is not true then
      begin
        perform share.snap(l.id, it.id);
        update share.links set refreshed_at = now() where id = l.id;
      exception when others then
        null;
      end;
    end if;
  end loop;
  return null;
end $function$;

drop trigger if exists auto_sync on core.item_events;
-- 102 전의 DB 에 함수만 깔 때(올리는 도중, 되돌리기)는 share.links.auto 가 없다. 그때 걸면 모든 저장이 실패하니 칸이 있을 때만 건다.
do $do$
begin
  if exists (select 1 from pg_attribute where attrelid = 'share.links'::regclass and attname = 'auto' and not attisdropped) then
    create trigger auto_sync after insert on core.item_events for each row execute function share.auto_sync ();
  end if;
end $do$;
