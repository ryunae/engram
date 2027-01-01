CREATE OR REPLACE FUNCTION ledger.category_map_put(p_self_host text, p_epoch integer, p_actor text, p jsonb)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
declare
  bk   smallint := ledger.book_id();
  lbl  text := btrim(coalesce(p ->> 'label', ''));
  dir  text := p ->> 'side';
  acc  ledger.accounts;
  ent  ledger.entities;
begin
  -- 봇이 적은 분류 이름을 계정에 잇는다: {label, side: in|out, account, entity?}. account 가 null 이면 짝을 지운다.
  -- 같은 이름(대소문자 무시)·방향이 있으면 바꾼다. 소유자만(API 가 본다)
  perform ledger.gate(p_self_host, p_epoch);
  if jsonb_typeof(p) <> 'object' or length(lbl) not between 1 and 80 or dir is null or dir not in ('in', 'out')
     or not p ? 'account' or jsonb_typeof(p -> 'account') not in ('string', 'null')
     or (p ? 'entity' and jsonb_typeof(p -> 'entity') not in ('string', 'null')) then
    raise exception 'kb_reject:invalid_change';
  end if;
  if jsonb_typeof(p -> 'account') = 'null' then
    delete from ledger.category_maps where book_id = bk and lower(label) = lower(lbl) and category_maps.side = dir;
    return jsonb_build_object('label', lbl, 'side', dir, 'account', null);
  end if;
  select * into acc from ledger.accounts where book_id = bk and code = p ->> 'account';
  if not found or acc.archived then raise exception 'kb_reject:unknown_account'; end if;
  if acc.vat is not null or acc.code like '%.MIGRATE.HOLD' then raise exception 'kb_reject:invalid_change'; end if;
  if nullif(p ->> 'entity', '') is not null then
    select * into ent from ledger.entities where code = p ->> 'entity';
    if not found or ent.archived then raise exception 'kb_reject:unknown_entity'; end if;
  end if;
  insert into ledger.category_maps (book_id, label, side, account_id, entity_id, actor) values (bk, lbl, dir, acc.id, ent.id, p_actor)
  on conflict (book_id, lower(label), side) do update
    set account_id = excluded.account_id, entity_id = excluded.entity_id, actor = excluded.actor, updated_at = now();
  return jsonb_strip_nulls(jsonb_build_object('label', lbl, 'side', dir, 'account', acc.code, 'entity', ent.code));
end $function$;
