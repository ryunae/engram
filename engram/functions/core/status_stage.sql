CREATE OR REPLACE FUNCTION core.status_stage(p_type text, p_status text)
 RETURNS text
 LANGUAGE plpgsql
 STABLE
AS $function$
declare v text := core.stage_of(p_type, p_status);
begin
  if v is null then raise exception 'kb_reject:invalid_status'; end if;
  return v;
end $function$;
