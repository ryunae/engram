CREATE OR REPLACE FUNCTION ledger.event(p_txn bigint, p_action text, p_actor text, p_detail jsonb)
 RETURNS void
 LANGUAGE sql
AS $function$
  insert into ledger.txn_events (txn_id, action, actor, detail) values (p_txn, p_action, p_actor, coalesce(p_detail, '{}'))
$function$;
