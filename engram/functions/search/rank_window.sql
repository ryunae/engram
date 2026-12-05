CREATE OR REPLACE FUNCTION search.rank_window(p_text text, p_term text)
 RETURNS text
 LANGUAGE plpgsql
 IMMUTABLE
AS $function$
declare
  t text := normalize(p_text, NFC);
  n integer := length(t);
  lo text; w text; c text; i integer; p integer;
begin
  if n <= 600 then return p_text; end if;
  lo := lower(t);
  foreach w in array search.wants(p_term) loop
    continue when position(w in lo) = 0;
    i := 0;
    while i < n loop
      c := substr(lo, i + 1, 2000);
      p := position(w in c);
      if p > 0 then
        return substr(t, i + greatest(least(p - 151, length(c) - 600), 0) + 1, 600);
      end if;
      i := i + 2000;
    end loop;
  end loop;
  return left(t, 2000);
end $function$;
