CREATE OR REPLACE FUNCTION ledger.run_undo(p_self_host text, p_epoch integer, p_actor text, p jsonb)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
declare
  bk  smallint := ledger.book_id();
  r   ledger.accept_runs;
  ir  ledger.import_rows;
  t   ledger.txns;
  why text := coalesce(nullif(btrim(p ->> 'reason'), ''), '자동 확정 취소');
  n   integer := 0;
begin
  -- 자동 확정 묶음 하나를 통째로 취소한다: {run, reason?}. 묶음의 거래를 모두 void 하고 받은 줄을 다시 기다림(new)으로 돌린다.
  -- 마감한 달의 거래가 있으면 트리거(txn_guard)가 period_locked 로 막고, 그 뒤 고친 거래(void·고치기)가 있으면 run_changed 다.
  -- 모두 되거나 하나도 안 된다. 소유자만(API 가 본다)
  perform ledger.gate(p_self_host, p_epoch);
  if jsonb_typeof(p) <> 'object' or coalesce(p ->> 'run', '') !~ '^[1-9][0-9]{0,17}$' or length(why) > 200 then
    raise exception 'kb_reject:invalid_change';
  end if;
  select * into r from ledger.accept_runs where id = (p ->> 'run')::bigint and book_id = bk for update;
  if not found then raise exception 'kb_reject:not_found'; end if;
  if r.undone_at is not null then raise exception 'kb_reject:not_waiting'; end if;
  for ir in select * from ledger.import_rows where run_id = r.id order by import_id, row_no for update loop
    select * into t from ledger.txns where id = ir.txn_id for update;
    if not found or t.state <> 'posted' then raise exception 'kb_reject:run_changed'; end if;
    perform ledger.void(p_self_host, p_epoch, p_actor, t.id, t.version, why);
    update ledger.import_rows set state = 'new', txn_id = null, run_id = null, decided_by = null, decided_at = null
     where import_id = ir.import_id and row_no = ir.row_no;
    n := n + 1;
  end loop;
  update ledger.accept_runs set undone_by = p_actor, undone_at = now() where id = r.id;
  return jsonb_build_object('run', r.id, 'undone', n);
end $function$;
