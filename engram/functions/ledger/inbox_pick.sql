CREATE OR REPLACE FUNCTION ledger.inbox_pick(p_raw jsonb)
 RETURNS jsonb
 LANGUAGE plpgsql
 STABLE
AS $function$
declare
  bk    smallint := ledger.book_id();
  acc   ledger.accounts := ledger.instrument_of(p_raw ->> 'instrument');
  amt   bigint := (p_raw ->> 'amount')::bigint;
  day   date := (p_raw ->> 'date')::date;
  cp    text := coalesce(p_raw ->> 'counterparty', '');
  lbl   text := btrim(coalesce(p_raw ->> 'category', ''));
  dir   text := case when amt < 0 then 'out' else 'in' end;
  rule  ledger.rules;
  cat   integer;
  ent   smallint;
  how   text;
  wait  text;
begin
  -- 받은 줄 하나를 자동으로 확정할 수 있는지와 그 분류. {account, entity, by: rule|map|name, wait}.
  -- 분류는 거래처 규칙 → 분류 짝(category_maps) → 같은 이름 계정(수입은 수입 계정, 지출은 지출 계정, 하나뿐일 때) 순서다.
  -- wait 가 있으면 사람이 본다: instrument(결제수단 모름), locked(마감한 달), same(장부에 같은 금액 거래),
  -- category(분류 못 정함), gateway(거래처가 결제 통로 이름뿐), large(금액이 books.auto_max 초과),
  -- door(바깥 문의 앱이 넣은 줄: 분류가 정해져도 주인이 하나씩 확정한다). 앞의 것이 먼저다
  rule := ledger.rule_for(cp, dir);
  if rule.id is not null then
    cat := rule.account_id; ent := rule.entity_id; how := 'rule';
  elsif lbl <> '' then
    select m.account_id, m.entity_id into cat, ent from ledger.category_maps m
     where m.book_id = bk and lower(m.label) = lower(lbl) and m.side = dir;
    if cat is not null then
      how := 'map';
    else
      select min(a.id) into cat from ledger.accounts a
       where a.book_id = bk and a.name = lbl and not a.archived and a.vat is null
         and a.type = case dir when 'in' then 'income' else 'expense' end
      having count(*) = 1;
      if cat is not null then how := 'name'; end if;
    end if;
  end if;
  -- 쓸 수 없는 계정(보관, 이관 보류, 결제수단과 같은 계정)이면 분류 없음으로 본다
  if cat is not null and (cat = acc.id or exists (select 1 from ledger.accounts a where a.id = cat
                                                   and (a.archived or a.code like '%.MIGRATE.HOLD'))) then
    cat := null; ent := null; how := null;
  end if;
  wait := case
    when acc.id is null then 'instrument'
    when ledger.locked(bk, day) then 'locked'
    when exists (select 1 from ledger.txns t join ledger.lines l on l.txn_id = t.id
                  where t.book_id = bk and t.state = 'posted' and l.account_id = acc.id and l.amount = amt
                    and t.date between day - 1 and day + 1
                    and not exists (select 1 from ledger.import_rows o where o.txn_id = t.id)) then 'same'
    when cat is null then 'category'
    when ledger.gateway(cp) then 'gateway'
    when abs(amt) > (select auto_max from ledger.books where id = bk) then 'large'
    when coalesce(p_raw -> 'door' = 'true'::jsonb, false) then 'door'
  end;
  return jsonb_strip_nulls(jsonb_build_object(
    'account', (select code from ledger.accounts where id = cat),
    'entity', (select code from ledger.entities where id = ent),
    'by', how, 'wait', wait));
end $function$;
