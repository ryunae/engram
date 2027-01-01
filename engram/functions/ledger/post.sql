CREATE OR REPLACE FUNCTION ledger.post(p_self_host text, p_epoch integer, p_actor text, p_ids bigint[])
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
declare
  t     ledger.txns;
  total bigint;
  n     integer;
begin
  -- 초안 여러 개를 한 번에 확정한다. 하나라도 안 되면 하나도 확정하지 않는다. 소유자만(API 가 본다)
  perform ledger.gate(p_self_host, p_epoch);
  if p_ids is null or cardinality(p_ids) not between 1 and 500 then raise exception 'kb_reject:invalid_change'; end if;
  for t in select * from ledger.txns where id = any(p_ids) order by id for update loop
    if t.state <> 'draft' then raise exception 'kb_reject:not_draft'; end if;
    select coalesce(sum(amount), 0), count(*) into total, n from ledger.lines where txn_id = t.id;
    if total <> 0 or n < 2 then raise exception 'kb_reject:unbalanced'; end if;
    update ledger.txns set state = 'posted', posted_by = p_actor, posted_at = now(), version = version + 1, updated_at = now()
     where id = t.id;
    perform ledger.event(t.id, 'post', p_actor, '{}');
  end loop;
  if (select count(distinct x) from unnest(p_ids) x) <> (select count(*) from ledger.txns where id = any(p_ids)) then
    raise exception 'kb_reject:not_found';
  end if;
  return jsonb_build_object('posted', (select coalesce(jsonb_agg(id order by id), '[]') from ledger.txns where id = any(p_ids)));
end $function$;
