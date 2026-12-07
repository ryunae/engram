CREATE OR REPLACE FUNCTION core.mention_line(p_body text, p_name text)
 RETURNS text
 LANGUAGE plpgsql
 IMMUTABLE
AS $function$
-- 본문에서 p_name 을 링크 없이 글로만 적은 첫 줄(미연결 언급의 문맥). 코드 울타리 안, `코드`, [[링크]], ![[첨부]] 안에 든 것은 세지 않는다.
-- 화면이 그 자리를 [[이름]] 으로 바꾸는 규칙(mdhtml::mention_spot)과 같다. 300자까지, 없으면 null
declare
  line text; fence text := null; opener text;
begin
  if coalesce(p_name, '') = '' then return null; end if;
  foreach line in array string_to_array(coalesce(p_body, ''), E'\n') loop
    opener := substring(line from '^[ \t]*(`{3,}|~{3,})');
    if fence is not null then
      if opener is not null and left(opener, 1) = left(fence, 1) and length(opener) >= length(fence) then fence := null; end if;
      continue;
    end if;
    if opener is not null then fence := opener; continue; end if;
    if strpos(line, p_name) = 0 then continue; end if;
    if strpos(regexp_replace(regexp_replace(line, '`[^`]*`', chr(1), 'g'), '!?\[\[[^]]*\]\]', chr(1), 'g'), p_name) > 0 then
      return left(btrim(line), 300);
    end if;
  end loop;
  return null;
end $function$;
