CREATE OR REPLACE FUNCTION ledger.txn_get(p_id bigint)
 RETURNS jsonb
 LANGUAGE plpgsql
 STABLE
AS $function$
declare t ledger.txns;
begin
  select * into t from ledger.txns where id = p_id;
  if not found then return null; end if;
  return ledger.txn_json(t) || jsonb_build_object('events',
    (select coalesce(jsonb_agg(jsonb_build_object('action', action, 'actor', actor, 'detail', detail, 'at', at) order by id), '[]')
       from ledger.txn_events where txn_id = p_id));
end $function$;
