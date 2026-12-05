CREATE OR REPLACE FUNCTION ledger.instrument_of(p_label text)
 RETURNS ledger.accounts
 LANGUAGE sql
 STABLE
AS $function$
  -- 결제수단 이름에 이은 계정(보관하지 않은 것). 없으면 빈 줄
  select a.* from ledger.instruments i join ledger.accounts a on a.id = i.account_id
   where i.book_id = ledger.book_id() and lower(i.label) = lower(btrim(p_label)) and not a.archived
$function$;
