CREATE OR REPLACE FUNCTION ledger.migrate(p_self_host text, p_epoch integer, p_actor text, p jsonb)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
declare
  bk    smallint := ledger.book_id();
  doit  boolean;
  e     jsonb;
  a     jsonb;
  t     jsonb;
  f     jsonb;
  ls    jsonb;
  tid   bigint;
  imp   bigint;
  ty    text;
  rep   jsonb;
begin
  -- 옛 원장(구글시트) 이관. 소유자만(API 가 본다). 플랜은 engram-ledger-migrate 가 CSV 에서 만든다:
  --   {apply, fingerprint, expect{rows,sum,income,expense,offset,debt}, entities[], accounts[], txns[{key,date,time,memo,
  --    counterparty,review,lines[]}], legacy[{legacy_id,key,category,class,flow_type,amount_krw,raw}]}
  -- 모두 넣고 확정(posted)한 뒤 ledger.migrate_report 로 장부에서 다시 센다. apply 가 거짓(미리 보기)이거나
  -- 다시 센 값이 expect 와 하나라도 다르면 넣은 것을 모두 되돌리고 보고만 돌려준다. 이관은 한 번만 한다
  perform ledger.gate(p_self_host, p_epoch);
  if jsonb_typeof(p) <> 'object' or jsonb_typeof(p -> 'apply') <> 'boolean' or jsonb_typeof(p -> 'expect') <> 'object'
     or (p ->> 'fingerprint') !~ '^[0-9a-f]{64}$'
     or jsonb_typeof(p -> 'entities') <> 'array' or jsonb_typeof(p -> 'accounts') <> 'array'
     or jsonb_typeof(p -> 'txns') <> 'array' or jsonb_typeof(p -> 'legacy') <> 'array'
     or jsonb_array_length(p -> 'legacy') not between 1 and 20000 then
    raise exception 'kb_reject:invalid_change';
  end if;
  for ty in select unnest(array['rows', 'sum', 'income', 'expense', 'offset', 'debt']) loop
    if jsonb_typeof(p -> 'expect' -> ty) is distinct from 'number' then raise exception 'kb_reject:invalid_change'; end if;
  end loop;
  doit := (p ->> 'apply')::boolean;
  -- 두 번 넣지 않는다. 이미 이관한 줄이 있거나 같은 파일을 받은 적이 있으면 미리 보기도 하지 않는다
  if exists (select 1 from ledger.legacy) or exists (select 1 from ledger.txns where book_id = bk and source = 'migrate')
     or exists (select 1 from ledger.imports where book_id = bk and fingerprint = p ->> 'fingerprint') then
    raise exception 'kb_reject:already_migrated';
  end if;
  begin
    -- 주체: 없으면 만든다. 있는 주체는 그대로 둔다(종류가 다르면 거절)
    for e in select value from jsonb_array_elements(p -> 'entities') loop
      if exists (select 1 from ledger.entities where code = e ->> 'code' and kind is distinct from e ->> 'kind') then
        raise exception 'kb_reject:entity_kind';
      end if;
      if not exists (select 1 from ledger.entities where code = e ->> 'code') then
        perform ledger.entity_put(p_self_host, p_epoch, p_actor, e ->> 'code', e ->> 'name', e ->> 'kind', null, false);
      end if;
    end loop;
    -- 계정: 없으면 만든다. 같은 코드가 다른 종류로 있으면 거절(이름·기관은 있는 값을 둔다)
    for a in select value from jsonb_array_elements(p -> 'accounts') loop
      select type into ty from ledger.accounts where book_id = bk and code = a ->> 'code';
      if found then
        if ty <> a ->> 'type' then raise exception 'kb_reject:account_type'; end if;
      else
        perform ledger.account_put(p_self_host, p_epoch, p_actor, a);
      end if;
    end loop;
    -- 거래: 초안으로 넣고 바로 확정한다. source_key 는 legacy:<첫 옛 번호>
    for t in select value from jsonb_array_elements(p -> 'txns') loop
      if (t ->> 'key') !~ '^[A-Z0-9-]{1,40}$' then raise exception 'kb_reject:invalid_change'; end if;
      f := ledger.txn_fields(t);
      ls := ledger.parse_lines(bk, jsonb_build_object('lines', t -> 'lines'));
      insert into ledger.txns (book_id, date, time, memo, counterparty, review, source, source_key, actor)
      values (bk, (f ->> 'date')::date, (f ->> 'time')::time, f ->> 'memo', f ->> 'counterparty', f ->> 'review', 'migrate',
              'legacy:' || (t ->> 'key'), p_actor)
      returning id into tid;
      perform ledger.put_lines(tid, ls);
      perform ledger.event(tid, 'draft', p_actor, jsonb_build_object('lines', jsonb_array_length(ls), 'legacy', t ->> 'key'));
      update ledger.txns set state = 'posted', posted_by = p_actor, posted_at = now(), version = version + 1, updated_at = now()
       where id = tid;
      perform ledger.event(tid, 'post', p_actor, '{}');
    end loop;
    -- 옛 줄 전부(중복 줄 포함)와 거래의 대응
    insert into ledger.legacy (legacy_id, txn_id, category, class, flow_type, amount_krw, raw)
    select r.legacy_id, t.id, r.category, r.class, r.flow_type, r.amount_krw, coalesce(r.raw, '{}')
      from jsonb_to_recordset(p -> 'legacy')
           as r(legacy_id text, key text, category text, class text, flow_type text, amount_krw bigint, raw jsonb)
      left join ledger.txns t on t.book_id = bk and r.key is not null and t.source_key = 'legacy:' || r.key;
    -- 받은 파일 하나와, 거래로 만들지 않은 중복 줄(체크카드가 통장에 한 번 더 찍힌 것 등)
    insert into ledger.imports (book_id, format, fingerprint, row_count, actor)
    values (bk, 'sheet-legacy', p ->> 'fingerprint', jsonb_array_length(p -> 'legacy'), p_actor)
    returning id into imp;
    insert into ledger.import_rows (import_id, row_no, raw, dedupe_key, state)
    select imp, r.n, r.v -> 'raw', 'legacy:' || (r.v ->> 'legacy_id'), 'duplicate'
      from jsonb_array_elements(p -> 'legacy') with ordinality as r(v, n)
     where r.v ->> 'flow_type' = 'duplicate';
    rep := ledger.migrate_report(p -> 'expect');
    if not doit or not (rep ->> 'ok')::boolean then raise exception 'ledger_migrate_rollback'; end if;
  exception when raise_exception then
    -- 미리 보기·대사 불일치는 넣은 것을 모두 되돌리고 보고를 돌려준다. 그 밖의 거절은 그대로 올린다
    if sqlerrm <> 'ledger_migrate_rollback' then raise; end if;
  end;
  doit := doit and (rep ->> 'ok')::boolean;
  return rep || jsonb_build_object('applied', doit, 'import', case when doit then imp end);
end $function$;
