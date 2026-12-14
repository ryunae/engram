CREATE OR REPLACE FUNCTION core.props_against(p_type text, p_props jsonb)
 RETURNS jsonb
 LANGUAGE plpgsql
 STABLE
AS $function$
declare
  defs jsonb := (select props from core.types where name = p_type);
  k text; v jsonb; d jsonb; s text; opts jsonb; seen text[] := '{}'; out jsonb := '{}';
begin
  if jsonb_typeof(p_props) is distinct from 'object' then raise exception 'kb_reject:invalid_props'; end if;
  for k, v in select * from jsonb_each(p_props) loop
    d := (select p from jsonb_array_elements(defs) p where p ->> 'name' = k or coalesce(p -> 'aliases', '[]') ? k);
    if d is null or d ->> 'name' = any (seen) then raise exception 'kb_reject:invalid_props'; end if;
    seen := seen || (d ->> 'name');
    s := case when jsonb_typeof(v) = 'string' then v #>> '{}' end;
    continue when v = 'null' or core.norm_name(s) = ''
                  or (jsonb_typeof(v) = 'array' and not exists (select 1 from jsonb_array_elements(v) e
                                                                 where jsonb_typeof(e) <> 'string' or core.norm_name(e #>> '{}') <> ''));
    opts := coalesce(nullif(d -> 'options', 'null'), '[]');
    if not coalesce(case d ->> 'format'
        when 'text' then jsonb_typeof(v) in ('string', 'number')
        when 'date' then core.as_date(s) is not null
        when 'number' then jsonb_typeof(v) = 'number'
        when 'check' then jsonb_typeof(v) = 'boolean'
        when 'url' then s ~ '^https?://\S+$'
        when 'select' then s is not null and (opts = '[]' or opts ? s)
        when 'multiselect' then jsonb_typeof(v) = 'array' and not exists (
          select 1 from jsonb_array_elements(v) e
           where jsonb_typeof(e) <> 'string' or core.norm_name(e #>> '{}') = '' or not (opts = '[]' or opts ? (e #>> '{}')))
        when 'ref' then case when jsonb_typeof(v) = 'number' and v #>> '{}' ~ '^[0-9]{1,18}$' then exists (
          select 1 from core.items i where i.id = (v #>> '{}')::bigint and i.kind = coalesce(d ->> 'ref_kind', i.kind)) end
      end, false) then
      raise exception 'kb_reject:invalid_props';
    end if;
    out := out || jsonb_build_object(d ->> 'name', v);
  end loop;
  if exists (select 1 from jsonb_array_elements(defs) p
              where coalesce((p ->> 'required')::boolean, false) and not out ? (p ->> 'name')) then
    raise exception 'kb_reject:invalid_props';
  end if;
  return out;
end $function$;
