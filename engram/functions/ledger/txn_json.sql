CREATE OR REPLACE FUNCTION ledger.txn_json(t ledger.txns)
 RETURNS jsonb
 LANGUAGE sql
 STABLE
AS $function$
  -- 거래 하나와 그 줄. 목록과 하나 읽기가 같은 꼴을 쓴다
  select jsonb_build_object(
    'id', t.id, 'date', t.date, 'time', to_char(t.time, 'HH24:MI:SS'), 'memo', t.memo, 'counterparty', t.counterparty,
    'counterparty_item', t.counterparty_item, 'state', t.state, 'review', t.review, 'source', t.source,
    'source_key', t.source_key, 'adjusts', t.adjusts, 'actor', t.actor, 'posted_by', t.posted_by, 'posted_at', t.posted_at,
    'voided_by', t.voided_by, 'voided_at', t.voided_at, 'void_reason', t.void_reason, 'version', t.version,
    'lines', (select coalesce(jsonb_agg(jsonb_strip_nulls(jsonb_build_object(
                'n', l.n, 'account', a.code, 'account_name', a.name, 'type', a.type, 'vat', a.vat, 'amount', l.amount,
                'entity', e.code, 'project_id', l.project_id, 'memo', nullif(l.memo, ''),
                'amount_original', l.amount_original, 'currency_original', l.currency_original, 'fx_rate', l.fx_rate))
              order by l.n), '[]')
                from ledger.lines l join ledger.accounts a on a.id = l.account_id left join ledger.entities e on e.id = l.entity_id
               where l.txn_id = t.id),
    'receipts', (select coalesce(jsonb_agg(f.info order by r.file_id), '[]')
                   from ledger.receipts r cross join lateral (select ledger.file_info(r.file_id) as info) f
                  where r.txn_id = t.id and f.info is not null))
$function$;
