-- 086: 노트 목록을 쓴 사람으로 거른다. core.note_list 에 p_who(mine, bots, 비면 모두)와 p_owner(주인 이름표)를 더한다.
-- 쓴 사람은 core.items.created_by 다. 만들 때 정해지고 고쳐도 바뀌지 않으며, 토큰이 있으면 API 가 토큰의 actor 로 채운다.
-- 표와 데이터는 그대로다. 인자 모양이 바뀌므로 옛 함수를 지우고, 새 모양은 engram/functions/core/note_list.sql 에 있다.
-- 새 인자는 기본값이 있어 옛 실행 파일의 세·네 인자 부름도 그대로 된다(답에 who 칸이 하나 늘 뿐).
-- 되돌릴 때: drop function core.note_list(text[], text, integer, integer, text, text); 뒤 옛 함수 폴더로 --functions-only.

drop function core.note_list(text[], text, integer, integer);
