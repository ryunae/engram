CREATE OR REPLACE FUNCTION ledger.put_lines(p_txn bigint, p_lines jsonb)
 RETURNS void
 LANGUAGE plpgsql
AS $function$
begin
  -- 초안 거래의 줄을 통째로 바꾼다(ledger.parse_lines 가 정리한 꼴). 트리거가 초안인지 본다
  delete from ledger.lines where txn_id = p_txn;
  insert into ledger.lines (txn_id, n, account_id, amount, entity_id, project_id, memo, amount_original, currency_original, fx_rate)
  select p_txn, e.n, (e.v ->> 'account_id')::integer, (e.v ->> 'amount')::bigint, (e.v ->> 'entity_id')::smallint,
         (e.v ->> 'project_id')::bigint, e.v ->> 'memo', (e.v ->> 'amount_original')::numeric, e.v ->> 'currency_original',
         (e.v ->> 'fx_rate')::numeric
    from jsonb_array_elements(p_lines) with ordinality as e(v, n);
end $function$;
