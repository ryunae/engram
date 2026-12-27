CREATE OR REPLACE FUNCTION core.link_send_done(p_self_host text, p_epoch integer, p_id bigint, p_outcome text, p_status integer,
                                               p_error text, p_detail text, p_answer text, p_url text, p_wait_s integer)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
-- 보낸 결과를 적는다(API). p_outcome:
--   done    받음. 답(p_answer: accepted, held, same, old)과 주소(p_url, API 가 등록한 주소 안의 것만 넘긴다)를 둔다.
--   retry   잠시 끊김. p_wait_s 초 뒤에 다시. 그 사이 연결이 닫혔거나 누른 뒤 연결을 바꿨으면 off.
--   stopped 받는 쪽이 거절했거나 기다림을 다 씀. 주인이 손볼 때까지 그대로.
-- sending 이 아닌 줄(이미 끝났거나 취소됨)은 고치지 않고 지금 모습을 돌려준다.
declare
  s    core.link_sends;
  sw   jsonb;
  v_on boolean;
  v_at timestamptz;
  v_er text := left(p_error, 64);
  v_de text := left(p_detail, 500);
begin
  perform core.gate(p_self_host, p_epoch);
  select * into s from core.link_sends where id = p_id for update;
  if not found then raise exception 'kb_reject:not_found'; end if;
  if s.state <> 'sending' then return core.link_send_get(s.module, s.id); end if;
  sw := core.module_switch(s.module);
  v_on := coalesce((sw ->> 'on')::boolean, false);
  v_at := (sw ->> 'at')::timestamptz;
  if p_outcome = 'done' then
    update core.link_sends
       set state = 'done', answer = case when p_answer in ('accepted', 'held', 'same', 'old') then p_answer end,
           url = case when length(p_url) <= 2000 then p_url end, status = p_status, error = null, detail = null,
           next_at = null, done_at = now()
     where id = s.id;
  elsif p_outcome = 'retry' then
    update core.link_sends
       set state = case when not v_on or s.pressed_at < v_at then 'off' else 'retry' end,
           status = p_status, error = v_er, detail = v_de,
           next_at = case when not v_on or s.pressed_at < v_at then null
                          else now() + make_interval(secs => greatest(1, coalesce(p_wait_s, 60))) end
     where id = s.id;
  elsif p_outcome = 'stopped' then
    update core.link_sends set state = 'stopped', status = p_status, error = v_er, detail = v_de, next_at = null
     where id = s.id;
  else
    raise exception 'kb_reject:bad_outcome';
  end if;
  return core.link_send_get(s.module, s.id);
end $function$;
