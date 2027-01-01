CREATE OR REPLACE FUNCTION ledger.receipt_add(p_self_host text, p_epoch integer, p_actor text, p_txn bigint, p_file bigint)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
declare t ledger.txns;
begin
  -- 영수증을 거래에 붙이고 파일을 장부에 꽂는다(ledger.file_pin). 꽂힌 파일은 정리되지 않고 ledger 범위로만 내려받는다.
  -- 증빙을 더하는 일이라 잠긴 달·확정 거래에도 된다. void 거래에는 붙이지 않는다
  perform ledger.gate(p_self_host, p_epoch);
  -- 같은 파일의 붙이기·떼기는 한 번에 하나씩. 떼는 쪽이 아직 안 끝난 영수증을 못 보고 핀을 빼지 않게
  perform pg_advisory_xact_lock(hashtext('ledger.file'), hashtext(p_file::text));
  select * into t from ledger.txns where id = p_txn;
  if not found then raise exception 'kb_reject:not_found'; end if;
  if t.state = 'void' then raise exception 'kb_reject:txn_closed'; end if;
  if ledger.file_info(p_file) is null then raise exception 'kb_reject:not_found'; end if;
  perform ledger.file_pin(p_self_host, p_epoch, p_file);
  insert into ledger.receipts (txn_id, file_id, actor) values (p_txn, p_file, p_actor) on conflict do nothing;
  if found then perform ledger.event(p_txn, 'receipt', p_actor, jsonb_build_object('file_id', p_file)); end if;
  return ledger.txn_get(p_txn);
end $function$;
