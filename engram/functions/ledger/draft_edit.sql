CREATE OR REPLACE FUNCTION ledger.draft_edit(p_self_host text, p_epoch integer, p_actor text, p_id bigint, p_version integer, p jsonb)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
declare
  t  ledger.txns;
  f  jsonb;
begin
  -- 초안을 통째로 고친다(머리 칸과 줄). 확정된 거래는 고치지 않는다(void 하거나 조정 거래)
  perform ledger.gate(p_self_host, p_epoch);
  select * into t from ledger.txns where id = p_id for update;
  if not found then raise exception 'kb_reject:not_found'; end if;
  if t.state <> 'draft' then raise exception 'kb_reject:not_draft'; end if;
  if t.version <> p_version then raise exception 'kb_reject:version_conflict'; end if;
  f := ledger.txn_fields(p);
  update ledger.txns
     set date = (f ->> 'date')::date, time = (f ->> 'time')::time, memo = f ->> 'memo', counterparty = f ->> 'counterparty',
         counterparty_item = (f ->> 'counterparty_item')::bigint, review = f ->> 'review',
         version = version + 1, updated_at = now()
   where id = p_id;
  perform ledger.put_lines(p_id, ledger.parse_lines(t.book_id, p));
  perform ledger.event(p_id, 'edit', p_actor, '{}');
  return ledger.txn_get(p_id);
end $function$;
