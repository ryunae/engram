CREATE OR REPLACE FUNCTION ledger.rule_list()
 RETURNS jsonb
 LANGUAGE sql
 STABLE
AS $function$
  -- 쓰는 규칙(보관하지 않은 것), 거래처 글 차례
  select coalesce(jsonb_agg(ledger.rule_json(r) order by lower(r.pattern) collate "C", r.side), '[]')
    from ledger.rules r where r.book_id = ledger.book_id() and not r.archived
$function$;
