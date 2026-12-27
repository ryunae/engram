CREATE OR REPLACE FUNCTION core.link_send_again(p_self_host text, p_epoch integer, p_actor text, p_module text, p_id bigint,
                                                p_hide text[])
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
-- 주인이 「보낼 글 확인」에서 멈춘 보내기(retry, off, stopped)를 다시 누른다. 같은 글, 같은 메시지 id 로 다시 보낸다
-- (받는 쪽이 이미 받았으면 same 으로 답한다). 연결이 열려 있어야 하고(link_off), 노트가 남아 있어야 하며(not_found),
-- 그 사이 가릴 태그나 가린 영역이 붙었으면 막는다(link_sensitive). 보내는 중이면 send_busy, 끝난 줄이면 send_closed.
-- 누른 때(pressed_at)를 지금으로, 기다림 수를 1 로 되돌린다.
declare
  s  core.link_sends;
  it core.items;
begin
  perform core.gate(p_self_host, p_epoch);
  select * into s from core.link_sends where module = p_module and id = p_id for update;
  if not found then raise exception 'kb_reject:not_found'; end if;
  if s.state = 'sending' then raise exception 'kb_reject:send_busy'; end if;
  if s.state not in ('retry', 'off', 'stopped') then raise exception 'kb_reject:send_closed'; end if;
  if not coalesce((core.module_switch(p_module) ->> 'on')::boolean, false) then raise exception 'kb_reject:link_off'; end if;
  select * into it from core.items where id = s.item_id for key share;
  if not found then raise exception 'kb_reject:not_found'; end if;
  if (it.tags && p_hide) or core.area_hidden(it.id, p_hide) then raise exception 'kb_reject:link_sensitive'; end if;
  update core.link_sends
     set state = 'sending', tries = 1, pressed_at = now(), tried_at = now(), next_at = null,
         status = null, error = null, detail = null
   where id = s.id;
  return core.link_send_get(p_module, s.id);
end $function$;
