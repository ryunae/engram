CREATE OR REPLACE FUNCTION ledger.migrate_report(p_expect jsonb)
 RETURNS jsonb
 LANGUAGE plpgsql
 STABLE
AS $function$
declare
  bk   smallint := ledger.book_id();
  got  jsonb;
  diff jsonb := '[]';
  k    text;
  bad  integer;
  lone integer;
begin
  -- 옛 원장 이관(ledger.migrate)을 장부에 들어간 줄에서 다시 센다. 플랜의 숫자를 믿지 않고 DB 에 있는 것만 센다.
  --   rows·sum: 옛 원장 줄 수와 금액 합(ledger.legacy)
  --   income: 수익 계정 줄 합의 부호 반대, expense: 비용 계정 줄 합(배우자 분담 계정 EXP.OFFSET.SPOUSE 빼고)
  --   offset: 배우자 분담 계정 줄 합의 부호 반대, debt: DEBT.* 부채 계정 줄 합(갚으면 차변 +)
  -- 손익 숫자는 이관 거래(source migrate, posted)만 센다. p_expect 와 하나라도 다르면 ok 가 거짓이다
  with l as (
    select a.code, a.type, l.amount
      from ledger.lines l join ledger.txns t on t.id = l.txn_id join ledger.accounts a on a.id = l.account_id
     where t.book_id = bk and t.source = 'migrate' and t.state = 'posted'
  )
  select jsonb_build_object(
    'rows', (select count(*) from ledger.legacy),
    'sum', (select coalesce(sum(amount_krw), 0) from ledger.legacy),
    'income', (select coalesce(-sum(amount), 0) from l where type = 'income'),
    'expense', (select coalesce(sum(amount), 0) from l where type = 'expense' and code <> 'EXP.OFFSET.SPOUSE'),
    'offset', (select coalesce(-sum(amount), 0) from l where code = 'EXP.OFFSET.SPOUSE'),
    'debt', (select coalesce(sum(amount), 0) from l where type = 'liability' and code like 'DEBT.%'))
    into got;
  for k in select jsonb_object_keys(got) loop
    if p_expect -> k is distinct from got -> k then
      diff := diff || jsonb_build_object('key', k, 'expect', p_expect -> k, 'got', got -> k);
    end if;
  end loop;
  -- 줄 합이 0 이 아닌 이관 거래, 거래가 없는 옛 줄(중복 줄은 거래가 없어야 한다)
  select count(*) into bad from (
    select t.id from ledger.txns t join ledger.lines l on l.txn_id = t.id
     where t.book_id = bk and t.source = 'migrate' group by t.id having sum(l.amount) <> 0) x;
  select count(*) into lone from ledger.legacy
   where (txn_id is null) <> (flow_type = 'duplicate');
  return jsonb_build_object(
    'got', got, 'expect', p_expect, 'diff', diff, 'unbalanced', bad, 'unlinked', lone,
    'txns', (select count(*) from ledger.txns where book_id = bk and source = 'migrate' and state = 'posted'),
    'needs_review', (select count(*) from ledger.txns where book_id = bk and source = 'migrate' and state = 'posted'
                       and review = 'needs_review'),
    'months', (select coalesce(jsonb_object_agg(m, n order by m), '{}') from (
                 select to_char(date, 'YYYY-MM') m, count(*) n from ledger.txns
                  where book_id = bk and source = 'migrate' and state = 'posted' group by 1) x),
    'ok', jsonb_array_length(diff) = 0 and bad = 0 and lone = 0);
end $function$;
