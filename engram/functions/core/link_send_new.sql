CREATE OR REPLACE FUNCTION core.link_send_new(p_self_host text, p_epoch integer, p_actor text, p_module text, p_item_id bigint,
                                              p_version integer, p_title text, p_body text, p_hide text[])
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
-- 주인이 노트 하나를 바깥 연결(리베레토)로 보낸다. API 가 owner 범위와 주인 이름표를 보고, 나갈 글(p_title, p_body)을
-- 노트에서 만들어 넘긴다. 여기서는 그 사이 바뀐 것을 다시 본다:
--   연결이 닫힘(link_off), 노트가 아니거나 원고 글(not_found), 판이 바뀜(version_conflict),
--   가릴 태그나 가린 영역(link_sensitive), 끝나지 않은 보내기가 있음(send_open),
--   마지막으로 받은 글과 제목, 본문이 똑같음(already_sent, core.link_send_same. 리베레토에서 버린 글이면 같아도 간다).
-- 받은 노트를 고쳐 다시 보내는 것도 같은 길이다(마이그레이션 123): 같은 doc, 다음 rev, 새 메시지 id.
-- doc 은 engram-<번호>, rev 는 그 doc 으로 보낸 것 가운데 가장 큰 것 + 1, 메시지 id 는 <doc>-<rev>.
-- 줄은 sending, tries 1 로 들어간다. 보내기와 답 적기는 API 가 한다(core.link_send_done).
declare
  it    core.items;
  v_doc text;
  v_rev bigint;
  v_id  bigint;
begin
  perform core.gate(p_self_host, p_epoch);
  if p_module is null or p_module !~ '^[a-z]{1,32}$' then raise exception 'kb_reject:unknown_module'; end if;
  perform pg_advisory_xact_lock(hashtext('link_send:' || p_module || ':' || p_item_id));
  if not coalesce((core.module_switch(p_module) ->> 'on')::boolean, false) then raise exception 'kb_reject:link_off'; end if;
  select * into it from core.items where id = p_item_id and kind = 'note' and type is distinct from '원고 글' for key share;
  if not found then raise exception 'kb_reject:not_found'; end if;
  if it.version <> p_version then raise exception 'kb_reject:version_conflict'; end if;
  if (it.tags && p_hide) or core.area_hidden(it.id, p_hide) then raise exception 'kb_reject:link_sensitive'; end if;
  if exists (select 1 from core.link_sends
              where module = p_module and item_id = it.id and state in ('sending', 'retry', 'off', 'stopped')) then
    raise exception 'kb_reject:send_open';
  end if;
  if core.link_send_same(p_module, it.id, p_title, p_body) then
    raise exception 'kb_reject:already_sent';
  end if;
  v_doc := 'engram-' || it.id;
  select coalesce(max(rev), 0) + 1 into v_rev from core.link_sends where module = p_module and doc = v_doc;
  insert into core.link_sends (module, item_id, item_version, doc, rev, msg_id, title, body, sent_time, state, tries,
                               tried_at, created_by)
  values (p_module, it.id, it.version, v_doc, v_rev, v_doc || '-' || v_rev, p_title, p_body, now(), 'sending', 1,
          now(), p_actor)
  returning id into v_id;
  return core.link_send_get(p_module, v_id);
end $function$;
