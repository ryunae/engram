-- 받는 링크 마감(소유자만, API 가 확인). 더 받지 않되 받은 줄은 남는다. 이미 마감했거나 받는 링크가 아니면 closed 가 거짓이다.
CREATE OR REPLACE FUNCTION share.close(p_self_host text, p_epoch integer, p_actor text, p_id bigint)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
declare
  n integer;
begin
  perform core.gate(p_self_host, p_epoch);
  update share.links set closed_at = now() where id = p_id and kind = 'form' and closed_at is null;
  get diagnostics n = row_count;
  return jsonb_build_object('id', p_id, 'closed', n > 0);
end $function$;
