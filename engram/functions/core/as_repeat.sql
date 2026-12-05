CREATE OR REPLACE FUNCTION core.as_repeat(v jsonb)
 RETURNS jsonb
 LANGUAGE plpgsql
 IMMUTABLE
AS $function$
declare
  num constant text := '^[1-9][0-9]{0,2}$';
  x jsonb; n integer; days jsonb; skip jsonb; out jsonb;
begin
  if jsonb_typeof(v) is distinct from 'object' then return null; end if;
  if exists (select 1 from jsonb_object_keys(v) k where k not in ('every', 'interval', 'days', 'until', 'count', 'skip'))
     or jsonb_typeof(v -> 'every') is distinct from 'string'
     or v ->> 'every' not in ('day', 'week', 'month', 'year')
     or (v ? 'until' and v ? 'count') then
    return null;
  end if;
  out := jsonb_build_object('every', v -> 'every');
  if v ? 'interval' then
    x := v -> 'interval';
    if jsonb_typeof(x) <> 'number' or x #>> '{}' !~ num then return null; end if;
    if (x #>> '{}')::integer > 99 then return null; end if;
    if (x #>> '{}')::integer > 1 then out := out || jsonb_build_object('interval', (x #>> '{}')::integer); end if;
  end if;
  if v ? 'days' then
    x := v -> 'days';
    if jsonb_typeof(x) <> 'array' or (v ->> 'every' <> 'week' and x <> '[]') then return null; end if;
    if exists (select 1 from jsonb_array_elements(x) d where jsonb_typeof(d) <> 'number' or d #>> '{}' !~ '^[1-7]$') then
      return null;
    end if;
    select jsonb_agg(d order by d) into days from (select distinct (d #>> '{}')::integer as d from jsonb_array_elements(x) d) t;
    if days is not null then out := out || jsonb_build_object('days', days); end if;
  end if;
  if v ? 'until' then
    x := v -> 'until';
    if jsonb_typeof(x) <> 'string' or core.as_date(x #>> '{}') is null then return null; end if;
    out := out || jsonb_build_object('until', core.as_date(x #>> '{}'));
  end if;
  if v ? 'count' then
    x := v -> 'count';
    if jsonb_typeof(x) <> 'number' or x #>> '{}' !~ num then return null; end if;
    out := out || jsonb_build_object('count', (x #>> '{}')::integer);
  end if;
  if v ? 'skip' then
    x := v -> 'skip';
    if jsonb_typeof(x) <> 'array' then return null; end if;
    if jsonb_array_length(x) > 400
       or exists (select 1 from jsonb_array_elements(x) d where jsonb_typeof(d) <> 'string' or core.as_date(d #>> '{}') is null) then
      return null;
    end if;
    select jsonb_agg(d order by d) into skip from (select distinct core.as_date(d #>> '{}') as d from jsonb_array_elements(x) d) t;
    if skip is not null then out := out || jsonb_build_object('skip', skip); end if;
  end if;
  return out;
end $function$;
