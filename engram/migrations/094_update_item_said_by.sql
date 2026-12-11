-- 094: core.update_item 맨 끝에 p_said_by(기본 'user')를 더한다. 봇이 스스로 한 일괄 손질의 원문을 'bot' 으로 남겨
-- 「시킨 수」에 섞이지 않게 한다. 인자가 바뀌니 옛 모양(9칸)을 지운다. 새 모양은 engram/functions/core/update_item.sql 에 있다.
-- 표와 데이터는 그대로다. 옛 실행 파일은 9칸으로 불러도 기본값으로 예전과 같이 돈다.
-- 되돌릴 때: drop function core.update_item(text, integer, text, bigint, integer, jsonb, text, text, text, text); 뒤 옛 함수 폴더로 --functions-only

drop function if exists core.update_item(text, integer, text, bigint, integer, jsonb, text, text, text);
