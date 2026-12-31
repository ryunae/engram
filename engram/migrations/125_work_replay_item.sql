-- 125: 작업판 재전송이 항목 번호와 연산 종류를 보게 한다. 원문 칸 work_item_id·work_op 를 더하고,
-- 옛 세 인자 work_replay 와 일곱 인자 work_log 를 지운다. 새 모양은 engram/functions/core/ 에 있다.
-- 원문은 덧붙이기만 하므로 칸은 넣을 때 core.fill_via 가 engram.work_* 설정에서 채운다.
-- 이 칸이 생기기 전 원문은 둘 다 null 이다. 그때의 재전송은 작업일지 본문의 [[#번호]] 로 항목만 본다.
-- 되돌릴 때: 옛 실행 파일을 깔고 engram/functions 를 옛 커밋으로 맞춰 --functions-only 를 한 뒤
--   drop function core.work_replay(text, text, text, bigint, text),
--     core.work_log(text, integer, text, text, bigint, bigint, text, text);
--   alter table core.documents drop column work_item_id, drop column work_op;

alter table core.documents
  add column work_item_id bigint,
  add column work_op text check (work_op is null or work_op in ('claim', 'post', 'done', 'release'));

drop function if exists core.work_replay(text, text, text);
drop function if exists core.work_log(text, integer, text, text, bigint, bigint, text);
