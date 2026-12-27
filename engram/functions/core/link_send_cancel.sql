CREATE OR REPLACE FUNCTION core.link_send_cancel(p_self_host text, p_epoch integer, p_actor text, p_module text, p_id bigint)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
-- 주인이 멈춘 보내기(retry, off, stopped)를 취소한다. 다시 보내지 않을 뿐, 앞서 보낸 것이 이미 도착했을 수 있다.
-- 보내는 중이면 send_busy, 끝난 줄이면 send_closed. 취소한 노트는 다시 보낼 수 있다(rev 가 하나 커진다).
declare
  s core.link_sends;
begin
  perform core.gate(p_self_host, p_epoch);
  select * into s from core.link_sends where module = p_module and id = p_id for update;
  if not found then raise exception 'kb_reject:not_found'; end if;
  if s.state = 'sending' then raise exception 'kb_reject:send_busy'; end if;
  if s.state not in ('retry', 'off', 'stopped') then raise exception 'kb_reject:send_closed'; end if;
  update core.link_sends set state = 'cancelled', next_at = null, done_at = now() where id = s.id;
  return core.link_send_get(p_module, s.id);
end $function$;
