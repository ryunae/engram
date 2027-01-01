CREATE OR REPLACE FUNCTION ledger.reject()
 RETURNS trigger
 LANGUAGE plpgsql
AS $function$
  -- 무조건 거절하는 트리거(덧붙이기만 하는 표, truncate 막기). 문장 단위로 건다.
  -- 트리거는 여기에 모은다. 다른 파일에 두면 새 DB 에서 이 함수보다 먼저 깔릴 수 있다
begin
  raise exception 'kb_reject:%', tg_argv[0];
end
$function$;

drop trigger if exists txn_events_append_only on ledger.txn_events;
create trigger txn_events_append_only before update or delete on ledger.txn_events for each statement execute function ledger.reject ('history_append_only');
drop trigger if exists period_events_append_only on ledger.period_events;
create trigger period_events_append_only before update or delete on ledger.period_events for each statement execute function ledger.reject ('history_append_only');
drop trigger if exists no_truncate on ledger.txns;
create trigger no_truncate before truncate on ledger.txns for each statement execute function ledger.reject ('history_append_only');
drop trigger if exists no_truncate on ledger.lines;
create trigger no_truncate before truncate on ledger.lines for each statement execute function ledger.reject ('history_append_only');
