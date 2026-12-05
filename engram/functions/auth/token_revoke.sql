-- 토큰 끊기. 끊었으면 true, 없거나 이미 끊겼으면 false. 다음 요청부터 거절된다.
CREATE OR REPLACE FUNCTION auth.token_revoke(p_id bigint)
 RETURNS boolean
 LANGUAGE sql
AS $function$
  with r as (update auth.tokens set revoked_at = now() where id = p_id and revoked_at is null returning 1)
  select exists (select 1 from r);
$function$;
