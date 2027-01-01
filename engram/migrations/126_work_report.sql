-- 126: 작업판 기록을 노션 「봇 규칙」 모양에 맞춘다. 끝낼 때 본문 맨 위 보고(report)와 결과 주소(result)를 받고
-- 끝낸 날을 날 칸에 채운다(core.work_done). 사용자가 쓴 할 일에는 보고만 넣는다(core.work_report).
-- 작업 칸에 result(결과 주소: PR 이 아닌 문서·시안 주소, url)를 더하고, 옛 아홉 인자 work_done 을 지운다.
-- 새 두 인자는 기본값이 null 이라 아홉 인자로 부르는 옛 실행 파일도 배포 사이에 그대로 끝낼 수 있다.
-- 새 모양은 engram/functions/core/work_done.sql, work_report.sql 에 있다. 있던 일에는 값을 채우지 않는다.
-- 되돌릴 때: 옛 실행 파일을 깐 뒤
--   drop function core.work_done(text, integer, text, text, bigint, text, text, text, boolean, text, text),
--     core.work_report(text, integer, text, text, bigint, text);
--   그다음 engram/functions 를 옛 커밋으로 맞춰 --functions-only(옛 아홉 인자 work_done 이 다시 깔린다).
--   result 칸은 남겨 둬도 옛 코드가 읽지 않는다.

with up as (
  update core.types
     set props = props || '[{"name": "result", "format": "url"}]'::jsonb,
         version = version + 1, updated_by = 'system', updated_at = now()
   where name = core.work_frame()
     and not exists (select 1 from jsonb_array_elements(props) p
                      where p ->> 'name' = 'result' or coalesce(p -> 'aliases', '[]') ? 'result')
  returning *)
insert into core.type_events (name, version, actor, definition)
select name, version, updated_by, jsonb_build_object('kind', kind, 'subkinds', subkinds, 'statuses', statuses, 'props', props) from up;

drop function if exists core.work_done(text, integer, text, text, bigint, text, text, text, boolean);
