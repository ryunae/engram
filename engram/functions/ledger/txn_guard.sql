CREATE OR REPLACE FUNCTION ledger.txn_guard()
 RETURNS trigger
 LANGUAGE plpgsql
AS $function$
begin
  -- 거래를 지키는 규칙. 함수를 거치지 않은 쓰기, 잠긴 달, posted·void 거래 고치기를 거절한다
  perform core.assert_gated();
  if tg_op = 'DELETE' then raise exception 'kb_reject:history_append_only'; end if;
  -- 잠그는 중(ledger.lock 이 같은 열쇠를 혼자 쥔다)이면 끝날 때까지 기다렸다가 잠긴 달인지 본다
  perform pg_advisory_xact_lock_shared(hashtext('ledger.lock'), new.book_id);
  if ledger.locked(new.book_id, new.date) then raise exception 'kb_reject:period_locked'; end if;
  if tg_op = 'INSERT' then
    if new.state <> 'draft' then raise exception 'kb_reject:invalid_change'; end if;
    return new;
  end if;
  if ledger.locked(old.book_id, old.date) then raise exception 'kb_reject:period_locked'; end if;
  if new.id <> old.id or new.book_id <> old.book_id or new.actor <> old.actor or new.created_at <> old.created_at then
    raise exception 'kb_reject:invalid_change';
  end if;
  if old.state = 'void' then raise exception 'kb_reject:txn_closed'; end if;
  if old.state = 'posted' then
    -- posted 거래는 void 하거나 검토 표시만 바꾼다. 날짜·금액·메모는 고칠 수 없다(void 하고 다시 적거나 조정 거래)
    if new.state = 'draft'
       or (new.date, new.time, new.memo, new.counterparty, new.counterparty_item, new.source, new.source_key, new.adjusts,
           new.posted_by, new.posted_at)
          is distinct from
          (old.date, old.time, old.memo, old.counterparty, old.counterparty_item, old.source, old.source_key, old.adjusts,
           old.posted_by, old.posted_at) then
      raise exception 'kb_reject:txn_posted';
    end if;
  end if;
  return new;
end $function$;

drop trigger if exists guard on ledger.txns;
create trigger guard before insert or update or delete on ledger.txns for each row execute function ledger.txn_guard ();
drop trigger if exists no_truncate on ledger.txns;
create trigger no_truncate before truncate on ledger.txns for each statement execute function core.reject('history_append_only');
