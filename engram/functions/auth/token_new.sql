-- 토큰 만들기(engram-token new). 원문은 부른 쪽이 만들고 sha256 만 받는다. 새 id 를 돌려준다.
-- 소유자 이름표의 토큰은 owner 범위가 있어야 하고, owner 범위는 소유자 이름표에만 준다.
CREATE OR REPLACE FUNCTION auth.token_new(p_actor text, p_scopes text[], p_days integer, p_note text, p_sha_hex text, p_owner text)
 RETURNS bigint
 LANGUAGE plpgsql
AS $function$
declare
  is_owner boolean := p_owner is not null and p_owner <> '' and p_actor = p_owner;
  new_id bigint;
begin
  if p_days is null or p_days < 1 or p_days > 366 then
    raise exception 'token_days: 1~366일' using errcode = '22023';
  end if;
  if is_owner <> ('owner' = any(p_scopes)) then
    raise exception 'token_owner_scope: owner 범위는 소유자 이름표(%)에만, 소유자 이름표에는 꼭', coalesce(p_owner, '') using errcode = '22023';
  end if;
  insert into auth.tokens (actor, scopes, sha256, note, expires_at)
  values (p_actor, (select array_agg(distinct s order by s) from unnest(p_scopes) s), decode(p_sha_hex, 'hex'),
          coalesce(p_note, ''), now() + make_interval(days => p_days))
  returning id into new_id;
  return new_id;
end;
$function$;
