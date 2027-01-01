CREATE OR REPLACE FUNCTION ledger.receipt_drop(p_self_host text, p_epoch integer, p_actor text, p_txn bigint, p_file bigint)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
declare t ledger.txns;
begin
  -- 영수증을 뗀다. 잠긴 달은 떼지 않는다. 다른 거래도 쓰지 않으면 핀을 빼서 다음 정리부터 유예를 센다. 소유자만(API 가 본다)
  perform ledger.gate(p_self_host, p_epoch);
  perform pg_advisory_xact_lock(hashtext('ledger.file'), hashtext(p_file::text));
  select * into t from ledger.txns where id = p_txn;
  if not found then raise exception 'kb_reject:not_found'; end if;
  if ledger.locked(t.book_id, t.date) then raise exception 'kb_reject:period_locked'; end if;
  delete from ledger.receipts where txn_id = p_txn and file_id = p_file;
  if not found then raise exception 'kb_reject:not_found'; end if;
  perform ledger.event(p_txn, 'receipt_drop', p_actor, jsonb_build_object('file_id', p_file));
  if not exists (select 1 from ledger.receipts where file_id = p_file)
     and not exists (select 1 from ledger.imports where file_id = p_file) then
    perform ledger.file_unpin(p_self_host, p_epoch, p_file);
  end if;
  return ledger.txn_get(p_txn);
end $function$;
