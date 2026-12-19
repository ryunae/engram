CREATE OR REPLACE FUNCTION core.repo_project(p_repo text)
 RETURNS bigint
 LANGUAGE sql
 STABLE
AS $function$
  -- 저장소(owner/name)의 프로젝트: 그 저장소 일이 가장 최근에 쓴 프로젝트. 없으면 null.
  -- 작업판 시작 요약(work_start)과 시작 안내(brief_memories 의 프로젝트)가 같이 쓴다.
  select i.project_id from core.items i
   where i.kind = 'task' and i.props ->> 'repo' = nullif(p_repo, '') and i.project_id is not null
   order by i.id desc limit 1
$function$;
