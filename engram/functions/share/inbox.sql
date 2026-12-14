-- 받은 줄 함(소유자 화면). 그 노트(p_item_id) 또는 그 링크(p_link_id)의 받는 링크와 아직 표에 안 넣은 줄. 둘 다 null 이면 전부.
-- 의견 칸을 켠 읽는 링크(kind read)도 함이 하나씩 나온다.
-- 받은 줄은 바깥 사람이 쓴 글이다. 화면은 글자로만 낸다. 검색과 봇 문맥에는 나오지 않는다(이 함수는 owner 범위 API 만 부른다).
CREATE OR REPLACE FUNCTION share.inbox(p_item_id bigint, p_link_id bigint)
 RETURNS jsonb
 LANGUAGE sql
 STABLE
AS $function$
  select coalesce(jsonb_agg(jsonb_build_object(
           'id', l.id, 'item_id', l.item_id, 'kind', l.kind, 'created_at', l.created_at, 'expires_at', l.expires_at,
           'expired', l.expires_at is not null and l.expires_at <= now(), 'closed_at', l.closed_at,
           'fields', f.fields, 'type', f.type, 'received', f.received, 'max_rows', f.max_rows,
           'rows', (select coalesce(jsonb_agg(jsonb_build_object('id', r.id, 'vals', r.vals, 'received_at', r.received_at) order by r.id), '[]')
                      from share.rows r where r.link_id = l.id)) order by l.created_at, l.id), '[]')
    from share.links l join share.forms f on f.link_id = l.id
   where (p_item_id is null or l.item_id = p_item_id) and (p_link_id is null or l.id = p_link_id)
$function$;
