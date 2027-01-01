CREATE OR REPLACE FUNCTION ledger.inbox_skip(p_self_host text, p_epoch integer, p_actor text, p jsonb)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
declare
  bk  smallint := ledger.book_id();
  it  jsonb;
  ir  ledger.import_rows;
  t   ledger.txns;
  how text := p ->> 'as';
  why text := nullif(btrim(coalesce(p ->> 'reason', '')), '');
  n   integer := 0;
begin
  -- 받은 내역을 거래로 만들지 않고 닫는다: {rows:[{import_id, row_no}], as, txn?, reason?}.
  -- as=matched: 장부에 이미 있는 확정 거래(txn)와 같다. 한 줄만, 다른 받은 줄에 이어지지 않은 거래만.
  -- as=ignored: 버림. reason(1~200자) 필수. 모두 되거나 하나도 안 된다. 소유자만(API 가 본다)
  perform ledger.gate(p_self_host, p_epoch);
  if jsonb_typeof(p) <> 'object' or jsonb_typeof(p -> 'rows') <> 'array' or jsonb_array_length(p -> 'rows') not between 1 and 500
     or coalesce(how, '') not in ('matched', 'ignored') or coalesce(length(why), 0) > 200 then
    raise exception 'kb_reject:invalid_change';
  end if;
  if how = 'matched' then
    if jsonb_array_length(p -> 'rows') <> 1 or (p ->> 'txn') !~ '^[1-9][0-9]{0,17}$' then raise exception 'kb_reject:invalid_change'; end if;
    select * into t from ledger.txns where id = (p ->> 'txn')::bigint and book_id = bk;
    if not found then raise exception 'kb_reject:not_found'; end if;
    if t.state <> 'posted' then raise exception 'kb_reject:not_posted'; end if;
    if exists (select 1 from ledger.import_rows where txn_id = t.id) then raise exception 'kb_reject:already_matched'; end if;
  elsif why is null then
    raise exception 'kb_reject:invalid_change';
  end if;
  for it in select value from jsonb_array_elements(p -> 'rows') loop
    if jsonb_typeof(it) <> 'object' or (it ->> 'import_id') !~ '^[1-9][0-9]{0,17}$' or (it ->> 'row_no') !~ '^[1-9][0-9]{0,8}$' then
      raise exception 'kb_reject:invalid_change';
    end if;
    select r.* into ir from ledger.import_rows r join ledger.imports im on im.id = r.import_id
     where r.import_id = (it ->> 'import_id')::bigint and r.row_no = (it ->> 'row_no')::integer and im.book_id = bk and im.format = 'inbox'
       for update of r;
    if not found then raise exception 'kb_reject:not_found'; end if;
    if ir.state <> 'new' then raise exception 'kb_reject:not_waiting'; end if;
    update ledger.import_rows set state = how, txn_id = t.id, note = why, decided_by = p_actor, decided_at = now()
     where import_id = ir.import_id and row_no = ir.row_no;
    n := n + 1;
  end loop;
  return jsonb_build_object(how, n);
end $function$;
