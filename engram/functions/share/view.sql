-- 공개 쪽(engram-share)이 링크 하나를 읽는다. 토큰 sha256 16진을 받는다. 없거나 끝났으면 null.
-- 공개 쪽 DB 역할은 표를 못 읽으니 소유자 권한으로 돈다(security definer). 내부 번호(노트 id)는 내주지 않는다.
-- 읽을 때마다 열어 본 횟수(views)를 하나 올린다. 누가 열었는지는 남기지 않는다.
-- edited_at 은 이 사본이 뜬 노트 판(item_version)이 저장된 때다. 자동 반영 링크는 마지막 저장, 굳힌 링크는 굳힌 글이 마지막으로 고쳐진 때다.
-- 받는 링크(kind form)면 칸 정의 fields 와 지금 받는지(open: 마감 전이고 받을 줄이 남음)를 같이 준다. 받은 줄은 내주지 않는다.
-- 의견 칸을 켠 읽는 링크도 fields(「의견」 한 칸)와 open 이 붙는다. 켜지 않은 읽는 링크에는 두 칸이 없다.
CREATE OR REPLACE FUNCTION share.view(p_sha_hex text)
 RETURNS jsonb
 LANGUAGE sql
 SECURITY DEFINER
 SET search_path TO 'pg_catalog', 'pg_temp'
AS $function$
  with l as (
    update share.links set views = views + 1
     where p_sha_hex ~ '^[0-9a-f]{64}$' and sha256 = decode(p_sha_hex, 'hex')
       and (expires_at is null or expires_at > now())
    returning *)
  select jsonb_build_object('title', l.title, 'body', l.body, 'created_at', l.created_at, 'expires_at', l.expires_at, 'kind', l.kind,
                            'edited_at', coalesce((select e.received_at from core.item_events e
                                                    where e.item_id = l.item_id and e.version = l.item_version),
                                                  l.refreshed_at, l.created_at),
                            'images', (select coalesce(jsonb_agg(g.n order by g.n), '[]') from share.images g where g.link_id = l.id))
         || coalesce((select jsonb_build_object('fields', f.fields, 'open', l.closed_at is null and f.received < f.max_rows)
                        from share.forms f where f.link_id = l.id), '{}')
    from l
$function$;
