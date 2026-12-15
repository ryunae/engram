CREATE OR REPLACE FUNCTION core.body_marks(p_body text)
 RETURNS text[]
 LANGUAGE plpgsql
 IMMUTABLE
AS $function$
declare
  line text; fence text := null; m text[]; out text[] := '{}'; opener text;
begin
  -- 본문의 ==강조== 글. 화면(mdhtml wrapped)과 같은 규칙이다: == 바로 안쪽이 빈칸이 아니고, 한 줄 안이고, 안쪽에 = 가 없다.
  -- 코드 울타리와 `코드` 는 건너뛴다(body_refs 와 같은 방식).
  foreach line in array string_to_array(coalesce(p_body, ''), E'\n') loop
    opener := substring(line from '^[ \t]*(`{3,}|~{3,})');
    if fence is not null then
      if opener is not null and left(opener, 1) = left(fence, 1) and length(opener) >= length(fence) then fence := null; end if;
      continue;
    end if;
    if opener is not null then fence := opener; continue; end if;
    line := regexp_replace(line, '`[^`]*`', '', 'g');
    for m in select regexp_matches(line, '(?<!=)==([^=\s](?:[^=]*[^=\s])?)==(?!=)', 'g') loop
      out := out || m[1];
    end loop;
  end loop;
  return out;
end $function$;
