CREATE OR REPLACE FUNCTION ledger.reclass(p_self_host text, p_epoch integer, p_actor text, p jsonb)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
declare
  it      jsonb;
  t       ledger.txns;
  l1      ledger.lines;
  l2      ledger.lines;
  side    text;
  sides   text[] := '{}';
  acc     ledger.accounts;
  ent     smallint;
  new_acc integer;
  new_ent smallint;
  q       jsonb;
  changed integer := 0;
  kept    integer := 0;
  rule    jsonb;
  has_acc boolean := nullif(p ->> 'account', '') is not null;
  has_ent boolean := p ? 'entity';
  reason  text := coalesce(nullif(btrim(p ->> 'reason'), ''), '검토 묶음에서 고침');
  unver   boolean := coalesce(p ->> 'unverified', 'false') = 'true';
begin
  -- 검토 필요인 확정 거래 여러 건의 분류(2줄)를 한 번에 바꾼다: {items:[{id, version}], account?, entity?, pattern?, reason?}.
  -- account 를 주면 2줄 계정을, entity 키를 주면 2줄 주체를 바꾼다(null 은 주체 없음). 둘 다 없으면 그대로 「맞아요」(검토 끝)만 한다.
  -- 바뀌는 거래는 ledger.redo 로 고친 거래를 새로 확정하고 원 거래를 void 한다. 바뀌는 것이 없는 거래는 검토 끝으로만 표시한다.
  -- pattern 을 주면 같은 계정·주체를 거래처 규칙으로 남긴다(ledger.rule_put, 방향은 거래에서). 모두 되거나 하나도 안 된다. 소유자만(API 가 본다)
  -- unverified: true 면 분류는 그대로 두고 「확인 못 함」으로 검토를 끝낸다(이관 거래만, account·entity·pattern 과 같이 못 쓴다)
  perform ledger.gate(p_self_host, p_epoch);
  if p ? 'unverified' and jsonb_typeof(p -> 'unverified') <> 'boolean' then raise exception 'kb_reject:invalid_change'; end if;
  if unver then
    if has_acc or has_ent or nullif(btrim(p ->> 'pattern'), '') is not null or jsonb_typeof(p -> 'items') is distinct from 'array'
       or jsonb_array_length(p -> 'items') not between 1 and 500 then
      raise exception 'kb_reject:invalid_change';
    end if;
    for it in select value from jsonb_array_elements(p -> 'items') loop
      if jsonb_typeof(it) <> 'object' or (it ->> 'id') !~ '^[1-9][0-9]{0,17}$' or (it ->> 'version') !~ '^[1-9][0-9]{0,8}$' then
        raise exception 'kb_reject:invalid_change';
      end if;
      select * into t from ledger.txns where id = (it ->> 'id')::bigint and book_id = ledger.book_id() for update;
      if not found then raise exception 'kb_reject:not_found'; end if;
      if t.review <> 'needs_review' then raise exception 'kb_reject:not_waiting'; end if;
      perform ledger.review(p_self_host, p_epoch, p_actor, t.id, (it ->> 'version')::integer, 'unverified');
      kept := kept + 1;
    end loop;
    return jsonb_build_object('changed', 0, 'confirmed', 0, 'unverified', kept, 'rule', null);
  end if;
  if jsonb_typeof(p) <> 'object' or jsonb_typeof(p -> 'items') <> 'array' or jsonb_array_length(p -> 'items') not between 1 and 500
     or (p ? 'account' and jsonb_typeof(p -> 'account') not in ('string', 'null'))
     or (has_ent and jsonb_typeof(p -> 'entity') not in ('string', 'null'))
     or (p ? 'pattern' and jsonb_typeof(p -> 'pattern') not in ('string', 'null'))
     or length(reason) > 200 then
    raise exception 'kb_reject:invalid_change';
  end if;
  if has_acc then
    select * into acc from ledger.accounts where book_id = ledger.book_id() and code = p ->> 'account';
    if not found or acc.archived then raise exception 'kb_reject:unknown_account'; end if;
    if acc.code like '%.MIGRATE.HOLD' or acc.vat is not null then raise exception 'kb_reject:invalid_change'; end if;
  end if;
  if has_ent and nullif(p ->> 'entity', '') is not null then
    select id into ent from ledger.entities where code = p ->> 'entity' and not archived;
    if ent is null then raise exception 'kb_reject:unknown_entity'; end if;
  end if;
  for it in select value from jsonb_array_elements(p -> 'items') loop
    if jsonb_typeof(it) <> 'object' or (it ->> 'id') !~ '^[1-9][0-9]{0,17}$' or (it ->> 'version') !~ '^[1-9][0-9]{0,8}$' then
      raise exception 'kb_reject:invalid_change';
    end if;
    select * into t from ledger.txns where id = (it ->> 'id')::bigint and book_id = ledger.book_id() for update;
    if not found then raise exception 'kb_reject:not_found'; end if;
    if t.state <> 'posted' then raise exception 'kb_reject:not_posted'; end if;
    if t.version <> (it ->> 'version')::integer then raise exception 'kb_reject:version_conflict'; end if;
    if t.review <> 'needs_review' then raise exception 'kb_reject:not_waiting'; end if;
    if (select count(*) from ledger.lines where txn_id = t.id) <> 2 then raise exception 'kb_reject:not_simple'; end if;
    select * into l1 from ledger.lines where txn_id = t.id and n = 1;
    select * into l2 from ledger.lines where txn_id = t.id and n = 2;
    if l1.id is null or l2.id is null or exists (
         select 1 from ledger.accounts where id in (l1.account_id, l2.account_id) and (code like '%.MIGRATE.HOLD' or vat is not null)) then
      raise exception 'kb_reject:not_simple';
    end if;
    side := case when l1.amount < 0 then 'out' else 'in' end;
    if not side = any(sides) then sides := sides || side; end if;
    new_acc := case when has_acc then acc.id else l2.account_id end;
    new_ent := case when has_ent then ent else l2.entity_id end;
    if new_acc = l1.account_id then raise exception 'kb_reject:invalid_change'; end if;
    if new_acc = l2.account_id and new_ent is not distinct from l2.entity_id then
      perform ledger.review(p_self_host, p_epoch, p_actor, t.id, t.version, 'confirmed');
      kept := kept + 1;
    else
      q := jsonb_build_object('reason', reason, 'lines', jsonb_build_array(
             jsonb_strip_nulls(jsonb_build_object(
               'account', (select code from ledger.accounts where id = l1.account_id), 'amount', l1.amount,
               'entity', (select code from ledger.entities where id = l1.entity_id), 'project_id', l1.project_id,
               'memo', nullif(l1.memo, ''), 'amount_original', l1.amount_original, 'currency_original', l1.currency_original,
               'fx_rate', l1.fx_rate)),
             jsonb_strip_nulls(jsonb_build_object(
               'account', (select code from ledger.accounts where id = new_acc), 'amount', l2.amount,
               'entity', (select code from ledger.entities where id = new_ent), 'project_id', l2.project_id,
               'memo', nullif(l2.memo, ''), 'amount_original', l2.amount_original, 'currency_original', l2.currency_original,
               'fx_rate', l2.fx_rate))));
      perform ledger.redo(p_self_host, p_epoch, p_actor, t.id, t.version, q);
      changed := changed + 1;
    end if;
  end loop;
  if nullif(btrim(p ->> 'pattern'), '') is not null then
    if not (has_acc or (has_ent and ent is not null)) or cardinality(sides) <> 1 then raise exception 'kb_reject:invalid_change'; end if;
    rule := ledger.rule_put(p_self_host, p_epoch, p_actor, jsonb_strip_nulls(jsonb_build_object(
              'pattern', btrim(p ->> 'pattern'), 'side', sides[1],
              'account', case when has_acc then acc.code end, 'entity', case when ent is not null then p ->> 'entity' end)));
  end if;
  return jsonb_build_object('changed', changed, 'confirmed', kept, 'rule', rule);
end $function$;
