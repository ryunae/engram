CREATE OR REPLACE FUNCTION core.link_send_take(p_self_host text, p_epoch integer, p_module text, p_n integer)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
-- 뒤에서 보낼 줄을 가져간다(API 의 보내기 고리, 정본 기기에서만). 먼저 core.link_send_pause 로 멈출 줄을 돌리고,
-- 연결이 열려 있으면 때가 된 retry 와 오래 멈춘 sending(5분 넘음, 보내다 API 가 내려간 것)을 p_n 개(1~50)까지
-- sending 으로 바꾸고 tries 를 하나 올려 나간 글과 함께 돌려준다. 둘이 동시에 불러도 같은 줄을 나누지 않는다.
declare
  r     record;
  v_ids bigint[] := '{}';
begin
  perform core.link_send_pause(p_self_host, p_epoch, p_module);
  if not coalesce((core.module_switch(p_module) ->> 'on')::boolean, false) then
    return '[]'::jsonb;
  end if;
  for r in select id from core.link_sends
            where module = p_module
              and ((state = 'retry' and next_at <= now())
                   or (state = 'sending' and tried_at < now() - interval '5 minutes'))
            order by coalesce(next_at, tried_at), id
            limit greatest(1, least(coalesce(p_n, 10), 50))
            for update skip locked loop
    update core.link_sends set state = 'sending', tries = tries + 1, tried_at = now(), next_at = null where id = r.id;
    v_ids := v_ids || r.id;
  end loop;
  return coalesce((select jsonb_agg(core.link_send_get(p_module, u.id) order by u.o)
                     from unnest(v_ids) with ordinality u(id, o)), '[]'::jsonb);
end $function$;
