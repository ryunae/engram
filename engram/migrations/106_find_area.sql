-- 106: 찾기를 영역 안으로 거른다. search.find_items 가 넷째 인자(영역 id, 기본값 null)를 받는다.
-- 기본값 있는 옛 모양이 같이 남으면 모든 찾기가 「is not unique」로 깨지니 옛 함수를 지운다.
-- 새 모양은 engram/functions/search/find_items.sql 에 있다.
-- 새 DB 는 함수를 마이그레이션 끝에 깔아서 이 자리에 옛 모양이 없다. 그래서 if exists
drop function if exists search.find_items(text, integer, text[]);
