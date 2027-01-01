CREATE OR REPLACE FUNCTION ledger.inbox_auto(p_self_host text, p_epoch integer, p_actor text, p jsonb)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
declare
  bk     smallint := ledger.book_id();
  ir     ledger.import_rows;
  pick   jsonb;
  acc    ledger.accounts;
  amt    bigint;
  d      jsonb;
  run    bigint;
  cnt    integer := 0;
  amt_sum bigint := 0;
  ids    bigint[] := '{}';
  drafts bigint[] := '{}';
begin
  -- 받은 내역 자동 확정: {expect}. 기다리는 받은 줄 중 ledger.inbox_pick 이 wait 없이 분류를 정한 줄을 모두 거래로 만들어 확정하고,
  -- 한 묶음(ledger.accept_runs)으로 남긴다. expect 는 화면이 보여 준 건수다. 그 사이 받은 줄이 바뀌어 수가 다르면 하나도 하지 않는다.
  -- 모두 되거나 하나도 안 된다. 소유자만(API 가 본다)
  perform ledger.gate(p_self_host, p_epoch);
  if jsonb_typeof(p) <> 'object' or coalesce(p ->> 'expect', '') !~ '^[1-9][0-9]{0,4}$' then
    raise exception 'kb_reject:invalid_change';
  end if;
  insert into ledger.accept_runs (book_id, actor) values (bk, p_actor) returning id into run;
  for ir in
    select r.* from ledger.import_rows r join ledger.imports im on im.id = r.import_id
     where im.book_id = bk and im.format = 'inbox' and r.state = 'new'
     order by (r.raw ->> 'date'), (r.raw ->> 'time') nulls first, r.import_id, r.row_no
       for update of r
  loop
    pick := ledger.inbox_pick(ir.raw);
    continue when pick ? 'wait';
    acc := ledger.instrument_of(ir.raw ->> 'instrument');
    amt := (ir.raw ->> 'amount')::bigint;
    d := ledger.draft(p_self_host, p_epoch, p_actor, jsonb_strip_nulls(jsonb_build_object(
           'date', ir.raw ->> 'date', 'time', ir.raw ->> 'time', 'counterparty', ir.raw ->> 'counterparty', 'memo', ir.raw ->> 'memo',
           'account', acc.code, 'category', pick ->> 'account', 'amount', amt, 'entity', pick ->> 'entity',
           'source', 'import', 'source_key', ir.dedupe_key, 'review', 'confirmed')));
    ids := ids || (d ->> 'id')::bigint;
    if d ->> 'state' = 'draft' then drafts := drafts || (d ->> 'id')::bigint; end if;
    update ledger.import_rows set state = 'drafted', txn_id = (d ->> 'id')::bigint, run_id = run, decided_by = p_actor, decided_at = now()
     where import_id = ir.import_id and row_no = ir.row_no;
    cnt := cnt + 1;
    amt_sum := amt_sum + amt;
  end loop;
  if cnt <> (p ->> 'expect')::integer then raise exception 'kb_reject:version_conflict'; end if;
  if cardinality(drafts) > 0 then perform ledger.post(p_self_host, p_epoch, p_actor, drafts); end if;
  update ledger.accept_runs set n = cnt, total = amt_sum where id = run;
  return jsonb_build_object('run', run, 'n', cnt, 'total', amt_sum, 'posted', to_jsonb(ids));
end $function$;
