CREATE OR REPLACE FUNCTION ledger.lock_check(p_month date)
 RETURNS jsonb
 LANGUAGE plpgsql
 STABLE
AS $function$
declare
  bk   smallint := ledger.book_id();
  m0   date := date_trunc('month', p_month)::date;
  m1   date := (date_trunc('month', p_month) + interval '1 month')::date;
  drafts   integer;
  waiting  integer;
  receipts integer;
  bal      jsonb;
  auto     integer;
  inbox    integer;
begin
  -- 달을 잠글 수 있는지. 막는 것: 초안, 검토 필요 확정 거래, 잔액 확인점 불일치, 사업 비용 줄의 영수증 누락
  select count(*) into drafts from ledger.txns where book_id = bk and date >= m0 and date < m1 and state = 'draft';
  select count(*) into waiting from ledger.txns
   where book_id = bk and date >= m0 and date < m1 and state = 'posted' and review = 'needs_review';
  select count(distinct t.id) into receipts
    from ledger.txns t join ledger.lines l on l.txn_id = t.id
    join ledger.accounts a on a.id = l.account_id join ledger.entities e on e.id = l.entity_id
   where t.book_id = bk and t.date >= m0 and t.date < m1 and t.state = 'posted' and a.type = 'expense' and e.kind = 'business'
     and not exists (select 1 from ledger.receipts r where r.txn_id = t.id);
  select coalesce(jsonb_agg(jsonb_build_object('account', a.code, 'name', a.name, 'as_of', b.as_of, 'balance', b.balance,
                                               'ledger', ledger.balance_at(a.id, b.as_of)) order by a.code collate "C", b.as_of), '[]')
    into bal
    from ledger.balances b join ledger.accounts a on a.id = b.account_id
   where a.book_id = bk and b.as_of >= m0 and b.as_of < m1 and b.balance <> ledger.balance_at(a.id, b.as_of);
  -- 알림만(막지 않음): 받은 내역 한 번에 확정으로 들어간 확정 거래 수, 이 달 날짜인데 아직 정하지 않은 받은 줄 수
  select count(distinct t.id) into auto from ledger.txns t join ledger.import_rows ir on ir.txn_id = t.id
   where t.book_id = bk and t.date >= m0 and t.date < m1 and t.state = 'posted' and ir.run_id is not null;
  select count(*) into inbox from ledger.import_rows ir join ledger.imports im on im.id = ir.import_id
   where im.book_id = bk and im.format = 'inbox' and ir.state = 'new'
     and (ir.raw ->> 'date') >= to_char(m0, 'YYYY-MM-DD') and (ir.raw ->> 'date') < to_char(m1, 'YYYY-MM-DD');
  return jsonb_build_object(
    'month', to_char(m0, 'YYYY-MM'), 'locked', ledger.locked(bk, m0),
    'drafts', drafts, 'needs_review', waiting, 'missing_receipts', receipts, 'balance_mismatch', bal, 'auto', auto, 'inbox_new', inbox,
    'ok', drafts = 0 and waiting = 0 and receipts = 0 and jsonb_array_length(bal) = 0);
end $function$;
