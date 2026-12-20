CREATE OR REPLACE FUNCTION core.tag_paths(p_tags text[])
 RETURNS text[]
 LANGUAGE sql
 IMMUTABLE
AS $function$
  -- 중첩 태그(2026-12-21, 노트 3-1). 저장은 글자 그대로(`요리/메인`)이고, 읽을 때 여기서 윗가지까지 편다: {요리/메인} -> {요리, 요리/메인}.
  -- 태그 a 로 거르면 a/… 도 잡히는 것(core.note_list, search.passes)과 가지·칩의 수(core.note_tree, core.note_list)가 모두 이 배열을 본다.
  -- 윗가지는 `/` 앞까지의 글자다. 맨 앞 `/` 에서는 가르지 않는다(빈 이름이 된다). 같은 이름은 한 번만 싣는다.
  select array(
    select t from unnest(p_tags) t
    union
    select left(t, i - 1) from unnest(p_tags) t, generate_series(2, length(t)) i where substr(t, i, 1) = '/')
$function$;
