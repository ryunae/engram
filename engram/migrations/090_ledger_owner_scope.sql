-- 090: 토큰 범위 ledger_owner. 주인이 장부 관리를 맡긴 봇이 받은 내역 확정·계정·결제수단·잔액·잠금을 자기 이름으로 한다.
-- 그동안은 이런 일을 하려면 주인 토큰을 빌려야 해서 기록에 주인 이름이 남았다. void·잠금 풀기·이관은 여전히 owner 만 한다.
-- 어느 경로가 이 범위인지는 API(`module::Ledger`)가 정한다. DB 는 범위 이름만 더 받는다.
-- 되돌릴 때: 이 범위를 가진 토큰에서 범위를 빼고 081/085 의 검사로 바꾼다. 옛 실행 파일은 이 이름을 모르니 그런 토큰을 거절한다.

alter table auth.tokens drop constraint tokens_scopes_check;
alter table auth.tokens add constraint tokens_scopes_check
  check (scopes <@ array['read', 'work', 'write', 'owner', 'ledger', 'ledger_inbox', 'ledger_owner']::text[] and cardinality(scopes) > 0);
