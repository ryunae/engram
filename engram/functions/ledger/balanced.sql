CREATE OR REPLACE FUNCTION ledger.balanced()
 RETURNS trigger
 LANGUAGE plpgsql
AS $function$
declare
  v_id  bigint;
  st    text;
  total bigint;
  n     integer;
begin
  -- 커밋 때 본다(지연 제약 트리거): posted 거래는 줄이 둘 이상이고 합이 0 이어야 한다
  if tg_table_name = 'txns' then
    v_id := new.id;
  elsif tg_op = 'DELETE' then
    v_id := old.txn_id;
  else
    v_id := new.txn_id;
  end if;
  select state into st from ledger.txns where id = v_id;
  if st = 'posted' then
    select coalesce(sum(amount), 0), count(*) into total, n from ledger.lines where txn_id = v_id;
    if total <> 0 or n < 2 then raise exception 'kb_reject:unbalanced'; end if;
  end if;
  return null;
end $function$;

drop trigger if exists balanced on ledger.lines;
create constraint trigger balanced after insert or update or delete on ledger.lines
  deferrable initially deferred for each row execute function ledger.balanced ();
drop trigger if exists balanced on ledger.txns;
create constraint trigger balanced after update on ledger.txns
  deferrable initially deferred for each row when (new.state = 'posted' and old.state <> 'posted') execute function ledger.balanced ();
