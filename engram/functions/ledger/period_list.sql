CREATE OR REPLACE FUNCTION ledger.period_list()
 RETURNS jsonb
 LANGUAGE sql
 STABLE
AS $function$
  -- 거래가 있거나 잠금 기록이 있는 달, 새 달부터. 잠긴 달은 체크섬이 지금도 같은지(intact) 함께 본다
  with months as (
    select distinct date_trunc('month', date)::date as month from ledger.txns where book_id = ledger.book_id()
    union select month from ledger.periods where book_id = ledger.book_id())
  select coalesce(jsonb_agg(jsonb_build_object(
           'month', to_char(m.month, 'YYYY-MM'), 'status', coalesce(p.status, 'open'),
           'locked_at', p.locked_at, 'locked_by', p.locked_by, 'txn_count', p.txn_count, 'turnover', p.turnover,
           'intact', case when p.status = 'locked' then p.checksum = ledger.month_sum(ledger.book_id(), m.month) ->> 'checksum' end)
         order by m.month desc), '[]')
    from months m left join ledger.periods p on p.book_id = ledger.book_id() and p.month = m.month
$function$;
