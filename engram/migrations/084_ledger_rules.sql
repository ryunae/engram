-- 084: 장부 거래처 규칙. 검토할 거래를 거래처별로 묶어 한 번에 고치고(ledger.reclass), 정한 것을 규칙으로 남긴다.
-- 규칙은 제안만 한다: 검토 화면이 거래처 이름에 pattern 이 들어 있고 돈의 방향(side)이 같은 묶음에 계정·주체를 미리 골라 두고,
-- 사람이 「한 번에 고치기」를 눌러야 거래가 바뀐다. 규칙이 거래를 스스로 바꾸지는 않는다(잘못 맞춘 분류가 확정 장부에 섞이지 않게).
-- account_id·entity_id 가 비면 그쪽은 제안하지 않는다(둘 중 하나는 있다). 지우지 않고 보관(archived)한다.
-- 표만 더하므로 옛 실행 파일은 그대로 돈다. 되돌릴 때 표는 남겨 둬도 된다.

create table ledger.rules (
  id         integer generated always as identity primary key,
  book_id    smallint not null references ledger.books (id),
  pattern    text not null check (length(pattern) between 1 and 100 and pattern = btrim(pattern)),
  side       text not null check (side in ('out', 'in')),
  account_id integer references ledger.accounts (id),
  entity_id  smallint references ledger.entities (id),
  actor      text not null,
  archived   boolean not null default false,
  created_at timestamptz not null default now(),
  updated_at timestamptz not null default now(),
  check (account_id is not null or entity_id is not null)
);
create unique index rules_pattern on ledger.rules (book_id, lower(pattern), side) where not archived;
