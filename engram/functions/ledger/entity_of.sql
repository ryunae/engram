CREATE OR REPLACE FUNCTION ledger.entity_of(p_code text)
 RETURNS smallint
 LANGUAGE plpgsql
 STABLE
AS $function$
declare got smallint;
begin
  -- 보고서의 주체 거름. null 이면 null(모두), 없는 코드는 거절한다. 보관한 주체도 지난 보고서를 위해 받는다
  if p_code is null then return null; end if;
  select id into got from ledger.entities where code = p_code;
  if got is null then raise exception 'kb_reject:unknown_entity'; end if;
  return got;
end $function$;
