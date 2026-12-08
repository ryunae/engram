CREATE OR REPLACE FUNCTION core.ref_blocks(p_body text, p_id bigint, p_names text[])
 RETURNS jsonb
 LANGUAGE plpgsql
 IMMUTABLE
AS $function$
-- 본문에서 이 항목(p_id, 제목·별칭 p_names)을 [[ ]] 로 부르는 블록들. 백링크 옆 문맥(links_of 의 ctx, ctx_count).
-- 블록: 제목 줄은 그 줄만, 목록 항목은 그 항목과 더 깊이 들여 쓴 아래 줄, 그 밖은 빈 줄·제목·목록·코드 울타리 사이의 문단.
-- 코드 울타리 안과 `코드`, ![[넣기]] 는 body_refs 처럼 건너뛴다. 이름 맞추기는 core.ref_target 과 같다(이름 그대로, 경로의 마지막 조각, [[#번호]]).
-- 앞 3곳만 {"text", "hits"} 로 주고(hits 는 글자 위치 [시작, 끝) 의 [[ ]]) count 는 모든 곳의 수. 블록 글은 300자까지,
-- 넘으면 처음 부른 곳을 가운데 두고 잘라 앞뒤에 … 를 붙인다. 부른 곳이 없으면 null
declare
  ls text[];
  n int;
  kinds text[] := '{}'; ind int[] := '{}';
  fence text := null; opener text; line text; lead text; col int; k int; ref text; name text; t text; m text; mm text[];
  i int; s int; e int; last_e int := 0; hs int; he int; pos int; st int; len int; pre int;
  hit boolean; hits jsonb; blocks jsonb := '[]'; total int := 0;
  cap constant int := 300;
  wiki constant text := '\[\[([^][|\n]+)(\|[^][\n]*)?\]\]';
  skip constant text := '`[^`\n]*`|!\[\[[^]\n]*\]\]';
begin
  -- [[ 가 없는 본문(이름으로 부르지 않은 연결)은 훑지 않는다
  if p_body is null or strpos(p_body, '[[') = 0 then return null; end if;
  -- CRLF 의 \r 은 떼고 나눈다. 남기면 빈 줄이 빈 줄이 아니라 문단이 통째로 붙는다
  ls := string_to_array(replace(p_body, E'\r', ''), E'\n');
  n := coalesce(array_length(ls, 1), 0);
  for i in 1..n loop
    line := ls[i];
    opener := substring(line from '^[ \t]*(`{3,}|~{3,})');
    ind[i] := 0;
    if fence is not null then
      kinds[i] := 'code';
      if opener is not null and left(opener, 1) = left(fence, 1) and length(opener) >= length(fence) then fence := null; end if;
      continue;
    end if;
    if opener is not null then fence := opener; kinds[i] := 'code'; continue; end if;
    -- 들여쓰기 폭은 탭을 4칸 탭 자리까지로 센다(화면 mdhtml 의 tab_width 와 같다)
    lead := substring(line from '^[ \t]*'); col := 0;
    for k in 1..length(lead) loop
      col := case when substr(lead, k, 1) = E'\t' then col + 4 - col % 4 else col + 1 end;
    end loop;
    ind[i] := col;
    -- 수평선(---, ***, ___)은 빈 줄처럼 문단을 나눈다. * * * 가 목록 항목으로 읽히지 않게 목록보다 먼저 본다
    kinds[i] := case when btrim(line, E' \t') = '' or line ~ '^[ \t]{0,3}([-*_])([ \t]*\1){2,}[ \t]*$' then 'blank'
                     when line ~ '^[ \t]{0,3}#{1,6}([ \t]|$)' then 'head'
                     when line ~ '^[ \t]*([-*+]|[0-9]{1,9}[.)])([ \t]|$)' then 'item'
                     else 'text' end;
  end loop;
  for i in 1..n loop
    if kinds[i] in ('code', 'blank') or i <= last_e or strpos(ls[i], '[[') = 0 then continue; end if;
    hit := false;
    foreach ref in array core.body_refs(ls[i]) loop
      name := core.ref_name(ref);
      if ref = '#' || p_id::text or name = any(p_names) or core.ref_leaf(name) = any(p_names) then hit := true; exit; end if;
    end loop;
    if not hit then continue; end if;
    s := i; e := i;
    if kinds[i] = 'item' then
      while e < n and kinds[e + 1] in ('item', 'text') and ind[e + 1] > ind[i] loop e := e + 1; end loop;
    elsif kinds[i] = 'text' then
      while s > last_e + 1 and kinds[s - 1] = 'text' loop s := s - 1; end loop;
      while e < n and kinds[e + 1] = 'text' loop e := e + 1; end loop;
    end if;
    last_e := e;
    total := total + 1;
    if total > 3 then continue; end if;
    select string_agg(rtrim(x, E' \t'), E'\n' order by o) into t from unnest(ls[s:e]) with ordinality u(x, o);
    -- 코드와 넣기는 같은 길이의 빈칸으로 가려 자리는 그대로 둔다
    m := t; pos := 1;
    loop
      hs := regexp_instr(m, skip, pos);
      exit when hs = 0;
      he := regexp_instr(m, skip, pos, 1, 1);
      m := overlay(m placing repeat(' ', he - hs) from hs for he - hs);
      pos := he;
    end loop;
    hits := '[]'; pos := 1;
    loop
      hs := regexp_instr(m, wiki, pos);
      exit when hs = 0;
      he := regexp_instr(m, wiki, pos, 1, 1);
      mm := regexp_match(substr(m, hs, he - hs), '^' || wiki || '$');
      -- 표 안의 [[이름\|별칭]] 은 \ 가 이름이 아니다(body_refs 와 같은 규칙)
      ref := btrim(case when mm[2] is not null then regexp_replace(mm[1], '\\$', '') else mm[1] end);
      name := core.ref_name(ref);
      if ref = '#' || p_id::text or name = any(p_names) or core.ref_leaf(name) = any(p_names) then
        hits := hits || jsonb_build_array(jsonb_build_array(hs - 1, he - 1));
      end if;
      pos := he;
    end loop;
    len := length(t);
    if len > cap then
      hs := (hits -> 0 ->> 0)::int; he := (hits -> 0 ->> 1)::int;
      st := case when he - hs >= cap then hs else least(hs, greatest(0, least(len - cap, (hs + he) / 2 - cap / 2))) end;
      pre := case when st > 0 then 1 else 0 end;
      t := case when pre = 1 then '…' else '' end || substr(t, st + 1, cap) || case when st + cap < len then '…' else '' end;
      select coalesce(jsonb_agg(jsonb_build_array((h ->> 0)::int - st + pre, (h ->> 1)::int - st + pre)), '[]') into hits
        from jsonb_array_elements(hits) h where (h ->> 0)::int >= st and (h ->> 1)::int <= st + cap;
    end if;
    blocks := blocks || jsonb_build_array(jsonb_build_object('text', t, 'hits', hits));
  end loop;
  return case when total > 0 then jsonb_build_object('blocks', blocks, 'count', total) end;
end $function$;
