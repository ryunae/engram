-- 101: 토큰 범위 remote. 바깥에서 붙는 읽기 문(engram-mcp-http)이 쓰는 읽기 전용 범위다.
-- 어느 경로가 열리고 무엇이 가려지는지는 API 가 정한다(`module::REMOTE_GETS`, `token.rs`). DB 는 범위 이름만 더 받는다.
-- search.find_items 는 가릴 태그(셋째 인자)를 받게 모양이 바뀐다. 옛 모양을 지우고, 새 모양은 engram/functions/search/find_items.sql 에 있다.
-- 셋째 인자는 기본값이 빈 배열이라 두 인자로 부르던 옛 실행 파일은 그대로 돈다.
-- 되돌릴 때: remote 토큰을 모두 끊고 090 의 검사로 바꾼다. 함수는 engram/functions 를 옛 커밋으로 맞춰 --functions-only.

alter table auth.tokens drop constraint tokens_scopes_check;
alter table auth.tokens add constraint tokens_scopes_check
  check (scopes <@ array['read', 'work', 'write', 'owner', 'ledger', 'ledger_inbox', 'ledger_owner', 'remote']::text[] and cardinality(scopes) > 0);

drop function search.find_items(text, integer);
