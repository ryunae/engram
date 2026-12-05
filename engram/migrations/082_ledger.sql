-- 082: 장부 모듈(ledger) L1. 관리용 장부(가계부 + 사업 손익)의 1차 표. 세무 신고용 장부가 아니다.
-- 저장은 복식(거래 한 건 = 줄 여러 개, 차변 +, 대변 −), 입력은 가계부처럼(함수 ledger.draft 가 두 줄로 바꾼다).
-- 장부는 하나(books 한 줄)이고, 줄마다 귀속 주체(entities: 가구·사업)를 단다.
-- 쓰기는 모두 engram/functions/ledger/ 의 함수로 하고, 표의 트리거가 지킨다:
--   · posted 거래의 줄 합 = 0(커밋 때 검사) · 거래는 지우지 않고 void 만(초안 버리기도 void) · 잠긴 달의 거래는 만들기·고치기·void 거절
--   · 함수(core.gate)를 지나지 않은 쓰기 거절
-- 트리거는 함수 파일(ledger/txn_guard.sql 등)이 함수와 함께 다시 건다. 077부터 마이그레이션에 함수를 두지 않아서다.
-- 표만 더하므로 옛 실행 파일은 그대로 돈다. 되돌릴 때 스키마는 남겨 둬도 된다.
-- 금액은 원 단위 bigint. 거래처·프로젝트(core.items)는 번호만 두고 FK 를 걸지 않는다(코어 지우기가 장부에 막히지 않게).

create schema ledger;

create table ledger.books (
  id         smallint generated always as identity primary key,
  name       text not null unique check (length(name) between 1 and 40),
  currency   char(3) not null default 'KRW' check (currency ~ '^[A-Z]{3}$'),
  created_at timestamptz not null default now()
);
insert into ledger.books (name) values ('장부');

-- 귀속 주체. 사업 후보·미분류는 주체가 아니라 거래의 검토 상태(review)다.
create table ledger.entities (
  id         smallint generated always as identity primary key,
  code       text not null unique check (code ~ '^[a-z][a-z0-9_]{0,31}$'),
  name       text not null check (length(name) between 1 and 40),
  kind       text not null check (kind in ('household', 'business', 'spouse_business')),
  biz_reg_no text check (biz_reg_no ~ '^[0-9]{3}-[0-9]{2}-[0-9]{5}$'),
  archived   boolean not null default false
);

-- 계정. 통장·카드·현금(자산·부채)과 분류(수익·비용)가 모두 계정이다. code 는 원장의 카테고리·계좌 코드를 그대로 쓴다.
create table ledger.accounts (
  id            integer generated always as identity primary key,
  book_id       smallint not null references ledger.books (id),
  code          text not null check (code ~ '^[A-Z][A-Z0-9_.-]{0,63}$'),
  name          text not null check (length(name) between 1 and 80),
  type          text not null check (type in ('asset', 'liability', 'equity', 'income', 'expense')),
  institution   text check (length(institution) <= 80),
  holder        text check (length(holder) <= 40),
  coverage_from date,
  coverage_to   date,
  archived      boolean not null default false,
  created_at    timestamptz not null default now(),
  unique (book_id, code),
  check (coverage_to is null or coverage_from is null or coverage_from <= coverage_to)
);

create table ledger.txns (
  id                bigint generated always as identity primary key,
  book_id           smallint not null references ledger.books (id),
  date              date not null check (date between '2000-01-01' and '2099-12-31'),
  time              time,
  memo              text not null default '' check (length(memo) <= 500),
  counterparty      text not null default '' check (length(counterparty) <= 200),
  counterparty_item bigint,
  state             text not null default 'draft' check (state in ('draft', 'posted', 'void')),
  review            text not null default 'confirmed' check (review in ('confirmed', 'needs_review')),
  source            text not null default 'manual' check (source in ('manual', 'import', 'recurring', 'migrate', 'adjust')),
  -- 같은 요청을 두 번 보내도 거래가 하나만 생기게 하는 열쇠(봇의 다시 보내기, 가져온 줄 번호)
  source_key        text check (length(source_key) between 1 and 200),
  -- 조정 거래가 고치는 원 거래(잠긴 달의 거래는 고치지 않고 열린 달에 조정 거래를 둔다)
  adjusts           bigint references ledger.txns (id),
  actor             text not null,
  posted_by         text,
  posted_at         timestamptz,
  voided_by         text,
  voided_at         timestamptz,
  void_reason       text check (length(void_reason) between 1 and 200),
  version           integer not null default 1,
  created_at        timestamptz not null default now(),
  updated_at        timestamptz not null default now(),
  check ((state = 'posted') <= (posted_at is not null)),
  check ((state = 'void') = (voided_at is not null)),
  check (state <> 'void' or void_reason is not null)
);
create unique index txns_source_key on ledger.txns (book_id, source_key) where source_key is not null;
create index txns_month on ledger.txns (book_id, date);
create index txns_waiting on ledger.txns (book_id, date) where state = 'draft' or review = 'needs_review';

