CREATE OR REPLACE FUNCTION ledger.opening(p_self_host text, p_epoch integer, p_actor text, p_account text, p_as_of date, p_balance bigint)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
declare
  bk     smallint := ledger.book_id();
  acc    ledger.accounts;
  eq     constant text := 'EQ.OPENING';
  eq_id  integer;
  before bigint;
  diff   bigint;
  first  date;
  sgn    integer;
  made   jsonb;
  nid    bigint;
begin
  -- 기초 잔액 맞추기. 통장·카드에서 본 그날 끝 잔액(p_balance, 부채는 갚을 돈을 +)을 잔액 확인점으로 남기고,
  -- 장부 잔액과 다르면 그 차이를 「기초 잔액」(EQ.OPENING, 자본) 거래로 확정한다. 날짜는 이 계정의 첫 거래 전날이라
  -- 그 뒤 모든 날의 잔액이 함께 맞는다. 다시 불러도 차이가 0 이면 거래를 더 만들지 않는다. 소유자만(API 가 본다)
  perform ledger.gate(p_self_host, p_epoch);
  if p_as_of is null or p_balance is null or abs(p_balance) > 100000000000000 then raise exception 'kb_reject:invalid_change'; end if;
  select * into acc from ledger.accounts where book_id = bk and code = p_account and type in ('asset', 'liability') and not archived;
  if not found then raise exception 'kb_reject:unknown_account'; end if;
  perform ledger.balance_put(p_self_host, p_epoch, p_actor, p_account, p_as_of, p_balance, 'manual');
  before := ledger.balance_at(acc.id, p_as_of);
  diff := p_balance - before;
  if diff = 0 then
    return jsonb_build_object('account', p_account, 'as_of', p_as_of, 'balance', p_balance, 'before', before, 'diff', 0, 'txn', null);
  end if;
  select id into eq_id from ledger.accounts where book_id = bk and code = eq;
  if eq_id is null then
    insert into ledger.accounts (book_id, code, name, type) values (bk, eq, '기초 잔액', 'equity') returning id into eq_id;
  end if;
  -- 기초 잔액 거래는 빼고 센다. 그래야 다시 맞출 때도 같은 날에 놓인다
  select min(t.date) into first
    from ledger.txns t join ledger.lines l on l.txn_id = t.id
   where l.account_id = acc.id and t.book_id = bk and t.state <> 'void'
     and not exists (select 1 from ledger.lines o where o.txn_id = t.id and o.account_id = eq_id);
  sgn := case when acc.type = 'asset' then 1 else -1 end;
  made := ledger.draft(p_self_host, p_epoch, p_actor, jsonb_build_object(
    'date', least(coalesce(first, p_as_of), p_as_of) - 1,
    'memo', '기초 잔액 맞춤(' || to_char(p_as_of, 'YYYY-MM-DD') || ' 잔액 ' || p_balance || '원 기준)',
    'lines', jsonb_build_array(jsonb_build_object('account', p_account, 'amount', sgn * diff),
                               jsonb_build_object('account', eq, 'amount', -sgn * diff))));
  nid := (made ->> 'id')::bigint;
  perform ledger.post(p_self_host, p_epoch, p_actor, array[nid]);
  return jsonb_build_object('account', p_account, 'as_of', p_as_of, 'balance', p_balance, 'before', before, 'diff', diff,
                            'txn', ledger.txn_get(nid));
end $function$;
