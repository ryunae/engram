CREATE OR REPLACE FUNCTION core.repo_project(p_repo text)
 RETURNS bigint
 LANGUAGE sql
 STABLE
AS $function$
  -- 저장소(owner/name)의 프로젝트: 주인이 프로젝트의 칸 「저장소」에 적은 것, 없으면 그 저장소의 취소 안 된 가장 최근 일의 프로젝트
  -- (core.repo_project_pick). 없으면 null. 작업판 시작 요약(work_start), 일 만들기(work add), 시작 안내(brief)가 같이 쓴다.
  select (core.repo_project_pick(p_repo) ->> 'id')::bigint
$function$;
