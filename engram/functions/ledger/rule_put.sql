CREATE OR REPLACE FUNCTION ledger.rule_put(p_self_host text, p_epoch integer, p_actor text, p jsonb)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
declare
  bk   smallint := ledger.book_id();
  pat  text := btrim(coalesce(p ->> 'pattern', ''));
  acc  ledger.accounts;
  ent  smallint;
  r    ledger.rules;
begin
  -- 거래처 규칙을 만들거나 고친다({pattern, side, account?, entity?, archived?}). 같은 pattern(대소문자 무시)·side 가 있으면 그것을 고친다.
  -- archived 가 참이면 그 규칙을 보관한다(없으면 not_found). 결제 통로 이름은 규칙으로 받지 않는다. 소유자만(API 가 본다)
  perform ledger.gate(p_self_host, p_epoch);
  if jsonb_typeof(p) <> 'object' or length(pat) not between 1 and 100 or coalesce(p ->> 'side', '') not in ('out', 'in')
     or (p ? 'archived' and jsonb_typeof(p -> 'archived') not in ('boolean', 'null'))
     or (p ? 'account' and jsonb_typeof(p -> 'account') not in ('string', 'null'))
     or (p ? 'entity' and jsonb_typeof(p -> 'entity') not in ('string', 'null')) then
    raise exception 'kb_reject:invalid_change';
  end if;
  if ledger.gateway(pat) then raise exception 'kb_reject:gateway_rule'; end if;
  select * into r from ledger.rules
   where book_id = bk and not archived and lower(pattern) = lower(pat) and side = p ->> 'side' for update;
  if coalesce((p ->> 'archived')::boolean, false) then
    if r.id is null then raise exception 'kb_reject:not_found'; end if;
    update ledger.rules set archived = true, actor = p_actor, updated_at = now() where id = r.id returning * into r;
    return ledger.rule_json(r);
  end if;
  if nullif(p ->> 'account', '') is not null then
    select * into acc from ledger.accounts where book_id = bk and code = p ->> 'account';
    if not found or acc.archived then raise exception 'kb_reject:unknown_account'; end if;
    if acc.code like '%.MIGRATE.HOLD' then raise exception 'kb_reject:invalid_change'; end if;
  end if;
  if nullif(p ->> 'entity', '') is not null then
    select id into ent from ledger.entities where code = p ->> 'entity' and not archived;
    if ent is null then raise exception 'kb_reject:unknown_entity'; end if;
  end if;
  if acc.id is null and ent is null then raise exception 'kb_reject:invalid_change'; end if;
  if r.id is null then
    insert into ledger.rules (book_id, pattern, side, account_id, entity_id, actor)
    values (bk, pat, p ->> 'side', acc.id, ent, p_actor) returning * into r;
  else
    update ledger.rules set pattern = pat, account_id = acc.id, entity_id = ent, actor = p_actor, updated_at = now()
     where id = r.id returning * into r;
  end if;
  return ledger.rule_json(r);
end $function$;
