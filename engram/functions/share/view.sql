-- 공개 쪽(engram-share)이 링크 하나를 읽는다. 토큰 sha256 16진을 받는다. 없거나 끝났으면 null.
-- 공개 쪽 DB 역할은 표를 못 읽으니 소유자 권한으로 돈다(security definer). 내부 번호(노트 id)는 내주지 않는다.
CREATE OR REPLACE FUNCTION share.view(p_sha_hex text)
 RETURNS jsonb
 LANGUAGE sql
 STABLE SECURITY DEFINER
 SET search_path TO 'pg_catalog', 'pg_temp'
AS $function$
  select jsonb_build_object('title', l.title, 'body', l.body, 'created_at', l.created_at, 'expires_at', l.expires_at,
                            'images', (select coalesce(jsonb_agg(g.n order by g.n), '[]') from share.images g where g.link_id = l.id))
    from share.links l
   where p_sha_hex ~ '^[0-9a-f]{64}$' and l.sha256 = decode(p_sha_hex, 'hex')
     and (l.expires_at is null or l.expires_at > now())
$function$;
