CREATE OR REPLACE FUNCTION ledger.unlock(p_self_host text, p_epoch integer, p_actor text, p_month date, p_reason text)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
declare
  bk smallint := ledger.book_id();
  m0 date := date_trunc('month', p_month)::date;
begin
  -- 잠금을 푼다. 사유가 있어야 하고 기록이 남는다. 기본은 풀지 않고 열린 달에 조정 거래를 둔다. 소유자만(API 가 본다)
  perform ledger.gate(p_self_host, p_epoch);
  if p_month is null or p_reason is null or length(btrim(p_reason)) not between 1 and 200 then
    raise exception 'kb_reject:invalid_change';
  end if;
  perform pg_advisory_xact_lock(hashtext('ledger.lock'), bk);
  if not ledger.locked(bk, m0) then raise exception 'kb_reject:not_locked'; end if;
  update ledger.periods set status = 'open', locked_at = null, locked_by = null where book_id = bk and month = m0;
  insert into ledger.period_events (book_id, month, action, actor, reason) values (bk, m0, 'unlock', p_actor, btrim(p_reason));
  return jsonb_build_object('month', to_char(m0, 'YYYY-MM'), 'status', 'open');
end $function$;
