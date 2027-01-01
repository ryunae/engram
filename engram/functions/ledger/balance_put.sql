CREATE OR REPLACE FUNCTION ledger.balance_put(p_self_host text, p_epoch integer, p_actor text, p_account text, p_as_of date, p_balance bigint, p_source text)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
declare
  bk  smallint := ledger.book_id();
  acc integer;
begin
  -- 잔액 확인점(그날 끝 잔액). 같은 날 값이 있으면 바꾼다. 잠긴 달의 확인점은 바꾸지 않는다. 소유자만(API 가 본다)
  perform ledger.gate(p_self_host, p_epoch);
  if p_as_of is null or p_balance is null or coalesce(p_source, 'manual') not in ('manual', 'statement', 'migrate') then
    raise exception 'kb_reject:invalid_change';
  end if;
  select id into acc from ledger.accounts where book_id = bk and code = p_account and type in ('asset', 'liability');
  if acc is null then raise exception 'kb_reject:unknown_account'; end if;
  if ledger.locked(bk, p_as_of) then raise exception 'kb_reject:period_locked'; end if;
  insert into ledger.balances (account_id, as_of, balance, source, actor)
  values (acc, p_as_of, p_balance, coalesce(p_source, 'manual'), p_actor)
  on conflict (account_id, as_of) do update set balance = excluded.balance, source = excluded.source, actor = excluded.actor,
                                                created_at = now();
  return jsonb_build_object('account', p_account, 'as_of', p_as_of, 'balance', p_balance,
                            'ledger', ledger.balance_at(acc, p_as_of));
end $function$;
