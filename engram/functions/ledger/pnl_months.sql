CREATE OR REPLACE FUNCTION ledger.pnl_months(p_from date, p_to date, p_entity text)
 RETURNS jsonb
 LANGUAGE sql
 STABLE
AS $function$
  -- 월별 손익. p_from·p_to 는 달(그 달 1일), 둘 다 들어간다. 확정 거래의 수익·비용 계정 줄만 센다.
  -- 수익은 대변이라 부호를 뒤집어 + 로, 비용은 차변 그대로 + 로 보인다. 순이익 = 수익 − 비용.
  -- p_entity(주체 코드)를 주면 그 주체가 달린 줄만. 계정마다 달별 금액도 준다(개인 쪽 분류별 지출로도 쓴다)
  with ms as (
    select gs::date as month, row_number() over (order by gs) as i
      from generate_series(date_trunc('month', p_from), date_trunc('month', p_to), interval '1 month') gs),
  en as (select ledger.entity_of(p_entity) as id),
  ls as (
    select date_trunc('month', t.date)::date as month, a.code, a.name, a.type,
           case when a.type = 'income' then -l.amount else l.amount end as v
      from ledger.txns t
      join ledger.lines l on l.txn_id = t.id
      join ledger.accounts a on a.id = l.account_id and a.type in ('income', 'expense')
     where t.book_id = ledger.book_id() and t.state = 'posted'
       and t.date >= date_trunc('month', p_from) and t.date < date_trunc('month', p_to) + interval '1 month'
       and ((select id from en) is null or l.entity_id = (select id from en))),
  acc as (
    select k.code, k.name, k.type,
           (select sum(v) from ls where ls.code = k.code) as total,
           (select jsonb_agg(coalesce((select sum(v) from ls where ls.code = k.code and ls.month = ms.month), 0) order by ms.i)
              from ms) as months
      from (select distinct code, name, type from ls) k),
  mon as (
    select ms.month, ms.i,
           coalesce(sum(ls.v) filter (where ls.type = 'income'), 0) as income,
           coalesce(sum(ls.v) filter (where ls.type = 'expense'), 0) as expense
      from ms left join ls on ls.month = ms.month
     group by ms.month, ms.i)
  select jsonb_build_object(
    'from', to_char(date_trunc('month', p_from), 'YYYY-MM'), 'to', to_char(date_trunc('month', p_to), 'YYYY-MM'),
    'entity', p_entity,
    'months', (select jsonb_agg(jsonb_build_object('month', to_char(month, 'YYYY-MM'), 'income', income, 'expense', expense,
                                                   'net', income - expense) order by i) from mon),
    'accounts', (select coalesce(jsonb_agg(jsonb_build_object('account', code, 'name', name, 'type', type, 'total', total, 'months', months)
                                           order by type desc, code collate "C"), '[]') from acc),
    'total', (select jsonb_build_object('income', sum(income), 'expense', sum(expense), 'net', sum(income) - sum(expense)) from mon),
    -- 아직 확정하지 않은 초안은 보고서에 없다. 몇 건인지 알린다
    'drafts', (select count(*) from ledger.txns t where t.book_id = ledger.book_id() and t.state = 'draft'
                 and t.date >= date_trunc('month', p_from) and t.date < date_trunc('month', p_to) + interval '1 month'))
$function$;
