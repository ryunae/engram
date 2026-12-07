CREATE OR REPLACE FUNCTION core.ref_line(p_body text, p_id bigint, p_names text[])
 RETURNS text
 LANGUAGE plpgsql
 IMMUTABLE
AS $function$
-- 본문에서 이 항목(p_id, 제목·별칭 p_names)을 [[ ]] 로 부르는 첫 줄. 백링크 옆에 문맥 한 줄로 보인다(links_of 의 ctx).
-- 이름 맞추기는 core.ref_target 과 같다(이름 그대로, 아니면 경로의 마지막 조각, [[#번호]]). 코드 울타리 안은 body_refs 처럼 건너뛴다. 300자까지
declare
  line text; fence text := null; opener text; ref text; name text;
begin
  foreach line in array string_to_array(coalesce(p_body, ''), E'\n') loop
    opener := substring(line from '^[ \t]*(`{3,}|~{3,})');
    if fence is not null then
      if opener is not null and left(opener, 1) = left(fence, 1) and length(opener) >= length(fence) then fence := null; end if;
      continue;
    end if;
    if opener is not null then fence := opener; continue; end if;
    if strpos(line, '[[') = 0 then continue; end if;
    foreach ref in array core.body_refs(line) loop
      name := core.ref_name(ref);
      if ref = '#' || p_id::text or name = any(p_names) or core.ref_leaf(name) = any(p_names) then
        return left(btrim(line), 300);
      end if;
    end loop;
  end loop;
  return null;
end $function$;
