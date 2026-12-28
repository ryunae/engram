CREATE OR REPLACE FUNCTION core.link_send_skip(p_self_host text, p_epoch integer, p_actor text, p_module text, p_item_id bigint,
                                               p_version integer)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
-- 주인이 고친 노트의 확인 화면에서 「이번에는 안 보냄」을 누른다. 보내지 않고, 그 노트에서 마지막으로 받은 줄(done)에 본 판
-- (p_version)을 적는다(skip_version, 더 큰 값만). 노트가 이보다 새 판이 되면 리베레토 화면의 「손볼 글」에 다시 나온다
-- (core.link_resends). 노트가 아니면 not_found, 받은 줄이 없으면 not_sent, 본 판이 지금 판보다 크면 version_conflict.
-- 연결 스위치는 보지 않는다(이 맥 안의 표시일 뿐 아무것도 나가지 않는다). 돌려주는 것은 그 받은 줄이다.
declare
  it core.items;
  s  core.link_sends;
begin
  perform core.gate(p_self_host, p_epoch);
  if p_module is null or p_module !~ '^[a-z]{1,32}$' then raise exception 'kb_reject:unknown_module'; end if;
  select * into it from core.items where id = p_item_id and kind = 'note' for key share;
  if not found then raise exception 'kb_reject:not_found'; end if;
  if p_version is null or p_version < 1 or p_version > it.version then raise exception 'kb_reject:version_conflict'; end if;
  select * into s from core.link_sends
   where module = p_module and item_id = it.id and state = 'done'
   order by id desc limit 1
     for update;
  if not found then raise exception 'kb_reject:not_sent'; end if;
  update core.link_sends set skip_version = greatest(coalesce(skip_version, 0), p_version) where id = s.id;
  return core.link_send_get(p_module, s.id);
end $function$;
