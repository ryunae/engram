-- 112: 검색어 안 거르기(tag: area: kind: before: after: -낱말). search.find_items 와 core.item_search 가
-- 끝 인자로 거르기(jsonb, 기본값 null)를 받는다. 기본값 있는 옛 모양이 같이 남으면 「is not unique」로 깨지니 옛 함수를 지운다.
-- 새 모양은 engram/functions/search/find_items.sql, engram/functions/core/item_search.sql 에 있고,
-- 판정은 engram/functions/search/passes.sql 하나다.
-- 새 DB 는 함수를 마이그레이션 끝에 깔아서 이 자리에 옛 모양이 없다. 그래서 if exists
drop function if exists search.find_items(text, integer, text[], bigint);
drop function if exists core.item_search(text, integer, integer, text[]);
