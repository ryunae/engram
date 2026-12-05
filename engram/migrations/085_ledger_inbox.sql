-- 085: 장부 받은 내역(inbox). 봇이 명세서에서 뽑은 거래 줄을 「받은 내역」으로 넣고, 소유자가 화면에서 확정할 때 거래가 생긴다.
-- 1) 토큰 범위 ledger_inbox: POST /ledger/inbox 하나만 된다. 장부를 읽지도, 초안을 만들거나 고치지도 못한다.
--    owner 만 이것을 품는다(API `token::allows`). ledger 범위(장부 읽기·초안)는 이것을 품지 않는다.
-- 2) ledger.instruments: 봇이 적은 결제수단 이름(「현대카드(0000)」 등)을 통장·카드 계정에 잇는다. 소유자가 한 번 고르면 다음부터 쓴다.
-- 3) ledger.import_rows 에 정한 사람·때·사유 칸. 받은 줄의 상태는 지금 값을 쓴다:
--    new(받음) · drafted(확정해 거래가 됨, txn_id) · matched(장부에 이미 있음, txn_id) · ignored(버림, note).
-- 4) 거래 검토 표시에 unverified(확인 못 함)를 더한다. 이관 거래(source=migrate) 중 기억이 안 나 확인할 수 없는 것을
--    「확인함」과 섞지 않고 확정하는 표시다. 검토 대기(needs_review)에서는 빠진다.
-- 표·칸·값만 더하므로 옛 실행 파일은 그대로 돈다. 되돌릴 때 남겨 둬도 된다(옛 함수는 unverified 를 모르고 그런 거래를 고치지 않는다).

alter table auth.tokens drop constraint tokens_scopes_check;
alter table auth.tokens add constraint tokens_scopes_check
  check (scopes <@ array['read', 'work', 'write', 'owner', 'ledger', 'ledger_inbox']::text[] and cardinality(scopes) > 0);

create table ledger.instruments (
  id         integer generated always as identity primary key,
  book_id    smallint not null references ledger.books (id),
  label      text not null check (length(label) between 1 and 80 and label = btrim(label)),
  account_id integer not null references ledger.accounts (id),
  actor      text not null,
  created_at timestamptz not null default now(),
  updated_at timestamptz not null default now()
);
create unique index instruments_label on ledger.instruments (book_id, lower(label));

alter table ledger.import_rows add column decided_by text;
alter table ledger.import_rows add column decided_at timestamptz;
alter table ledger.import_rows add column note text check (length(note) <= 200);
create index import_rows_new on ledger.import_rows (import_id) where state = 'new';
create index import_rows_txn on ledger.import_rows (txn_id) where txn_id is not null;

alter table ledger.txns drop constraint txns_review_check;
alter table ledger.txns add constraint txns_review_check check (review in ('confirmed', 'needs_review', 'unverified'));
