-- 089: 받은 내역 자동 확정. 박스 봇이 보낸 분류 이름을 장부 계정에 한 번 짝지어 두면, 예외가 아닌 줄을 주인이 단추 한 번으로 확정한다.
-- 1) ledger.category_maps: 봇이 적은 분류 이름(대소문자 무시)과 방향(in·out)을 계정과 주체(개인/사업)에 잇는다.
-- 2) ledger.accept_runs: 한 번에 확정한 묶음(건수·합계·누가·언제). 마감 전까지 묶음째 취소할 수 있다(ledger.run_undo).
--    import_rows.run_id 가 받은 줄이 어느 묶음으로 확정됐는지 가리킨다.
-- 3) ledger.books.auto_max: 이 금액(절댓값, 원)을 넘는 줄은 자동으로 확정하지 않는다. 기본 30만 원.
-- 4) txns_source_key 를 취소(void)한 거래 밖으로 좁힌다. 묶음을 취소한 받은 줄을 다시 확정할 때 같은 열쇠로 새 거래를 만든다.
-- 표·칸을 더하고 색인을 좁히기만 하므로 옛 실행 파일은 그대로 돈다. 되돌릴 때 표는 남겨 둬도 된다.
-- 색인을 옛 모양으로 되돌리려면 취소한 뒤 다시 확정한 거래(같은 source_key 가 void 와 posted 둘)가 없어야 한다.

create table ledger.category_maps (
  id         integer generated always as identity primary key,
  book_id    smallint not null references ledger.books (id),
  label      text not null check (length(label) between 1 and 80 and label = btrim(label)),
  side       text not null check (side in ('in', 'out')),
  account_id integer not null references ledger.accounts (id),
  entity_id  smallint references ledger.entities (id),
  actor      text not null,
  created_at timestamptz not null default now(),
  updated_at timestamptz not null default now()
);
create unique index category_maps_label on ledger.category_maps (book_id, lower(label), side);

create table ledger.accept_runs (
  id         bigint generated always as identity primary key,
  book_id    smallint not null references ledger.books (id),
  actor      text not null,
  n          integer not null default 0 check (n >= 0),
  total      bigint not null default 0,
  created_at timestamptz not null default now(),
  undone_by  text,
  undone_at  timestamptz,
  check ((undone_by is null) = (undone_at is null))
);

alter table ledger.import_rows add column run_id bigint references ledger.accept_runs (id);
create index import_rows_run on ledger.import_rows (run_id) where run_id is not null;

alter table ledger.books add column auto_max bigint not null default 300000 check (auto_max > 0);

drop index ledger.txns_source_key;
create unique index txns_source_key on ledger.txns (book_id, source_key) where source_key is not null and state <> 'void';
