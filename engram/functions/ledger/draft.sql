CREATE OR REPLACE FUNCTION ledger.draft(p_self_host text, p_epoch integer, p_actor text, p jsonb)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
declare
  bk   smallint := ledger.book_id();
  f    jsonb;
  ls   jsonb;
  src  text := coalesce(p ->> 'source', 'manual');
  key  text := p ->> 'source_key';
  adj  bigint;
  got  bigint;
begin
  -- 초안 거래 하나. 봇(ledger 범위)도 만든다. 확정(post)은 소유자만 한다.
  -- source_key 가 같은 거래(취소한 것 빼고)가 있으면 새로 만들지 않고 그것을 돌려준다(replayed)
  perform ledger.gate(p_self_host, p_epoch);
  if src not in ('manual', 'import', 'recurring', 'migrate', 'adjust') then raise exception 'kb_reject:invalid_change'; end if;
  if key is not null and length(key) not between 1 and 200 then raise exception 'kb_reject:invalid_change'; end if;
  if key is not null then
    select id into got from ledger.txns where book_id = bk and source_key = key and state <> 'void';
    if got is not null then return ledger.txn_get(got) || jsonb_build_object('replayed', true); end if;
  end if;
  f := ledger.txn_fields(p);
  ls := ledger.parse_lines(bk, p);
  if p ? 'adjusts' and p -> 'adjusts' <> 'null' then
    if (p ->> 'adjusts') !~ '^[0-9]{1,18}$' then raise exception 'kb_reject:invalid_change'; end if;
    adj := (p ->> 'adjusts')::bigint;
    if not exists (select 1 from ledger.txns where id = adj and book_id = bk and state = 'posted') then raise exception 'kb_reject:not_found'; end if;
  end if;
  if (src = 'adjust') <> (adj is not null) then raise exception 'kb_reject:invalid_change'; end if;
  insert into ledger.txns (book_id, date, time, memo, counterparty, counterparty_item, review, source, source_key, adjusts, actor)
  values (bk, (f ->> 'date')::date, (f ->> 'time')::time, f ->> 'memo', f ->> 'counterparty', (f ->> 'counterparty_item')::bigint,
          f ->> 'review', src, key, adj, p_actor)
  returning id into got;
  perform ledger.put_lines(got, ls);
  perform ledger.event(got, 'draft', p_actor, jsonb_build_object('lines', jsonb_array_length(ls)));
  return ledger.txn_get(got) || jsonb_build_object('replayed', false);
end $function$;
