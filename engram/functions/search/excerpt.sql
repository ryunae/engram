CREATE OR REPLACE FUNCTION search.excerpt(p_text text, p_term text)
 RETURNS text
 LANGUAGE plpgsql
 IMMUTABLE
AS $function$
declare
  lines text[]; w text; line text; p integer; n integer; s integer;
begin
  select array_agg(l order by k) into lines
    from (select btrim(raw, search.spaces()) as l, k
            from unnest(string_to_array(normalize(p_text, NFC), E'\n')) with ordinality u(raw, k)) x
   where l <> '';
  if lines is null then return ''; end if;
  foreach w in array search.wants(p_term) loop
    select l, position(w in lower(l)) into line, p
      from unnest(lines) with ordinality u(l, k)
     where position(w in lower(l)) > 0
     order by k limit 1;
    continue when not found;
    n := length(line);
    if n <= 160 then return line; end if;
    s := greatest(least((2 * p - 2 + length(w)) / 2 - 80, n - 160), 0);
    return case when s > 0 then '...' else '' end || substr(line, s + 1, 160) || case when s + 160 < n then '...' else '' end;
  end loop;
  return left(lines[1], 160);
end $function$;
