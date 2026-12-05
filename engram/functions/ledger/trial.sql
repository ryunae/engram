CREATE OR REPLACE FUNCTION ledger.trial(p_from date, p_to date)
 RETURNS jsonb
 LANGUAGE sql
 STABLE
AS $function$
  -- 합계잔액시산표: 계정마다 기초(p_from 앞), 기간 차변·대변, 기말. 확정 거래만. 모든 계정의 기말 합은 늘 0 이다
  with s as (
    select a.code, a.name, a.type,
           coalesce(sum(l.amount) filter (where t.date < p_from), 0) as opening,
           coalesce(sum(l.amount) filter (where t.date between p_from and p_to and l.amount > 0), 0) as debit,
           coalesce(-sum(l.amount) filter (where t.date between p_from and p_to and l.amount < 0), 0) as credit
      from ledger.accounts a
      join ledger.lines l on l.account_id = a.id
      join ledger.txns t on t.id = l.txn_id and t.state = 'posted' and t.date <= p_to
     where a.book_id = ledger.book_id()
     group by a.code, a.name, a.type)
  select jsonb_build_object(
    'from', p_from, 'to', p_to,
    'accounts', coalesce(jsonb_agg(jsonb_build_object('account', code, 'name', name, 'type', type, 'opening', opening,
                                                      'debit', debit, 'credit', credit, 'closing', opening + debit - credit)
                                   order by code collate "C"), '[]'),
    'total', coalesce(sum(opening + debit - credit), 0))
    from s
$function$;
