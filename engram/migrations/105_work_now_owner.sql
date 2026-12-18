-- 105: 작업판 「확인 필요」의 증거 없는 완료에서 사람이 닫은 일을 뺀다. work_now 가 소유자 이름표를 받는다.
-- 인자가 바뀌므로 옛 함수를 지운다. 새 모양은 engram/functions/core/work_now.sql 에 있다(p_owner 기본값 null 이라 인자 없이 불러도 된다).
drop function core.work_now();
