CREATE OR REPLACE FUNCTION core.check_project_id()
 RETURNS trigger
 LANGUAGE plpgsql
AS $function$
begin
  if new.kind = 'project' or not exists (select 1 from core.items where id = new.project_id and kind = 'project'
                                                       and subkind <> all (core.who_kinds())) then
    raise exception 'kb_reject:not_a_project';
  end if;
  -- 서랍은 노트 묶음이다. 할 일과 일정은 서랍에 못 산다(서랍은 프로젝트 목록·진행 막대에 안 나와 거기 든 일은 어디에도 안 보인다).
  -- ponytail: 프로젝트가 서랍으로 바뀌는 바로 그 순간에 들어오는 할 일은 못 막는다(바꾸는 쪽 검사는 core.update_item). 실제로 생기면 여기서 그 행을 for share 로 읽는다.
  if new.kind in ('task', 'event') and exists (select 1 from core.items where id = new.project_id and subkind = 'drawer') then
    raise exception 'kb_reject:not_a_project';
  end if;
  return new;
end $function$;
