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
      -- 표 안에서는 별칭 앞 세로줄을 \| 로 적는다([[이름\|별칭]]). 그 \ 는 이름이 아니다(화면 mdhtml wiki 와 같은 규칙)
      out := out || btrim(case when m[2] is not null then regexp_replace(m[1], '\\$', '') else m[1] end);
    end loop;
  end loop;
  return out;
end $function$;
