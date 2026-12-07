-- 공개 쪽이 공유본의 그림 하나를 읽는다. 링크가 살아 있을 때만. 없으면 null.
CREATE OR REPLACE FUNCTION share.image(p_sha_hex text, p_n integer)
 RETURNS jsonb
 LANGUAGE sql
 STABLE SECURITY DEFINER
 SET search_path TO 'pg_catalog', 'pg_temp'
AS $function$
  select jsonb_build_object('mime', g.mime, 'hex', encode(g.bytes, 'hex'))
    from share.links l join share.images g on g.link_id = l.id and g.n = p_n
   where p_sha_hex ~ '^[0-9a-f]{64}$' and l.sha256 = decode(p_sha_hex, 'hex')
     and (l.expires_at is null or l.expires_at > now())
$function$;
