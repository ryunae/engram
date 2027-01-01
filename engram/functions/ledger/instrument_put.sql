CREATE OR REPLACE FUNCTION ledger.instrument_put(p_self_host text, p_epoch integer, p_actor text, p jsonb)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
declare
  bk  smallint := ledger.book_id();
  lbl text := btrim(coalesce(p ->> 'label', ''));
  acc ledger.accounts;
  r   ledger.instruments;
begin
  -- 받은 내역의 결제수단 이름을 통장·카드 계정에 잇는다({label, account}). 같은 이름(대소문자 무시)이 있으면 계정만 바꾼다. 소유자만(API 가 본다)
  perform ledger.gate(p_self_host, p_epoch);
  if jsonb_typeof(p) <> 'object' or length(lbl) not between 1 and 80 or jsonb_typeof(p -> 'account') is distinct from 'string' then
    raise exception 'kb_reject:invalid_change';
  end if;
  select * into acc from ledger.accounts where book_id = bk and code = p ->> 'account';
  if not found or acc.archived then raise exception 'kb_reject:unknown_account'; end if;
  if acc.type not in ('asset', 'liability') or acc.vat is not null then raise exception 'kb_reject:invalid_change'; end if;
  insert into ledger.instruments (book_id, label, account_id, actor) values (bk, lbl, acc.id, p_actor)
  on conflict (book_id, lower(label)) do update set account_id = excluded.account_id, actor = excluded.actor, updated_at = now()
  returning * into r;
  return jsonb_build_object('label', r.label, 'account', acc.code);
end $function$;
