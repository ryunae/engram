CREATE OR REPLACE FUNCTION ledger.account_put(p_self_host text, p_epoch integer, p_actor text, p jsonb)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
declare
  bk     smallint := ledger.book_id();
  old    ledger.accounts;
  v_code text := nullif(p ->> 'code', '');
  v_new  boolean;
  pre    text;
  k      integer;
  cf     date;
  ct     date;
  v_vat  text;
  arc    boolean;
begin
  -- 계정을 더하거나 고친다(code 로 찾는다). 줄이 있는 계정은 종류(type)를 바꾸지 않는다. 소유자만(API 가 본다)
  -- 고칠 때 보내지 않은 칸(institution·holder·coverage_*·vat·archived)은 있는 값을 둔다. null 을 보내면 비운다.
  -- new 가 참이면 새 계정만 만든다: 같은 코드나, 보관 안 한 같은 종류·같은 이름이 있으면 account_taken.
  --   code 를 비우면 종류 머리글 + U + 번호로 짓는다(EXP.U1, INC.U2 …). 화면에서 이름만 적어 만들 때.
  -- vat: input(부가세대급금, asset) 또는 output(부가세예수금, liability). 보관 안 한 계정 중 역할마다 하나
  perform ledger.gate(p_self_host, p_epoch);
  if jsonb_typeof(p) <> 'object' or (p ? 'new' and jsonb_typeof(p -> 'new') not in ('boolean', 'null')) then
    raise exception 'kb_reject:invalid_change';
  end if;
  v_new := coalesce((p ->> 'new')::boolean, false);
  if v_new and v_code is null and coalesce(p ->> 'type', '') in ('asset', 'liability', 'equity', 'income', 'expense') then
    pre := case p ->> 'type' when 'asset' then 'AST.U' when 'liability' then 'LIA.U' when 'equity' then 'EQ.U'
                             when 'income' then 'INC.U' else 'EXP.U' end;
    k := 1 + (select count(*) from ledger.accounts where book_id = bk and starts_with(code, pre));
    loop
      v_code := pre || k;
      exit when not exists (select 1 from ledger.accounts where book_id = bk and code = v_code);
      k := k + 1;
    end loop;
  end if;
  if coalesce(v_code, '') !~ '^[A-Z][A-Z0-9_.-]{0,63}$'
     or length(btrim(coalesce(p ->> 'name', ''))) not between 1 and 80
     or coalesce(p ->> 'type', '') not in ('asset', 'liability', 'equity', 'income', 'expense')
     or coalesce(length(p ->> 'institution'), 0) > 80 or coalesce(length(p ->> 'holder'), 0) > 40
     or (p ? 'archived' and jsonb_typeof(p -> 'archived') not in ('boolean', 'null'))
     or (p ? 'vat' and jsonb_typeof(p -> 'vat') not in ('string', 'null')) then
    raise exception 'kb_reject:invalid_change';
  end if;
  select * into old from ledger.accounts where book_id = bk and code = v_code for update;
  if v_new and (found or exists (
       select 1 from ledger.accounts
        where book_id = bk and type = p ->> 'type' and not archived and lower(name) = lower(btrim(p ->> 'name')))) then
    raise exception 'kb_reject:account_taken';
  end if;
  begin
    cf := case when p ? 'coverage_from' then nullif(p ->> 'coverage_from', '')::date else old.coverage_from end;
    ct := case when p ? 'coverage_to' then nullif(p ->> 'coverage_to', '')::date else old.coverage_to end;
  exception when datetime_field_overflow or invalid_datetime_format then
    raise exception 'kb_reject:invalid_change';
  end;
  if cf > ct then raise exception 'kb_reject:invalid_change'; end if;
  v_vat := case when p ? 'vat' then nullif(p ->> 'vat', '') else old.vat end;
  arc := case when p ? 'archived' then coalesce((p ->> 'archived')::boolean, false) else coalesce(old.archived, false) end;
  if v_vat is not null and (v_vat, p ->> 'type') not in (('input', 'asset'), ('output', 'liability')) then
    raise exception 'kb_reject:invalid_change';
  end if;
  if v_vat is not null and not arc and exists (
       select 1 from ledger.accounts where book_id = bk and ledger.accounts.vat = v_vat and not archived and code <> v_code) then
    raise exception 'kb_reject:vat_taken';
  end if;
  if old.id is not null then
    if old.type <> p ->> 'type' and exists (select 1 from ledger.lines where account_id = old.id) then
      raise exception 'kb_reject:account_in_use';
    end if;
    update ledger.accounts
       set name = btrim(p ->> 'name'), type = p ->> 'type',
           institution = case when p ? 'institution' then nullif(btrim(p ->> 'institution'), '') else old.institution end,
           holder = case when p ? 'holder' then nullif(btrim(p ->> 'holder'), '') else old.holder end,
           coverage_from = cf, coverage_to = ct, archived = arc, vat = v_vat
     where id = old.id;
  else
    insert into ledger.accounts (book_id, code, name, type, institution, holder, coverage_from, coverage_to, archived, vat)
    values (bk, v_code, btrim(p ->> 'name'), p ->> 'type', nullif(btrim(p ->> 'institution'), ''),
            nullif(btrim(p ->> 'holder'), ''), cf, ct, arc, v_vat);
  end if;
  return (select to_jsonb(a) - 'id' - 'book_id' from ledger.accounts a where book_id = bk and code = v_code);
end $function$;
