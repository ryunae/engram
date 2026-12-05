CREATE OR REPLACE FUNCTION core.body_refs(p_body text)
 RETURNS text[]
 LANGUAGE plpgsql
 IMMUTABLE
AS $function$
declare
  line text; fence text := null; m text[]; out text[] := '{}'; opener text;
begin
  foreach line in array string_to_array(coalesce(p_body, ''), E'\n') loop
    opener := substring(line from '^[ \t]*(`{3,}|~{3,})');
    if fence is not null then
      if opener is not null and left(opener, 1) = left(fence, 1) and length(opener) >= length(fence) then fence := null; end if;
      continue;
    end if;
    if opener is not null then fence := opener; continue; end if;
    line := regexp_replace(regexp_replace(line, '`[^`]*`', '', 'g'), '!\[\[[^]]*\]\]', '', 'g');
    for m in select regexp_matches(line, '\[\[([^][|]+)(\|[^][]*)?\]\]', 'g') loop
      out := out || btrim(m[1]);
    end loop;
  end loop;
  return out;
end $function$;
