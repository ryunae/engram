CREATE OR REPLACE FUNCTION ledger.inbox_accept(p_self_host text, p_epoch integer, p_actor text, p jsonb)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
declare
  bk      smallint := ledger.book_id();
  it      jsonb;
  ir      ledger.import_rows;
  acc     ledger.accounts;
  rule    ledger.rules;
  cat     text;
  ent     text;
  amt     bigint;
  side    text;
  sides   text[] := '{}';
  d       jsonb;
  ids     bigint[] := '{}';
  drafts  bigint[] := '{}';
  has_cat boolean := nullif(p ->> 'category', '') is not null;
  has_ent boolean := p ? 'entity';
  made    jsonb;
begin
  -- 받은 내역 확정: {rows:[{import_id, row_no}] 1~500, category?, entity?, pattern?}. 줄마다 결제수단 계정과 분류 계정으로
  -- 가계부식 거래를 만들어 바로 확정한다(source import, source_key 는 받은 줄의 열쇠). category 가 없으면 거래처 규칙의 계정을,
  -- entity 키가 없으면 규칙의 주체를 쓴다(entity: null 은 주체 없음). pattern 을 주면 그 분류를 거래처 규칙으로 남긴다.
  -- 모두 되거나 하나도 안 된다. 소유자만(API 가 본다)
  perform ledger.gate(p_self_host, p_epoch);
  if jsonb_typeof(p) <> 'object' or jsonb_typeof(p -> 'rows') <> 'array' or jsonb_array_length(p -> 'rows') not between 1 and 500
     or (p ? 'category' and jsonb_typeof(p -> 'category') not in ('string', 'null'))
     or (has_ent and jsonb_typeof(p -> 'entity') not in ('string', 'null'))
     or (p ? 'pattern' and jsonb_typeof(p -> 'pattern') not in ('string', 'null')) then
    raise exception 'kb_reject:invalid_change';
  end if;
  for it in select value from jsonb_array_elements(p -> 'rows') loop
    if jsonb_typeof(it) <> 'object' or (it ->> 'import_id') !~ '^[1-9][0-9]{0,17}$' or (it ->> 'row_no') !~ '^[1-9][0-9]{0,8}$' then
      raise exception 'kb_reject:invalid_change';
    end if;
    select r.* into ir from ledger.import_rows r join ledger.imports im on im.id = r.import_id
     where r.import_id = (it ->> 'import_id')::bigint and r.row_no = (it ->> 'row_no')::integer and im.book_id = bk and im.format = 'inbox'
       for update of r;
    if not found then raise exception 'kb_reject:not_found'; end if;
    if ir.state <> 'new' then raise exception 'kb_reject:not_waiting'; end if;
    acc := ledger.instrument_of(ir.raw ->> 'instrument');
    if acc.id is null then raise exception 'kb_reject:unknown_instrument'; end if;
    amt := (ir.raw ->> 'amount')::bigint;
    side := case when amt < 0 then 'out' else 'in' end;
    if not side = any(sides) then sides := sides || side; end if;
    rule := ledger.rule_for(coalesce(ir.raw ->> 'counterparty', ''), side);
    cat := case when has_cat then p ->> 'category' else (select code from ledger.accounts where id = rule.account_id) end;
    if cat is null then raise exception 'kb_reject:no_category'; end if;
    if cat = acc.code or cat like '%.MIGRATE.HOLD' then raise exception 'kb_reject:invalid_change'; end if;
    ent := case when has_ent then nullif(p ->> 'entity', '') else (select code from ledger.entities where id = rule.entity_id) end;
    d := ledger.draft(p_self_host, p_epoch, p_actor, jsonb_strip_nulls(jsonb_build_object(
           'date', ir.raw ->> 'date', 'time', ir.raw ->> 'time', 'counterparty', ir.raw ->> 'counterparty', 'memo', ir.raw ->> 'memo',
           'account', acc.code, 'category', cat, 'amount', amt, 'entity', ent,
           'source', 'import', 'source_key', ir.dedupe_key, 'review', 'confirmed')));
    ids := ids || (d ->> 'id')::bigint;
    if d ->> 'state' = 'draft' then drafts := drafts || (d ->> 'id')::bigint; end if;
    update ledger.import_rows set state = 'drafted', txn_id = (d ->> 'id')::bigint, decided_by = p_actor, decided_at = now()
     where import_id = ir.import_id and row_no = ir.row_no;
  end loop;
  if cardinality(drafts) > 0 then perform ledger.post(p_self_host, p_epoch, p_actor, drafts); end if;
  if nullif(btrim(p ->> 'pattern'), '') is not null then
    if cardinality(sides) <> 1 or not (has_cat or (has_ent and nullif(p ->> 'entity', '') is not null)) then
      raise exception 'kb_reject:invalid_change';
    end if;
    made := ledger.rule_put(p_self_host, p_epoch, p_actor, jsonb_strip_nulls(jsonb_build_object(
              'pattern', btrim(p ->> 'pattern'), 'side', sides[1],
              'account', case when has_cat then p ->> 'category' end, 'entity', case when has_ent then nullif(p ->> 'entity', '') end)));
  end if;
  return jsonb_build_object('posted', to_jsonb(ids), 'rule', made);
end $function$;
