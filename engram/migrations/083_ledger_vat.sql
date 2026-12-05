-- 083: 장부 L1b. 부가세 계정 표시.
-- 계정 하나에 vat 를 단다: input = 부가세대급금(매입세액, 자산), output = 부가세예수금(매출세액, 부채).
-- 가계부식 입력의 vat 칸(ledger.parse_lines)이 이 계정으로 세액 줄을 나누고, 부가세 요약(ledger.vat_summary)이 이 계정 줄을 센다.
-- 보관하지 않은 계정 중 역할마다 하나만 둔다. 칸만 더하므로 옛 실행 파일은 그대로 돈다. 되돌릴 때 칸은 남겨 둬도 된다.

alter table ledger.accounts add column vat text check (vat in ('input', 'output'));
alter table ledger.accounts add constraint accounts_vat_type
  check (vat is null or (vat = 'input' and type = 'asset') or (vat = 'output' and type = 'liability'));
create unique index accounts_vat on ledger.accounts (book_id, vat) where vat is not null and not archived;
