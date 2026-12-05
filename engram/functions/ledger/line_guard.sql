CREATE OR REPLACE FUNCTION ledger.line_guard()
 RETURNS trigger
 LANGUAGE plpgsql
AS $function$
declare st text;
begin
  -- 줄은 초안 거래에서만 넣고 고치고 뺀다. posted·void 거래의 줄은 그대로다
  perform core.assert_gated();
  if tg_op = 'UPDATE' and new.txn_id <> old.txn_id then raise exception 'kb_reject:invalid_change'; end if;
  if tg_op = 'DELETE' then
    select state into st from ledger.txns where id = old.txn_id;
  else
    select state into st from ledger.txns where id = new.txn_id;
  end if;
  if st is distinct from 'draft' then raise exception 'kb_reject:txn_posted'; end if;
  if tg_op = 'DELETE' then return old; end if;
  return new;
end $function$;

drop trigger if exists guard on ledger.lines;
create trigger guard before insert or update or delete on ledger.lines for each row execute function ledger.line_guard ();
drop trigger if exists no_truncate on ledger.lines;
create trigger no_truncate before truncate on ledger.lines for each statement execute function core.reject('history_append_only');
