CREATE OR REPLACE FUNCTION ledger.parse_lines(p_book smallint, p jsonb)
 RETURNS jsonb
 LANGUAGE plpgsql
 STABLE
AS $function$
declare
  src  jsonb;
  ln   jsonb;
  out  jsonb := '[]';
  acc  ledger.accounts;
  ent  smallint;
  prj  bigint;
  amt  bigint;
  vat  bigint;
  vacc text;
begin
  -- 거래 줄을 정리한다. 두 꼴을 받는다.
  -- 가계부식: {account, category, amount[, entity, project_id]}. amount 는 통장·카드에서 본 부호다(나가면 −, 들어오면 +).
  --   줄 둘이 된다: account 에 +amount, category 에 −amount. 주체·프로젝트는 category 줄(손익 쪽)에 단다.
  --   vat(세액, 양의 정수)를 주면 셋이 된다: 나가는 돈이면 부가세대급금(vat=input 계정)에 +vat,
  --   들어오는 돈이면 부가세예수금(vat=output 계정)에 −vat, category 는 그만큼 줄인 공급가액. 세액 줄에도 주체·프로젝트를 단다.
  -- 복식: {lines: [{account, amount(차변 +), entity?, project_id?, memo?, amount_original?, currency_original?, fx_rate?}]}
  if p ? 'lines' then
    if p ? 'account' or p ? 'category' or p ? 'amount' or p ? 'vat' then raise exception 'kb_reject:invalid_change'; end if;
    src := p -> 'lines';
  elsif p ? 'account' and p ? 'category' and p ? 'amount' then
    if jsonb_typeof(p -> 'amount') <> 'number' then raise exception 'kb_reject:invalid_change'; end if;
    if (p ->> 'amount') !~ '^-?[0-9]{1,15}$' then raise exception 'kb_reject:invalid_change'; end if;
    amt := (p ->> 'amount')::bigint;
    vat := 0;
    if p ? 'vat' and p -> 'vat' <> 'null' then
      if jsonb_typeof(p -> 'vat') <> 'number' or (p ->> 'vat') !~ '^[0-9]{1,15}$' then raise exception 'kb_reject:invalid_change'; end if;
      vat := (p ->> 'vat')::bigint;
      if vat = 0 or vat >= abs(amt) then raise exception 'kb_reject:invalid_change'; end if;
      select code into vacc from ledger.accounts
       where book_id = p_book and not archived and ledger.accounts.vat = case when amt < 0 then 'input' else 'output' end;
      if vacc is null then raise exception 'kb_reject:no_vat_account'; end if;
    end if;
    src := jsonb_build_array(
      jsonb_build_object('account', p -> 'account', 'amount', amt),
      jsonb_strip_nulls(jsonb_build_object('account', p -> 'category', 'amount', -amt + sign(amt) * vat,
                                           'entity', p -> 'entity', 'project_id', p -> 'project_id')));
    if vat > 0 then
      src := src || jsonb_strip_nulls(jsonb_build_object('account', vacc, 'amount', -sign(amt) * vat,
                                                         'entity', p -> 'entity', 'project_id', p -> 'project_id'));
    end if;
  else
    raise exception 'kb_reject:invalid_change';
  end if;
  if jsonb_typeof(src) <> 'array' or jsonb_array_length(src) not between 1 and 50 then raise exception 'kb_reject:invalid_change'; end if;
  for ln in select value from jsonb_array_elements(src) loop
    if jsonb_typeof(ln) <> 'object' or jsonb_typeof(ln -> 'account') is distinct from 'string'
       or jsonb_typeof(ln -> 'amount') is distinct from 'number' then
      raise exception 'kb_reject:invalid_change';
    end if;
    if (ln ->> 'amount') !~ '^-?[0-9]{1,15}$' then raise exception 'kb_reject:invalid_change'; end if;
    amt := (ln ->> 'amount')::bigint;
    if amt = 0 then raise exception 'kb_reject:invalid_change'; end if;
    select * into acc from ledger.accounts where book_id = p_book and code = ln ->> 'account';
    if not found or acc.archived then raise exception 'kb_reject:unknown_account'; end if;
    ent := null;
    if ln ? 'entity' and ln -> 'entity' <> 'null' then
      select id into ent from ledger.entities where code = ln ->> 'entity' and not archived;
      if ent is null then raise exception 'kb_reject:unknown_entity'; end if;
    end if;
    prj := null;
    if ln ? 'project_id' and ln -> 'project_id' <> 'null' then
      if jsonb_typeof(ln -> 'project_id') <> 'number' or (ln ->> 'project_id') !~ '^[0-9]{1,18}$' then
        raise exception 'kb_reject:invalid_change';
      end if;
      prj := (ln ->> 'project_id')::bigint;
      if not exists (select 1 from core.items where id = prj and kind = 'project' and subkind <> all (core.who_kinds())) then raise exception 'kb_reject:not_a_project'; end if;
    end if;
    if (ln ? 'currency_original') <> (ln ? 'amount_original') then raise exception 'kb_reject:invalid_change'; end if;
    if coalesce(length(ln ->> 'memo'), 0) > 200 then raise exception 'kb_reject:invalid_change'; end if;
    out := out || jsonb_build_object(
      'account_id', acc.id, 'amount', amt, 'entity_id', ent, 'project_id', prj, 'memo', coalesce(ln ->> 'memo', ''),
      'amount_original', ln -> 'amount_original', 'currency_original', ln -> 'currency_original', 'fx_rate', ln -> 'fx_rate');
  end loop;
  return out;
end $function$;
