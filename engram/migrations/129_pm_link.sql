-- 129: 토큰 범위 pm(PM 연결). 바깥 모듈 PM(여러 프로젝트를 한곳에서 점검하는 도구, 다른 저장소)이 엔그램을 부르는 토큰이다.
-- 여기서는 DB 가 범위 이름 하나를 더 받게만 한다. 어느 길이 열리는지는 API 가 정한다(engram_core::module 의 PM_GETS, PM_RECORD).
-- 스위치는 118 의 core.module_switches 를 그대로 쓴다(줄이 없으면 닫힘이라 처음엔 닫혀 있다).
-- 함수는 engram/functions/core/pm_projects.sql, pm_project.sql, pm_timeline.sql, pm_record.sql, pm_state.sql.
-- 되돌릴 때: pm 토큰을 모두 끊고(engram-token --revoke) 끊긴 줄의 범위까지 지운 뒤 127 의 검사로 바꾸고,
--   drop function core.pm_state(text[]), core.pm_project(bigint, integer, text[]), core.pm_timeline(date, date, text[]), core.pm_projects(text[], bigint),
--   core.pm_record(text, integer, text, text, bigint, text, text, text, text, text[]).
--   그다음 engram/functions 를 옛 커밋으로 맞춰 --functions-only.

alter table auth.tokens drop constraint tokens_scopes_check;
alter table auth.tokens add constraint tokens_scopes_check
  check (scopes <@ array['read', 'work', 'write', 'owner', 'ledger', 'ledger_inbox', 'ledger_owner', 'remote', 'rondo', 'meal', 'pm']::text[]
         and cardinality(scopes) > 0);
