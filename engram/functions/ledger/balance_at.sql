CREATE OR REPLACE FUNCTION ledger.balance_at(p_account integer, p_as_of date)
 RETURNS bigint
 LANGUAGE sql
 STABLE
AS $function$
  -- 그날 끝 장부 잔액. 확정 거래만 센다. 자산은 차변(+) 합 그대로, 부채는 부호를 뒤집어 「갚을 돈」으로 본다
  select coalesce(sum(l.amount), 0) * (case when a.type in ('liability', 'equity', 'income') then -1 else 1 end)
    from ledger.accounts a
    left join ledger.lines l on l.account_id = a.id
     and exists (select 1 from ledger.txns t where t.id = l.txn_id and t.state = 'posted' and t.date <= p_as_of)
   where a.id = p_account
   group by a.type
$function$;
