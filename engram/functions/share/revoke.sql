-- 공유 끊기. 사본(제목·본문·그림)째 지운다. 다음 요청부터 그 링크는 없는 주소다.
CREATE OR REPLACE FUNCTION share.revoke(p_self_host text, p_epoch integer, p_actor text, p_id bigint)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
declare
  n integer;
begin
  perform core.gate(p_self_host, p_epoch);
  delete from share.links where id = p_id;
  get diagnostics n = row_count;
  return jsonb_build_object('id', p_id, 'revoked', n > 0);
end $function$;
