-- 공유 목록(소유자 화면). p_item_id 가 있으면 그 노트 것만. 최근 것부터 200개.
-- token 은 링크 글자다(098 전에 만든 링크는 null). views 는 열어 본 횟수, stale 은 사본을 뜬 뒤 노트가 바뀌었는지(읽는 링크만, 받는 링크는 null).
-- auto 는 「자동 반영」 켬(share.auto). 켰는데 stale 이면 마지막 사본 뜨기가 실패한 것이다.
-- 받는 링크(kind form)와 의견 칸을 켠 읽는 링크는 칸 정의 fields, 마감 closed_at, 받은 줄 수 received, 아직 표에 안 넣은 줄 수 pending 이 붙는다.
CREATE OR REPLACE FUNCTION share.list(p_item_id bigint)
 RETURNS jsonb
 LANGUAGE sql
 STABLE
AS $function$
  select coalesce(jsonb_agg(x order by x.created_at desc, x.id desc), '[]')
    from (select l.id, l.item_id, l.item_version, l.title, l.created_by, l.created_at, l.expires_at,
                 l.expires_at is not null and l.expires_at <= now() as expired,
                 (select count(*) from share.images g where g.link_id = l.id) as images,
                 l.token, l.views, l.refreshed_at, l.auto,
                 case when l.kind = 'read' then (select i.version > l.item_version from core.items i where i.id = l.item_id) end as stale,
                 l.kind, l.closed_at, f.fields, f.type, f.received,
                 case when f.link_id is not null then (select count(*) from share.rows r where r.link_id = l.id) end as pending
            from share.links l left join share.forms f on f.link_id = l.id
           where p_item_id is null or l.item_id = p_item_id
           order by l.created_at desc, l.id desc
           limit 200) x
$function$;
