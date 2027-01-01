CREATE OR REPLACE FUNCTION ledger.void(p_self_host text, p_epoch integer, p_actor text, p_id bigint, p_version integer, p_reason text)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
declare t ledger.txns;
begin
  -- 확정 거래를 취소한다(줄은 그대로 남고 보고서에서 빠진다). 잠긴 달이면 트리거가 거절한다. 소유자만(API 가 본다)
  perform ledger.gate(p_self_host, p_epoch);
  select * into t from ledger.txns where id = p_id for update;
  if not found then raise exception 'kb_reject:not_found'; end if;
  if t.state <> 'posted' then raise exception 'kb_reject:not_posted'; end if;
  if t.version <> p_version then raise exception 'kb_reject:version_conflict'; end if;
  if p_reason is null or length(btrim(p_reason)) not between 1 and 200 then raise exception 'kb_reject:invalid_change'; end if;
  update ledger.txns set state = 'void', voided_by = p_actor, voided_at = now(), void_reason = btrim(p_reason),
                         version = version + 1, updated_at = now()
   where id = p_id;
  perform ledger.event(p_id, 'void', p_actor, jsonb_build_object('reason', btrim(p_reason)));
  return ledger.txn_get(p_id);
end $function$;
