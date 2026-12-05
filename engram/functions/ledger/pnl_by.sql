CREATE OR REPLACE FUNCTION ledger.pnl_by(p_by text, p_from date, p_to date, p_entity text)
 RETURNS jsonb
 LANGUAGE plpgsql
 STABLE
AS $function$
declare
  en  smallint := ledger.entity_of(p_entity);
  out jsonb;
begin
  -- 프로젝트별(p_by = 'project') 또는 거래처별(p_by = 'counterparty') 손익. p_from·p_to 는 날짜, 둘 다 들어간다.
  -- 확정 거래의 수익·비용 줄만 센다(부호는 ledger.pnl_months 와 같다).
  -- 프로젝트는 줄의 project_id, 거래처는 거래의 counterparty_item(있으면) 아니면 counterparty 글자로 묶는다.
  -- key 는 'item:<번호>' 나 'text:<거래처 글자>'. 묶을 것이 없는 줄은 key 가 null 인 한 줄로 모은다. 이름은 지금의 core.items 제목이고, 지운 항목은 이름이 null 이다
  if p_by not in ('project', 'counterparty') then raise exception 'kb_reject:invalid_change'; end if;
  with ls as (
    select case when p_by = 'project' then 'item:' || l.project_id
                else coalesce('item:' || t.counterparty_item, 'text:' || nullif(t.counterparty, '')) end as key,
           case when p_by = 'project' then l.project_id else t.counterparty_item end as item,
           case when p_by = 'counterparty' and t.counterparty_item is null then nullif(t.counterparty, '') end as label,
           t.id as txn, a.type,
           case when a.type = 'income' then -l.amount else l.amount end as v
      from ledger.txns t
      join ledger.lines l on l.txn_id = t.id
      join ledger.accounts a on a.id = l.account_id and a.type in ('income', 'expense')
     where t.book_id = ledger.book_id() and t.state = 'posted' and t.date between p_from and p_to
       and (en is null or l.entity_id = en)),
  g as (
    select key, max(item) as item, max(label) as label,
           coalesce(sum(v) filter (where type = 'income'), 0) as income,
           coalesce(sum(v) filter (where type = 'expense'), 0) as expense,
           count(distinct txn) as txns
      from ls group by key)
  select jsonb_build_object(
    'by', p_by, 'from', p_from, 'to', p_to, 'entity', p_entity,
    'rows', coalesce(jsonb_agg(jsonb_build_object(
              'key', g.key, 'item', g.item, 'name', coalesce(i.title, g.label),
              'income', g.income, 'expense', g.expense, 'net', g.income - g.expense, 'txns', g.txns)
            order by (g.key is null), g.income - g.expense desc, g.key collate "C"), '[]'),
    'total', jsonb_build_object('income', coalesce(sum(g.income), 0), 'expense', coalesce(sum(g.expense), 0),
                                'net', coalesce(sum(g.income - g.expense), 0)))
    into out
    from g left join core.items i on i.id = g.item;
  return out;
end $function$;
