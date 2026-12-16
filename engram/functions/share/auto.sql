-- 읽는 링크의 「자동 반영」 켜고 끄기(소유자만, API 가 확인). 켠 링크는 노트가 저장될 때마다 사본이 지금 노트로 바뀐다(share.auto_sync).
-- 켤 때 바로 한 번 사본을 다시 뜬다(다시 내보내기와 같다). 못 뜨면(그림 50장 넘음 등) 켜지지 않는다.
-- 받는 링크, 없는 링크는 not_found. 켜기는 끝난 링크, 원고 글, 휴지통 노트도 not_found, 「민감」 태그가 붙은 노트는 share_sensitive.
-- 링크 줄을 먼저 잠그고 노트는 그 뒤에 따로 읽는다. 잠금을 기다리는 사이 붙은 민감 태그를 보려는 것이다
-- (우리가 읽은 뒤 붙는 태그는 그 저장의 share.auto_sync 가 이 잠금을 기다렸다가 끈다).
CREATE OR REPLACE FUNCTION share.auto(p_self_host text, p_epoch integer, p_actor text, p_id bigint, p_on boolean)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
declare
  l   share.links;
  it  core.items;
begin
  perform core.gate(p_self_host, p_epoch);
  select * into l from share.links where id = p_id and kind = 'read' for update;
  if not found then raise exception 'kb_reject:not_found'; end if;
  if p_on is not true then
    update share.links set auto = false where id = p_id;
    return jsonb_build_object('id', p_id, 'auto', false);
  end if;
  if l.expires_at <= now() then raise exception 'kb_reject:not_found'; end if;
  select * into it from core.items where id = l.item_id and kind = 'note' and type is distinct from '원고 글';
  if not found or (select a.status from core.state_at('infinity') a where a.id = l.item_id) = 'cancelled' then
    raise exception 'kb_reject:not_found';
  end if;
  if '민감' = any (it.tags) then raise exception 'kb_reject:share_sensitive'; end if;
  perform share.snap(p_id, it.id);
  update share.links set auto = true, refreshed_at = now() where id = p_id;
  return jsonb_build_object('id', p_id, 'auto', true);
end $function$;
