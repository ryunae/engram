CREATE OR REPLACE FUNCTION ledger.txn_find(p_q text, p_from date, p_to date, p_account text, p_min bigint, p_max bigint, p_state text, p_limit integer)
 RETURNS jsonb
 LANGUAGE sql
 STABLE
AS $function$
  -- 거래 찾기, 새 날부터. 빈 거름은 보지 않는다.
  -- p_q: 거래처·메모·줄 메모·계정 이름에 그 말이 든 거래(대소문자 무시). 숫자만이면(쉼표 빼고) 그 금액인 거래도 함께.
  -- p_from·p_to: 날짜(둘 다 넣어 센다). p_account: 계정 코드. p_min·p_max: 금액(줄 금액의 절댓값, 부가세 줄 빼고).
  -- 답은 {rows, more}. more 는 p_limit 보다 많아 뒤가 잘렸다는 뜻이다
  with q as (
    select nullif(btrim(coalesce(p_q, '')), '') as q,
           case when btrim(coalesce(p_q, '')) ~ '^[0-9][0-9,]*$' and length(replace(btrim(p_q), ',', '')) <= 15
                then replace(btrim(p_q), ',', '')::bigint end as n,
           greatest(1, least(coalesce(p_limit, 100), 1000)) as lim
  ), hit as (
    select x.* from ledger.txns x, q
     where x.book_id = ledger.book_id()
       and (p_from is null or x.date >= p_from)
       and (p_to is null or x.date <= p_to)
       and (p_state is null or x.state = p_state)
       and (p_account is null or exists (select 1 from ledger.lines l join ledger.accounts a on a.id = l.account_id
                                          where l.txn_id = x.id and a.code = p_account))
       and (p_min is null and p_max is null
            or exists (select 1 from ledger.lines l join ledger.accounts a on a.id = l.account_id
                        where l.txn_id = x.id and a.vat is null
                          and (p_min is null or abs(l.amount) >= p_min)
                          and (p_max is null or abs(l.amount) <= p_max)))
       and (q.q is null
            or strpos(lower(x.counterparty), lower(q.q)) > 0
            or strpos(lower(x.memo), lower(q.q)) > 0
            or exists (select 1 from ledger.lines l join ledger.accounts a on a.id = l.account_id
                        where l.txn_id = x.id
                          and (strpos(lower(l.memo), lower(q.q)) > 0
                               or strpos(lower(a.name), lower(q.q)) > 0
                               or (q.n is not null and a.vat is null and abs(l.amount) = q.n))))
     order by x.date desc, x.id desc
     limit (select lim + 1 from q)
  )
  select jsonb_build_object(
    'rows', coalesce((select jsonb_agg(ledger.txn_json(t) order by t.date desc, t.id desc)
                        from (select * from hit order by date desc, id desc limit (select lim from q)) t), '[]'),
    'more', (select count(*) from hit) > (select lim from q))
$function$;
