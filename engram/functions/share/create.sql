-- 노트 하나의 공유 링크 만들기(소유자만, API 가 확인). 링크 글자(토큰, URL 글자 43자)는 부른 쪽이 만든다.
-- 글자와 그 sha256 을 함께 둔다. 공개 쪽은 sha256 으로 찾고, 주인 화면은 글자로 링크를 다시 복사한다.
-- 지금 제목·본문·그림을 떠 둔다(share.snap). p_days: null 이면 끝나지 않음, 아니면 1~366일 뒤 끝남.
-- 「민감」 태그가 붙은 노트는 share_sensitive. 노트 줄을 잡고(for key share) 읽어, 그 사이 끝난 저장이 붙인 태그도 본다.
CREATE OR REPLACE FUNCTION share.create(p_self_host text, p_epoch integer, p_actor text, p_item_id bigint, p_token text, p_days integer)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
declare
  it      core.items;
  v_link  bigint;
  v_row   share.links;
begin
  perform core.gate(p_self_host, p_epoch);
  if p_token is null or p_token !~ '^[A-Za-z0-9_-]{43}$' then raise exception 'kb_reject:bad_share_token'; end if;
  if p_days is not null and (p_days < 1 or p_days > 366) then raise exception 'kb_reject:bad_share_days'; end if;
  select * into it from core.items where id = p_item_id and kind = 'note' and type is distinct from '원고 글' for key share;
  if not found then raise exception 'kb_reject:not_found'; end if;
  if '민감' = any (it.tags) then raise exception 'kb_reject:share_sensitive'; end if;
  if (select count(*) from share.links where item_id = it.id) >= 20 then raise exception 'kb_reject:share_limit'; end if;

  insert into share.links (sha256, token, item_id, item_version, title, body, created_by, expires_at)
  values (sha256(convert_to(p_token, 'UTF8')), p_token, it.id, it.version, it.title, '', p_actor,
          case when p_days is null then null else now() + make_interval(days => p_days) end)
  returning id into v_link;
  perform share.snap(v_link, it.id);

  select * into v_row from share.links where id = v_link;
  return jsonb_build_object('id', v_row.id, 'item_id', v_row.item_id, 'title', v_row.title,
                            'created_at', v_row.created_at, 'expires_at', v_row.expires_at,
                            'images', (select count(*) from share.images where link_id = v_link));
end $function$;
