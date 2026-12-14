-- 받은 줄 버리기(소유자만, API 가 확인). p_row_ids 가 null 이면 그 링크의 받은 줄 전부. 버린 줄은 어디에도 남지 않는다.
-- 받은 줄 수(share.forms.received)는 줄지 않는다. 버려도 받을 수 있는 줄 수가 다시 늘지 않는다.
CREATE OR REPLACE FUNCTION share.discard(p_self_host text, p_epoch integer, p_actor text, p_link_id bigint, p_row_ids bigint[])
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
declare
  n integer;
begin
  perform core.gate(p_self_host, p_epoch);
  delete from share.rows where link_id = p_link_id and (p_row_ids is null or id = any (p_row_ids));
  get diagnostics n = row_count;
  return jsonb_build_object('id', p_link_id, 'discarded', n);
end $function$;
