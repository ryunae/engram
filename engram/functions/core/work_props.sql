CREATE OR REPLACE FUNCTION core.work_props(p_props jsonb)
 RETURNS boolean
 LANGUAGE sql
 IMMUTABLE
AS $function$
  -- 작업판 일: 저장소(repo)나 담당 봇(for)이 붙은 할 일. core.work_task 와 화면 목록이 같은 규칙을 쓴다.
  -- 식 하나라 부르는 쪽 질의에 녹아들어(inline) 줄마다 함수를 부르지 않는다
  select p_props ? 'repo' or nullif(btrim(p_props ->> 'for'), '') is not null
$function$;
