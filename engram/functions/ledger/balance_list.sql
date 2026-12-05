CREATE OR REPLACE FUNCTION ledger.balance_list()
 RETURNS jsonb
 LANGUAGE sql
 STABLE
AS $function$
  -- 통장·카드(자산·부채 계정)마다 오늘 장부 잔액과 마지막 잔액 확인점(그날 장부 잔액과 함께). 기초 잔액 화면이 쓴다
  select coalesce(jsonb_agg(jsonb_build_object(
           'code', a.code, 'name', a.name, 'type', a.type, 'institution', a.institution,
           'now', ledger.balance_at(a.id, current_date),
           'checked', (select jsonb_build_object('as_of', b.as_of, 'balance', b.balance, 'ledger', ledger.balance_at(a.id, b.as_of))
                         from ledger.balances b where b.account_id = a.id order by b.as_of desc limit 1))
         order by a.type, a.code collate "C"), '[]')
    from ledger.accounts a
   where a.book_id = ledger.book_id() and not a.archived and a.type in ('asset', 'liability') and a.vat is null
$function$;
