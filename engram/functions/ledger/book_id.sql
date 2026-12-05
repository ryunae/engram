CREATE OR REPLACE FUNCTION ledger.book_id()
 RETURNS smallint
 LANGUAGE sql
 STABLE
AS $function$
  -- 1차에는 장부가 하나다(082 가 만든 줄). 법인처럼 통장이 따로인 주체가 생기면 장부를 고르는 인자를 더한다
  select min(id) from ledger.books
$function$;
