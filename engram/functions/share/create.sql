-- 노트 하나의 공유 링크 만들기(소유자만, API 가 확인). 토큰 원문은 부른 쪽이 만들고 sha256 16진만 받는다.
-- 지금 제목·본문을 떠 두고, 본문이 가리키는 그림(/img/<번호>)을 나온 차례로 1, 2, … 번 사본으로 옮긴다.
-- p_days: null 이면 끝나지 않음, 아니면 1~366일 뒤 끝남.
CREATE OR REPLACE FUNCTION share.create(p_self_host text, p_epoch integer, p_actor text, p_item_id bigint, p_sha_hex text, p_days integer)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
declare
  it      core.items;
  v_body  text;
  v_link  bigint;
  v_n     integer := 0;
  v_img   record;
  v_row   share.links;
begin
  perform core.gate(p_self_host, p_epoch);
  if p_sha_hex is null or p_sha_hex !~ '^[0-9a-f]{64}$' then raise exception 'kb_reject:bad_share_token'; end if;
  if p_days is not null and (p_days < 1 or p_days > 366) then raise exception 'kb_reject:bad_share_days'; end if;
  select * into it from core.items where id = p_item_id and kind = 'note' and type is distinct from '원고 글';
  if not found then raise exception 'kb_reject:not_found'; end if;
  if (select count(*) from share.links where item_id = it.id) >= 20 then raise exception 'kb_reject:share_limit'; end if;

  v_body := it.body;
  insert into share.links (sha256, item_id, item_version, title, body, created_by, expires_at)
  values (decode(p_sha_hex, 'hex'), it.id, it.version, it.title, '', p_actor,
          case when p_days is null then null else now() + make_interval(days => p_days) end)
  returning id into v_link;

  for v_img in
    select m.id, min(m.ord) as first
      from (select x[1]::bigint as id, ord
              from regexp_matches(it.body, '/img/([0-9]{1,18})(?![0-9])', 'g') with ordinality r(x, ord)) m
     group by m.id order by first
  loop
    v_n := v_n + 1;
    if v_n > 50 then raise exception 'kb_reject:share_too_many_images'; end if;
    insert into share.images (link_id, n, mime, bytes)
    select v_link, v_n, i.mime, i.bytes from core.images i where i.id = v_img.id;
    -- 원본 그림이 없으면 사본도 없다. 그 자리는 깨진 그림으로 보인다
    v_body := regexp_replace(v_body, '/img/' || v_img.id || '(?![0-9])', '/share-img/' || v_n, 'g');
  end loop;

  update share.links set body = v_body where id = v_link returning * into v_row;
  return jsonb_build_object('id', v_row.id, 'item_id', v_row.item_id, 'title', v_row.title,
                            'created_at', v_row.created_at, 'expires_at', v_row.expires_at,
                            'images', (select count(*) from share.images where link_id = v_link));
end $function$;
