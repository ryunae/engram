-- 093: 백링크 문맥을 줄 하나에서 블록 여럿으로 넓힌다. 옛 core.ref_line(줄 하나, text)을 지우고 새 core.ref_blocks(jsonb)는
-- engram/functions/core/ref_blocks.sql 에 있다. links_of 의 들어오는 연결 ctx 는 글에서 [{text, hits}] 목록이 되고 ctx_count 가 붙는다.
-- 표와 데이터는 그대로다. 마이그레이션과 설치 사이에는 옛 화면이 백링크 문맥을 비워 보일 뿐 오류는 없다.
-- 되돌릴 때: 옛 함수 폴더로 --functions-only 뒤 drop function core.ref_blocks(text, bigint, text[]);

drop function if exists core.ref_line(text, bigint, text[]);
