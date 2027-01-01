CREATE OR REPLACE FUNCTION ledger.review(p_self_host text, p_epoch integer, p_actor text, p_id bigint, p_version integer, p_review text)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
declare t ledger.txns;
begin
  -- 검토 표시(confirmed·needs_review·unverified)만 바꾼다. 확정 거래에도 된다. 잠긴 달이면 트리거가 거절한다.
  -- unverified(확인 못 함)는 이관 거래(source migrate)의 확정 거래에만 둔다. 새로 받은 거래는 확인하거나 검토로 남긴다
  perform ledger.gate(p_self_host, p_epoch);
  if p_review is null or p_review not in ('confirmed', 'needs_review', 'unverified') then raise exception 'kb_reject:invalid_change'; end if;
  select * into t from ledger.txns where id = p_id for update;
  if not found then raise exception 'kb_reject:not_found'; end if;
  if t.state = 'void' then raise exception 'kb_reject:txn_closed'; end if;
  if p_review = 'unverified' and (t.source <> 'migrate' or t.state <> 'posted') then raise exception 'kb_reject:not_migrated'; end if;
  if t.version <> p_version then raise exception 'kb_reject:version_conflict'; end if;
  if t.review = p_review then return ledger.txn_get(p_id); end if;
  update ledger.txns set review = p_review, version = version + 1, updated_at = now() where id = p_id;
  perform ledger.event(p_id, 'review', p_actor, jsonb_build_object('review', p_review));
  return ledger.txn_get(p_id);
end $function$;