create table ledger.lines (
  id                bigint generated always as identity primary key,
  txn_id            bigint not null references ledger.txns (id),
  n                 smallint not null check (n between 1 and 50),
  account_id        integer not null references ledger.accounts (id),
  amount            bigint not null check (amount <> 0 and abs(amount) <= 100000000000000),
  entity_id         smallint references ledger.entities (id),
  project_id        bigint,
  memo              text not null default '' check (length(memo) <= 200),
  amount_original   numeric(18, 4),
  currency_original char(3) check (currency_original ~ '^[A-Z]{3}$'),
  fx_rate           numeric(18, 8) check (fx_rate > 0),
  unique (txn_id, n),
  check ((amount_original is null) = (currency_original is null))
);
create index lines_account on ledger.lines (account_id);
create index lines_project on ledger.lines (project_id) where project_id is not null;

-- 거래의 바뀜 기록. 덧붙이기만 한다.
create table ledger.txn_events (
  id     bigint generated always as identity primary key,
  txn_id bigint not null references ledger.txns (id),
  action text not null check (action in ('draft', 'edit', 'post', 'void', 'review', 'receipt', 'receipt_drop')),
  actor  text not null,
  detail jsonb not null default '{}',
  at     timestamptz not null default now()
);
create index txn_events_txn on ledger.txn_events (txn_id, id);

-- 달 마감. 줄이 없으면 열린 달이다. 잠글 때 건수·회전액·체크섬을 남긴다.
create table ledger.periods (
  book_id    smallint not null references ledger.books (id),
  month      date not null check (extract(day from month) = 1),
  status     text not null check (status in ('open', 'locked')),
  locked_at  timestamptz,
  locked_by  text,
  txn_count  integer,
  turnover   bigint,
  checksum   text,
  primary key (book_id, month),
  check ((status = 'locked') = (locked_at is not null))
);

-- 잠금·풀기 기록. 덧붙이기만 한다.
create table ledger.period_events (
  id        bigint generated always as identity primary key,
  book_id   smallint not null references ledger.books (id),
  month     date not null,
  action    text not null check (action in ('lock', 'unlock')),
  actor     text not null,
  reason    text check (length(reason) <= 200),
  txn_count integer,
  checksum  text,
  at        timestamptz not null default now(),
  check (action <> 'unlock' or reason is not null)
);

-- 잔액 확인점(그날 끝 잔액). 마감할 때 장부 잔액과 다르면 잠그지 않는다.
create table ledger.balances (
  account_id integer not null references ledger.accounts (id),
  as_of      date not null,
  balance    bigint not null,
  source     text not null default 'manual' check (source in ('manual', 'statement', 'migrate')),
  actor      text not null,
  created_at timestamptz not null default now(),
  primary key (account_id, as_of)
);

-- 영수증·명세서. 파일은 core.files 에 두고 core.file_pins(owner 'ledger')로 꽂아 정리에서 뺀다.
create table ledger.receipts (
  txn_id   bigint not null references ledger.txns (id),
  file_id  bigint not null references core.files (id),
  actor    text not null,
  added_at timestamptz not null default now(),
  primary key (txn_id, file_id)
);
create index receipts_file on ledger.receipts (file_id);

-- 가져온 파일과 그 줄(L4 가 채운다). 같은 줄은 dedupe_key 로 한 번만 받는다.
create table ledger.imports (
  id         bigint generated always as identity primary key,
  book_id    smallint not null references ledger.books (id),
  account_id integer references ledger.accounts (id),
  file_id    bigint references core.files (id),
  format     text not null check (format ~ '^[a-z][a-z0-9_-]{0,39}$'),
  fingerprint text not null check (fingerprint ~ '^[0-9a-f]{64}$'),
  row_count  integer not null default 0,
  actor      text not null,
  created_at timestamptz not null default now(),
  unique (book_id, fingerprint)
);

create table ledger.import_rows (
  import_id  bigint not null references ledger.imports (id),
  row_no     integer not null check (row_no > 0),
  raw        jsonb not null,
  dedupe_key text not null check (length(dedupe_key) between 1 and 300),
  state      text not null default 'new' check (state in ('new', 'drafted', 'matched', 'duplicate', 'ignored')),
  txn_id     bigint references ledger.txns (id),
  primary key (import_id, row_no),
  unique (dedupe_key)
);

-- 옛 원장(구글시트) 번호와의 대응(L2 이관과 대사 전용).
create table ledger.legacy (
  legacy_id  text primary key check (legacy_id ~ '^[A-Z0-9-]{1,40}$'),
  txn_id     bigint references ledger.txns (id),
  category   text,
  class      text,
  flow_type  text,
  amount_krw bigint not null,
  raw        jsonb not null default '{}'
);
create index legacy_txn on ledger.legacy (txn_id);

-- 기록 표는 덧붙이기만(core.reject 는 007 부터 있는 함수다)
create trigger txn_events_append_only before update or delete on ledger.txn_events
  for each statement execute function core.reject('history_append_only');
create trigger period_events_append_only before update or delete on ledger.period_events
  for each statement execute function core.reject('history_append_only');
