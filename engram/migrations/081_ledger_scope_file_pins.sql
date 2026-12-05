-- 081: 장부 모듈(ledger) 앞 단계 L0. 표만 바꾸고 장부 표는 만들지 않는다.
-- 1) 토큰 범위에 ledger 를 더한다. ledger 는 owner 만 품고 write 는 품지 않는다(API `token::allows`).
-- 2) core.file_pins: 모듈이 쓰는 파일(영수증 등)을 꽂아 두면 core.file_sweep 이 본문에 없어도 지우지 않는다.
--    핀이 걸린 파일은 지울 수 없다(restrict). 핀을 먼저 빼야 한다. 함수는 engram/functions/core/file_pin*.sql.
-- 옛 실행 파일은 이 표를 모르므로 그대로 돈다. 되돌릴 때 표는 남겨 둬도 된다(핀이 없으면 옛 file_sweep 과 같다).

alter table auth.tokens drop constraint tokens_scopes_check;
alter table auth.tokens add constraint tokens_scopes_check
  check (scopes <@ array['read', 'work', 'write', 'owner', 'ledger']::text[] and cardinality(scopes) > 0);

create table core.file_pins (
  file_id    bigint not null references core.files (id) on delete restrict,
  owner      text not null check (owner ~ '^[a-z]{1,32}$'),
  created_at timestamptz not null default now(),
  primary key (file_id, owner)
);
