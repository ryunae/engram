CREATE OR REPLACE FUNCTION ledger.account_list(p_archived boolean)
 RETURNS jsonb
 LANGUAGE sql
 STABLE
AS $function$
  -- 계정 목록, 코드 차례. 보관한 계정은 p_archived 일 때만. lines 는 그 계정을 쓰는 줄 수(종류를 바꿀 수 있는지 화면이 본다)
  select coalesce(jsonb_agg(to_jsonb(a) - 'id' - 'book_id'
                            || jsonb_build_object('lines', (select count(*) from ledger.lines l where l.account_id = a.id))
                            order by a.code collate "C"), '[]')
    from ledger.accounts a where a.book_id = ledger.book_id() and (coalesce(p_archived, false) or not a.archived)
$function$;
