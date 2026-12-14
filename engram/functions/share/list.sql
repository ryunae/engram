-- 공유 목록(소유자 화면). p_item_id 가 있으면 그 노트 것만. 최근 것부터 200개.
-- token 은 링크 글자다(097 전에 만든 링크는 null). views 는 열어 본 횟수, stale 은 사본을 뜬 뒤 노트가 바뀌었는지.
CREATE OR REPLACE FUNCTION share.list(p_item_id bigint)
 RETURNS jsonb
 LANGUAGE sql
 STABLE
AS $function$
  select coalesce(jsonb_agg(x order by x.created_at desc, x.id desc), '[]')
    from (select l.id, l.item_id, l.item_version, l.title, l.created_by, l.created_at, l.expires_at,
                 l.expires_at is not null and l.expires_at <= now() as expired,
                 (select count(*) from share.images g where g.link_id = l.id) as images,
                 l.token, l.views, l.refreshed_at,
                 (select i.version > l.item_version from core.items i where i.id = l.item_id) as stale
            from share.links l
           where p_item_id is null or l.item_id = p_item_id
           order by l.created_at desc, l.id desc
           limit 200) x
$function$;
