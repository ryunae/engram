-- 127: 토큰 범위 meal. 식단 넣기(`POST /meal`) 하나만 여는 범위다. 바깥 앱의 쓰기 토큰에 work 와 같이 준다.
-- 어느 길이 열리는지는 API 가 정한다(`module::MEAL_PUT`, `token::allows`: owner·write 가 meal 을 품는다). DB 는 범위 이름만 더 받는다.
-- 받은 내역 넣기(`ledger.inbox_put`)는 바깥 문 이름표가 넣은 줄에 door 표시를 남기고, 그 줄은 자동 확정에 들지 않는다
-- (`ledger.inbox_pick` 의 wait door). 모양은 그대로라 함수 파일만 바뀐다(engram/functions/ledger/inbox_put.sql, inbox_pick.sql, inbox_list.sql).
-- 되돌릴 때: meal 토큰을 모두 끊고(engram-token --revoke) 118 의 검사로 바꾼다. 그다음 engram/functions 를 옛 커밋으로 맞춰 --functions-only.
--   door 표시가 남은 받은 줄은 옛 함수에서는 보통 줄로 보여 자동 확정에 들 수 있다. 되돌리기 전에 그 줄을 먼저 정한다.

alter table auth.tokens drop constraint tokens_scopes_check;
alter table auth.tokens add constraint tokens_scopes_check
  check (scopes <@ array['read', 'work', 'write', 'owner', 'ledger', 'ledger_inbox', 'ledger_owner', 'remote', 'rondo', 'meal']::text[]
         and cardinality(scopes) > 0);
