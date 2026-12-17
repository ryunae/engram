-- 다시 내보내기. 같은 주소(링크 글자·기간·열어 본 횟수 그대로)의 사본을 지금 노트의 제목·본문·그림으로 바꾼다.
-- 읽는 링크만 한다. 받는 링크는 본문 사본을 두지 않으니(노트의 표에 남이 넣은 줄이 있다) 없는 것으로 본다.
-- 「민감」 태그가 붙은 노트는 share_sensitive(사본은 옛 글 그대로). 노트 줄을 먼저 잡는 까닭은 share.auto 와 같다.
-- 「자동 반영」(share.auto)을 켜지 않은 링크는 노트를 고쳐도 저절로 나가지 않는다. 주인이 이 함수를 부를 때만 바뀐다.
CREATE OR REPLACE FUNCTION share.refresh(p_self_host text, p_epoch integer, p_actor text, p_id bigint)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
declare
  v_item  bigint;
  v_row   share.links;
begin
  perform core.gate(p_self_host, p_epoch);
  perform 1 from core.items i where i.id = (select k.item_id from share.links k where k.id = p_id) for key share;
  select l.item_id into v_item
    from share.links l join core.items i on i.id = l.item_id and i.kind = 'note' and i.type is distinct from '원고 글'
   where l.id = p_id and l.kind = 'read'
     for update of l;
  if not found then raise exception 'kb_reject:not_found'; end if;
  if exists (select 1 from core.items where id = v_item and '민감' = any (tags)) then raise exception 'kb_reject:share_sensitive'; end if;
  perform share.snap(p_id, v_item);
  update share.links set refreshed_at = now() where id = p_id returning * into v_row;
  return jsonb_build_object('id', v_row.id, 'item_id', v_row.item_id, 'title', v_row.title, 'refreshed_at', v_row.refreshed_at,
                            'images', (select count(*) from share.images where link_id = p_id));
end $function$;
