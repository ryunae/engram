-- 토큰 목록. 해시는 내지 않는다.
CREATE OR REPLACE FUNCTION auth.token_list()
 RETURNS jsonb
 LANGUAGE sql
AS $function$
  select coalesce(jsonb_agg(jsonb_build_object(
           'id', id, 'actor', actor, 'scopes', to_jsonb(scopes), 'note', note,
           'created_at', created_at, 'expires_at', expires_at, 'revoked_at', revoked_at, 'last_used_at', last_used_at,
           'live', revoked_at is null and expires_at > now()) order by id), '[]'::jsonb)
    from auth.tokens;
$function$;
