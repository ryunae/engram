-- 읽는 링크 끝에 의견 칸 켜기(소유자만, API 가 확인). 글 아래에 긴 글 한 칸이 생기고, 보낸 의견은 받는 링크와 같은 함(share.rows)에 모인다.
-- 새 장치를 두지 않는다. 이 링크에 「의견」 한 칸짜리 칸 정의(share.forms)를 달 뿐이고, 받기는 share.submit, 넣기는 share.accept, 끄기는 share.close 다.
-- 그래서 한도(한 번 16KB, 긴 글 2,000자, 링크 200줄, 링크 분당 10줄), 힘 빼기, 비밀값 거르개가 받는 링크와 같다.
-- 껐던 링크면 다시 연다(받은 줄 수는 이어서 센다). 받는 링크, 없는 링크, 끝난 링크는 not_found.
CREATE OR REPLACE FUNCTION share.comment_open(p_self_host text, p_epoch integer, p_actor text, p_id bigint)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
begin
  perform core.gate(p_self_host, p_epoch);
  update share.links set closed_at = null where id = p_id and kind = 'read' and (expires_at is null or expires_at > now());
  if not found then raise exception 'kb_reject:not_found'; end if;
  insert into share.forms (link_id, fields) values (p_id, '[{"name": "의견", "format": "longtext", "required": true}]')
  on conflict (link_id) do nothing;
  return jsonb_build_object('id', p_id, 'open', true);
end $function$;
