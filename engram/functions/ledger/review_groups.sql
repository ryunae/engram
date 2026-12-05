CREATE OR REPLACE FUNCTION ledger.review_groups()
 RETURNS jsonb
 LANGUAGE sql
 STABLE
AS $function$
  -- 검토 필요인 확정 거래를 (거래처, 방향, 분류 계정, 주체)로 묶는다. 검토 화면이 묶음마다 「한 번에 고치기」를 단다.
  -- 묶는 거래: 줄이 둘(1줄 통장·카드, 2줄 분류)이고 이관 보류·부가세 줄이 없으며 거래처가 결제 통로 이름뿐이 아닌 것.
  -- 나머지(초안, 이관 보류, 여러 줄, 결제 통로)는 화면이 하나씩 보인다.
  -- 묶음마다 맞는 규칙(ledger.rule_for)이 있으면 rule 로 싣는다(제안일 뿐 거래는 바꾸지 않는다). 큰 묶음부터
  with cand as (
    select t.id, t.version, t.date, btrim(t.counterparty) as cp, l1.amount as money, l2.account_id as acc, l2.entity_id as ent,
           case when l1.amount < 0 then 'out' else 'in' end as side
      from ledger.txns t
      join ledger.lines l1 on l1.txn_id = t.id and l1.n = 1
      join ledger.lines l2 on l2.txn_id = t.id and l2.n = 2
     where t.book_id = ledger.book_id() and t.state = 'posted' and t.review = 'needs_review'
       and not ledger.gateway(t.counterparty)
       and not exists (select 1 from ledger.lines x join ledger.accounts a on a.id = x.account_id
                        where x.txn_id = t.id and (x.n > 2 or a.code like '%.MIGRATE.HOLD' or a.vat is not null))),
  g as (
    select cp, side, acc, ent, count(*) as n, sum(money) as total,
           jsonb_agg(jsonb_build_object('id', id, 'version', version, 'date', date, 'amount', money) order by date desc, id desc) as items
      from cand group by cp, side, acc, ent)
  select coalesce(jsonb_agg(jsonb_build_object(
           'counterparty', g.cp, 'side', g.side, 'account', a.code, 'account_name', a.name, 'account_type', a.type,
           'entity', e.code, 'entity_name', e.name, 'n', g.n, 'total', g.total, 'items', g.items,
           'rule', (select case when r.id is null then null else ledger.rule_json(r) end from ledger.rule_for(g.cp, g.side) r))
         order by g.n desc, abs(g.total) desc, g.cp collate "C"), '[]')
    from g join ledger.accounts a on a.id = g.acc left join ledger.entities e on e.id = g.ent
$function$;
