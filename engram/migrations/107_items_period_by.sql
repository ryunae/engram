-- 107: /items 를 기간(from·to)과 남긴 이름표(by)로 거른다. core.note_list 가 인자 셋(기본값 null)을 더 받는다.
-- 기본값 있는 옛 모양이 같이 남으면 부르기가 「is not unique」로 깨지니 옛 함수를 지운다.
-- 새 모양은 engram/functions/core/note_list.sql 에 있다. 새 DB 에는 이 자리에 옛 모양이 없어서 if exists
drop function if exists core.note_list(text[], text, integer, integer, text);
