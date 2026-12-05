-- 토큰 확인. 살아 있으면 {id, actor, scopes} 를 돌려주고 쓴 때를 적는다(1분에 한 번만). 아니면 null.
-- 인자는 토큰 원문의 sha256 16진수 글이다. 원문은 DB 에 오지 않는다.
CREATE OR REPLACE FUNCTION auth.token_use(p_sha_hex text)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
declare
  t auth.tokens%rowtype;
begin
  if p_sha_hex is null or p_sha_hex !~ '^[0-9a-f]{64}$' then
    return null;
  end if;
  select * into t from auth.tokens
   where sha256 = decode(p_sha_hex, 'hex') and revoked_at is null and expires_at > now();
  if not found then
    return null;
  end if;
  if t.last_used_at is null or t.last_used_at < now() - interval '1 minute' then
    update auth.tokens set last_used_at = now() where id = t.id;
  end if;
  return jsonb_build_object('id', t.id, 'actor', t.actor, 'scopes', to_jsonb(t.scopes));
end;
$function$;
