CREATE OR REPLACE FUNCTION ledger.month_sum(p_book smallint, p_month date)
 RETURNS jsonb
 LANGUAGE sql
 STABLE
AS $function$
  -- 한 달 확정 거래의 건수·회전액(차변 합)·체크섬. 잠글 때 남기고, 매일 검사가 다시 세어 견준다
  select jsonb_build_object(
    'txn_count', (select count(*) from ledger.txns t where t.book_id = p_book and t.state = 'posted'
                    and t.date >= p_month and t.date < (p_month + interval '1 month')::date),
    'turnover', coalesce(sum(greatest(l.amount, 0)), 0),
    'checksum', md5(coalesce(string_agg(t.id || ':' || l.n || ':' || l.account_id || ':' || l.amount || ':'
                                        || coalesce(l.entity_id::text, '') || ':' || coalesce(l.project_id::text, '') || ':' || t.date,
                                        ',' order by t.id, l.n), '')))
    from ledger.txns t join ledger.lines l on l.txn_id = t.id
   where t.book_id = p_book and t.state = 'posted' and t.date >= p_month and t.date < (p_month + interval '1 month')::date
$function$;
