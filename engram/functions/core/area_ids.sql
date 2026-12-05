CREATE OR REPLACE FUNCTION core.area_ids(p_it jsonb)
 RETURNS bigint[]
 LANGUAGE plpgsql
 STABLE
AS $function$
declare a jsonb; v jsonb; out bigint[] := '{}';
begin
  if jsonb_typeof(coalesce(p_it -> 'areas', '[]')) <> 'array' then raise exception 'kb_reject:invalid_change'; end if;
  for a in select value from jsonb_array_elements(coalesce(p_it -> 'areas', '[]')) loop
    if jsonb_typeof(a) <> 'string' then raise exception 'kb_reject:invalid_change'; end if;
    v := core.resolve_area(a #>> '{}') -> 'id';
    if v is null then raise exception 'kb_reject:unknown_area'; end if;
    out := out || (v #>> '{}')::bigint;
  end loop;
  return out;
end $function$;
