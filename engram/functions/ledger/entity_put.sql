CREATE OR REPLACE FUNCTION ledger.entity_put(p_self_host text, p_epoch integer, p_actor text, p_code text, p_name text, p_kind text, p_biz_reg_no text, p_archived boolean)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
begin
  -- 귀속 주체를 더하거나 고친다(code 로 찾는다). 소유자만(API 가 본다)
  perform ledger.gate(p_self_host, p_epoch);
  if p_code is null or p_code !~ '^[a-z][a-z0-9_]{0,31}$' or p_name is null or length(btrim(p_name)) not between 1 and 40
     or p_kind is null or p_kind not in ('household', 'business', 'spouse_business')
     or (p_biz_reg_no is not null and p_biz_reg_no !~ '^[0-9]{3}-[0-9]{2}-[0-9]{5}$') then
    raise exception 'kb_reject:invalid_change';
  end if;
  insert into ledger.entities (code, name, kind, biz_reg_no, archived)
  values (p_code, btrim(p_name), p_kind, p_biz_reg_no, coalesce(p_archived, false))
  on conflict (code) do update set name = excluded.name, kind = excluded.kind, biz_reg_no = excluded.biz_reg_no,
                                   archived = excluded.archived;
  return (select to_jsonb(e) - 'id' from ledger.entities e where code = p_code);
end $function$;
