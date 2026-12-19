-- 프로젝트의 칸 「저장소」는 주인만 바꾼다. 이 칸이 저장소 세션의 프로젝트를 정하므로(core.repo_project),
-- 봇이 바꾸면 그 저장소 세션에 실리는 프로젝트 전용 기억과 「알아 둘 것」이 다른 프로젝트 것으로 바뀐다.
-- 주인인지는 core.memory_confirm 과 같이 engram.owner 로 본다(API 가 owner 범위 토큰의 쓰기에서만 켠다).
-- 쓰기 길을 가리지 않게 core.items 의 트리거로 돈다. 새 프로젝트를 이 칸과 함께 만드는 것도 같다.
CREATE OR REPLACE FUNCTION core.project_repo_guard()
 RETURNS trigger
 LANGUAGE plpgsql
AS $function$
begin
  if current_setting('engram.owner', true) is distinct from 'on'
     and new.props -> '저장소' is distinct from (case when tg_op = 'UPDATE' then old.props -> '저장소' end) then
    raise exception 'kb_reject:not_owner';
  end if;
  return new;
end $function$;

drop trigger if exists project_repo_guard on core.items;
create trigger project_repo_guard before insert or update of props on core.items
  for each row when (new.kind = 'project') execute function core.project_repo_guard ();
