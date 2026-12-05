CREATE OR REPLACE FUNCTION ledger.locked(p_book smallint, p_date date)
 RETURNS boolean
 LANGUAGE sql
 STABLE
AS $function$
  select exists (select 1 from ledger.periods
                  where book_id = p_book and month = date_trunc('month', p_date)::date and status = 'locked')
$function$;
