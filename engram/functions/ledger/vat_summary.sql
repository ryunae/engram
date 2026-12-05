CREATE OR REPLACE FUNCTION ledger.vat_summary(p_year integer, p_entity text)
 RETURNS jsonb
 LANGUAGE plpgsql
 STABLE
AS $function$
declare
  en  smallint := ledger.entity_of(p_entity);
  y0  date;
  out jsonb;
begin
  -- 부가세 요약(참고용, 신고서가 아니다). 한 해를 분기로, 그리고 과세기간(1기 1~6월, 2기 7~12월)으로 묶는다.
  -- 세액은 vat 가 달린 계정의 줄로 센다: 매출세액 = 부가세예수금(output) 대변, 매입세액 = 부가세대급금(input) 차변. 되돌림(반품)은 부호로 빠진다.
  -- 공급가액은 세액 줄이 있는 거래의 수익 줄(매출)·비용 줄(매입)이다. 설비처럼 자산으로 산 것은 세액에만 들어간다.
  -- 정산 거래(수익·비용 줄 없이 예수금을 차변에, 또는 대급금을 대변에 둔 거래, 곧 신고 뒤 납부·환급)는 세지 않는다.
  -- p_entity 를 주면 그 주체가 달린 줄만. 확정 거래만 센다
  if p_year is null or p_year not between 2000 and 2099 then raise exception 'kb_reject:invalid_change'; end if;
  y0 := make_date(p_year, 1, 1);
  with ls as (
    select t.id as txn, extract(quarter from t.date)::int as q, a.type, a.vat, l.amount
      from ledger.txns t
      join ledger.lines l on l.txn_id = t.id
      join ledger.accounts a on a.id = l.account_id
     where t.book_id = ledger.book_id() and t.state = 'posted' and t.date >= y0 and t.date < (y0 + interval '1 year')::date
       and (en is null or l.entity_id = en)),
  tx as (
    select txn, min(q) as q,
           bool_or(vat = 'output') as has_out, bool_or(vat = 'input') as has_in,
           bool_or(type in ('income', 'expense')) as has_pl,
           bool_or((vat = 'output' and amount > 0) or (vat = 'input' and amount < 0)) as reverses
      from ls group by txn),
  counted as (select * from tx where (has_out or has_in) and (has_pl or not reverses)),
  qs as (
    select q.n as q,
           coalesce(-sum(ls.amount) filter (where ls.vat = 'output'), 0) as output_tax,
           coalesce(sum(ls.amount) filter (where ls.vat = 'input'), 0) as input_tax,
           coalesce(-sum(ls.amount) filter (where ls.type = 'income' and c.has_out), 0) as sales_supply,
           coalesce(sum(ls.amount) filter (where ls.type = 'expense' and c.has_in), 0) as purchase_supply,
           count(distinct c.txn) filter (where c.has_out) as sales_txns,
           count(distinct c.txn) filter (where c.has_in) as purchase_txns
      from generate_series(1, 4) q(n)
      left join counted c on c.q = q.n
      left join ls on ls.txn = c.txn
     group by q.n),
  part as (
    select 'Q' || q as label, q as a, q as b from qs
    union all select 'H1', 1, 2
    union all select 'H2', 3, 4)
  select jsonb_build_object(
    'year', p_year, 'entity', p_entity,
    'vat_accounts', jsonb_build_object(
      'input', (select code from ledger.accounts where book_id = ledger.book_id() and vat = 'input' and not archived),
      'output', (select code from ledger.accounts where book_id = ledger.book_id() and vat = 'output' and not archived)),
    'periods', (select jsonb_agg(jsonb_build_object(
                  'period', p.label,
                  'from', make_date(p_year, p.a * 3 - 2, 1), 'to', (make_date(p_year, p.b * 3 - 2, 1) + interval '3 months - 1 day')::date,
                  'output_tax', s.output_tax, 'input_tax', s.input_tax, 'net', s.output_tax - s.input_tax,
                  'sales_supply', s.sales_supply, 'purchase_supply', s.purchase_supply,
                  'sales_txns', s.sales_txns, 'purchase_txns', s.purchase_txns)
                order by p.label like 'H%', p.a)
                  from part p
                  cross join lateral (
                    select sum(output_tax) as output_tax, sum(input_tax) as input_tax, sum(sales_supply) as sales_supply,
                           sum(purchase_supply) as purchase_supply, sum(sales_txns) as sales_txns, sum(purchase_txns) as purchase_txns
                      from qs where qs.q between p.a and p.b) s),
    'settlements', (select count(*) from tx where (has_out or has_in) and not has_pl and reverses),
    'drafts', (select count(*) from ledger.txns t where t.book_id = ledger.book_id() and t.state = 'draft'
                 and t.date >= y0 and t.date < (y0 + interval '1 year')::date))
    into out;
  return out;
end $function$;
