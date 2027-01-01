CREATE OR REPLACE FUNCTION ledger.redo(p_self_host text, p_epoch integer, p_actor text, p_id bigint, p_version integer, p jsonb)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
declare
  t      ledger.txns;
  q      jsonb;
  made   jsonb;
  nid    bigint;
  reason text := coalesce(nullif(btrim(p ->> 'reason'), ''), '고쳐 다시 넣음');
begin
  -- 확정 거래를 고친다: 고친 거래를 새로 확정하고(source adjust, adjusts 원 거래) 원 거래를 void 한다. 셋이 한 번에 되거나 하나도 안 된다.
  -- p 는 초안과 같은 꼴(가계부식 account·category·amount 또는 lines). 줄을 안 주면 원 거래 줄을 그대로 쓰고, 날짜·메모·거래처도 안 주면 원 거래 값이다.
  -- 새 거래는 검토가 끝난 것(confirmed)이다. 잠긴 달이면 트리거가 거절한다(그때는 열린 달에 조정 거래). 소유자만(API 가 본다)
  perform ledger.gate(p_self_host, p_epoch);
  if jsonb_typeof(p) <> 'object' or length(reason) > 200 then raise exception 'kb_reject:invalid_change'; end if;
  select * into t from ledger.txns where id = p_id for update;
  if not found then raise exception 'kb_reject:not_found'; end if;
  if t.state <> 'posted' then raise exception 'kb_reject:not_posted'; end if;
  if t.version <> p_version then raise exception 'kb_reject:version_conflict'; end if;
  q := jsonb_build_object('date', t.date, 'time', to_char(t.time, 'HH24:MI:SS'), 'memo', t.memo, 'counterparty', t.counterparty,
                          'counterparty_item', t.counterparty_item)
       || (p - 'reason' - 'source' - 'source_key' - 'adjusts' - 'review')
       || jsonb_build_object('source', 'adjust', 'adjusts', t.id, 'review', 'confirmed');
  if not (p ? 'lines' or p ? 'account' or p ? 'category' or p ? 'amount') then
    q := q || jsonb_build_object('lines', (
      select jsonb_agg(jsonb_strip_nulls(jsonb_build_object(
               'account', a.code, 'amount', l.amount, 'entity', e.code, 'project_id', l.project_id, 'memo', nullif(l.memo, ''),
               'amount_original', l.amount_original, 'currency_original', l.currency_original, 'fx_rate', l.fx_rate)) order by l.n)
        from ledger.lines l join ledger.accounts a on a.id = l.account_id left join ledger.entities e on e.id = l.entity_id
       where l.txn_id = t.id));
  end if;
  made := ledger.draft(p_self_host, p_epoch, p_actor, q);
  nid := (made ->> 'id')::bigint;
  perform ledger.post(p_self_host, p_epoch, p_actor, array[nid]);
  perform ledger.void(p_self_host, p_epoch, p_actor, p_id, p_version, reason);
  return jsonb_build_object('txn', ledger.txn_get(nid), 'voided', p_id);
end $function$;
