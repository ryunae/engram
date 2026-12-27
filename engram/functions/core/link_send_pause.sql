CREATE OR REPLACE FUNCTION core.link_send_pause(p_self_host text, p_epoch integer, p_module text)
 RETURNS integer
 LANGUAGE plpgsql
AS $function$
-- 기다리는 보내기(retry)와 오래 멈춘 보내는 중(sending, 5분 넘음)을 off 로 돌린다. 연결이 닫혔거나, 주인이 누른 뒤에
-- 연결을 바꿨으면(끄고 다시 켬) 그렇다. off 는 저절로 나가지 않고 주인이 「보낼 글 확인」에서 다시 눌러야 나간다.
-- 돌린 줄 수를 돌려준다. 스위치를 바꾼 뒤(API)와 뒤에서 보내기 전(core.link_send_take)에 부른다.
declare
  sw   jsonb;
  v_on boolean;
  v_at timestamptz;
  n    integer;
begin
  perform core.gate(p_self_host, p_epoch);
  sw := core.module_switch(p_module);
  v_on := coalesce((sw ->> 'on')::boolean, false);
  v_at := (sw ->> 'at')::timestamptz;
  update core.link_sends
     set state = 'off', next_at = null
   where module = p_module
     and (state = 'retry' or (state = 'sending' and tried_at < now() - interval '5 minutes'))
     and (not v_on or pressed_at < v_at);
  get diagnostics n = row_count;
  return n;
end $function$;
