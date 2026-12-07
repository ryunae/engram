-- 공유 목록(소유자 화면). p_item_id 가 있으면 그 노트 것만. 최근 것부터 200개. 링크 글자는 없다(DB 에 없다).
CREATE OR REPLACE FUNCTION share.list(p_item_id bigint)
 RETURNS jsonb
 LANGUAGE sql
 STABLE
AS $function$
  select coalesce(jsonb_agg(x order by x.created_at desc, x.id desc), '[]')
    from (select l.id, l.item_id, l.item_version, l.title, l.created_by, l.created_at, l.expires_at,
                 l.expires_at is not null and l.expires_at <= now() as expired,
                 (select count(*) from share.images g where g.link_id = l.id) as images
            from share.links l
           where p_item_id is null or l.item_id = p_item_id
           order by l.created_at desc, l.id desc
           limit 200) x
$function$;
