CREATE OR REPLACE FUNCTION ledger.txn_list(p_month date, p_state text, p_account text, p_waiting boolean, p_limit integer)
 RETURNS jsonb
 LANGUAGE sql
 STABLE
AS $function$
  -- 거래 목록, 새 날부터. p_month(그 달 1일)·p_state·p_account(계정 코드)로 좁힌다.
  -- p_waiting 이면 할 일만: 초안과 검토 필요(void 는 빼고)
  select coalesce(jsonb_agg(ledger.txn_json(t) order by t.date desc, t.id desc), '[]')
    from (select * from ledger.txns x
           where x.book_id = ledger.book_id()
             and (p_month is null or (x.date >= p_month and x.date < (p_month + interval '1 month')::date))
             and (p_state is null or x.state = p_state)
             and (not coalesce(p_waiting, false) or (x.state = 'draft' or (x.state = 'posted' and x.review = 'needs_review')))
             and (p_account is null or exists (select 1 from ledger.lines l join ledger.accounts a on a.id = l.account_id
                                                where l.txn_id = x.id and a.code = p_account))
           order by x.date desc, x.id desc
           limit greatest(1, least(coalesce(p_limit, 100), 1000))) t
$function$;
