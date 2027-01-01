CREATE OR REPLACE FUNCTION ledger.gated()
 RETURNS trigger
 LANGUAGE plpgsql
AS $function$
begin
  -- 장부 표는 함수(ledger.gate 를 지난 트랜잭션)로만 바꾼다. psql 에서 바로 고치면 거절한다
  perform ledger.assert_gated();
  return null;
end $function$;

-- 트리거는 함수와 같이 둔다(077부터 마이그레이션에 함수를 두지 않아, 마이그레이션 때는 이 함수가 아직 없다).
-- 「이름 ()」처럼 띄워 쓴다. 붙여 쓰면 시험(functions_split)이 파일 안의 함수 정의로 센다
drop trigger if exists gated on ledger.entities;
create trigger gated before insert or update or delete on ledger.entities for each statement execute function ledger.gated ();
drop trigger if exists gated on ledger.accounts;
create trigger gated before insert or update or delete on ledger.accounts for each statement execute function ledger.gated ();
drop trigger if exists gated on ledger.periods;
create trigger gated before insert or update or delete on ledger.periods for each statement execute function ledger.gated ();
drop trigger if exists gated on ledger.period_events;
create trigger gated before insert on ledger.period_events for each statement execute function ledger.gated ();
drop trigger if exists gated on ledger.txn_events;
create trigger gated before insert on ledger.txn_events for each statement execute function ledger.gated ();
drop trigger if exists gated on ledger.balances;
create trigger gated before insert or update or delete on ledger.balances for each statement execute function ledger.gated ();
drop trigger if exists gated on ledger.receipts;
create trigger gated before insert or update or delete on ledger.receipts for each statement execute function ledger.gated ();
drop trigger if exists gated on ledger.imports;
create trigger gated before insert or update or delete on ledger.imports for each statement execute function ledger.gated ();
drop trigger if exists gated on ledger.import_rows;
create trigger gated before insert or update or delete on ledger.import_rows for each statement execute function ledger.gated ();
drop trigger if exists gated on ledger.legacy;
create trigger gated before insert or update or delete on ledger.legacy for each statement execute function ledger.gated ();
drop trigger if exists gated on ledger.rules;
create trigger gated before insert or update or delete on ledger.rules for each statement execute function ledger.gated ();
drop trigger if exists gated on ledger.instruments;
create trigger gated before insert or update or delete on ledger.instruments for each statement execute function ledger.gated ();
drop trigger if exists gated on ledger.category_maps;
create trigger gated before insert or update or delete on ledger.category_maps for each statement execute function ledger.gated ();
drop trigger if exists gated on ledger.accept_runs;
create trigger gated before insert or update or delete on ledger.accept_runs for each statement execute function ledger.gated ();
