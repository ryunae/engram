-- 092: 노트 목록의 쓴 사람 거르개(086 의 p_who, p_owner)를 걷는다. 작업일지가 091 에서 따로 종류(log)가 되어
-- 노트 목록을 쓴 사람으로 나눌 까닭이 없어졌다. 인자 모양이 바뀌므로 옛 함수를 지우고, 새 모양
-- (p_tags, p_q, p_limit, p_offset, p_kind)은 engram/functions/core/note_list.sql 에 있다. 표와 데이터는 그대로다.
-- 옛 실행 파일은 who 를 붙여 여섯·일곱 인자로 부르므로, 마이그레이션과 설치 사이에는 노트 목록과 작업일지 읽기가 400 을 낸다.
-- 되돌릴 때: drop function core.note_list(text[], text, integer, integer, text); 뒤 옛 함수 폴더로 --functions-only.

drop function if exists core.note_list(text[], text, integer, integer, text, text, text);
