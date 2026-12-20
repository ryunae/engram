CREATE OR REPLACE FUNCTION core.tag_paths(p_tags text[])
 RETURNS text[]
 LANGUAGE plpgsql
 IMMUTABLE
AS $function$
begin
  -- 중첩 태그(2026-12-21, 노트 3-1). 저장은 글자 그대로(`요리/메인`)이고, 읽을 때 여기서 윗가지까지 편다: {요리/메인} -> {요리, 요리/메인}.
  -- 태그 a 로 거르면 a/… 도 잡히는 것(core.note_list, search.passes)과 가지·칩의 수(core.note_tree, core.note_list)가 모두 이 배열을 본다.
  -- 윗가지는 `/` 앞까지의 글자다. 맨 앞 `/` 에서는 가르지 않는다(빈 이름이 된다). 같은 이름은 한 번만 싣는다.
  -- `/` 가 없으면 받은 배열 그대로다. 목록과 나무가 노트마다 부르므로 대부분인 이 길이 빨라야 한다(1,500번에 SQL 함수 30ms, 이 길 2ms 안쪽).
  if position('/' in array_to_string(p_tags, ' ')) = 0 then
    return p_tags;
  end if;
  return array(
    select t from unnest(p_tags) t
    union
    select left(t, i - 1) from unnest(p_tags) t, generate_series(2, length(t)) i where substr(t, i, 1) = '/');
end $function$;
