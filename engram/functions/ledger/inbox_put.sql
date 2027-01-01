CREATE OR REPLACE FUNCTION ledger.inbox_put(p_self_host text, p_epoch integer, p_actor text, p jsonb)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
declare
  bk    smallint := ledger.book_id();
  it    jsonb;
  k     text;
  n     integer := 0;
  got   integer := 0;
  imp   bigint;
  base  text;
  seen  jsonb := '{}';
  seq   integer;
  key   text;
  amt   bigint;
  f     jsonb;
  door  boolean;
  ok_keys constant text[] := array['date', 'time', 'amount', 'counterparty', 'instrument', 'ref', 'kind', 'category', 'memo', 'source'];
begin
  -- 받은 내역 넣기({items:[…]} 1~200줄). 봇(ledger_inbox 범위)이 명세서에서 뽑은 거래 줄을 그대로 둔다. 거래는 만들지 않는다.
  -- 줄: date(필수), time?, amount(원, 통장·카드에서 본 부호: 나가면 −), counterparty?, instrument(결제수단 이름, 필수),
  --     ref?(승인번호처럼 그 수단 안에서 거래를 하나로 가리키는 값), kind?(원거래유형), category?(봇이 붙인 분류 이름), memo?, source?.
  -- 같은 줄을 두 번 받지 않는다: ref 가 있으면 수단+ref, 없으면 수단·날짜·시각·거래처·금액과 이 묶음 안에서 같은 값의 순번으로 열쇠를 만든다.
  -- 장부 내용은 하나도 돌려주지 않는다(받은 수·이미 받은 수만). 쓰기 전용 토큰이 응답으로 장부를 엿보지 못하게.
  -- door 가 참이면(바깥 문 이름표가 넣은 묶음, API 가 정한다) 줄마다 door 표시를 남긴다. 그 줄은 자동 확정에 들지 않고
  -- 주인이 하나씩 본다(ledger.inbox_pick 의 wait door). 같은 줄인지 가리는 열쇠에는 넣지 않는다.
  perform ledger.gate(p_self_host, p_epoch);
  if jsonb_typeof(p) <> 'object' or jsonb_typeof(p -> 'items') <> 'array' or jsonb_array_length(p -> 'items') not between 1 and 200
     or coalesce(jsonb_typeof(p -> 'door'), 'boolean') <> 'boolean' then
    raise exception 'kb_reject:invalid_change';
  end if;
  door := coalesce((p ->> 'door')::boolean, false);
  insert into ledger.imports (book_id, format, fingerprint, actor)
  values (bk, 'inbox', encode(sha256(convert_to(p::text || clock_timestamp()::text, 'UTF8')), 'hex'), p_actor)
  returning id into imp;
  for it in select value from jsonb_array_elements(p -> 'items') loop
    n := n + 1;
    if jsonb_typeof(it) <> 'object' then raise exception 'kb_reject:invalid_change'; end if;
    for k in select jsonb_object_keys(it) loop
      if not k = any(ok_keys) then raise exception 'kb_reject:invalid_change'; end if;
      if k <> 'amount' and jsonb_typeof(it -> k) not in ('string', 'null') then raise exception 'kb_reject:invalid_change'; end if;
    end loop;
    -- 날짜·시각·글 길이는 거래 머리 칸과 같은 검사를 쓴다
    f := ledger.txn_fields(jsonb_strip_nulls(jsonb_build_object('date', it -> 'date', 'time', it -> 'time', 'counterparty', it -> 'counterparty',
                                                                 'memo', it -> 'memo')));
    if jsonb_typeof(it -> 'amount') <> 'number' or (it ->> 'amount') !~ '^-?[0-9]{1,15}$' then raise exception 'kb_reject:invalid_change'; end if;
    amt := (it ->> 'amount')::bigint;
    if amt = 0 or abs(amt) > 100000000000000 then raise exception 'kb_reject:invalid_change'; end if;
    if length(btrim(coalesce(it ->> 'instrument', ''))) not between 1 and 80
       or coalesce(length(it ->> 'ref'), 1) not between 1 and 100
       or coalesce(length(it ->> 'kind'), 0) > 40 or coalesce(length(it ->> 'category'), 0) > 80
       or coalesce(length(it ->> 'source'), 0) > 80 then
      raise exception 'kb_reject:invalid_change';
    end if;
    if nullif(it ->> 'ref', '') is not null then
      key := 'inbox:' || lower(btrim(it ->> 'instrument')) || '|ref|' || (it ->> 'ref');
    else
      base := concat_ws('|', lower(btrim(it ->> 'instrument')), f ->> 'date', coalesce(f ->> 'time', ''), f ->> 'counterparty', amt);
      seq := coalesce((seen ->> base)::integer, 0) + 1;
      seen := seen || jsonb_build_object(base, seq);
      key := 'inbox:' || encode(sha256(convert_to(base || '|' || seq, 'UTF8')), 'hex');
    end if;
    insert into ledger.import_rows (import_id, row_no, raw, dedupe_key)
    values (imp, n, jsonb_strip_nulls(it || jsonb_build_object('instrument', btrim(it ->> 'instrument'), 'amount', amt,
                                                             'date', f ->> 'date', 'time', f ->> 'time',
                                                             'door', case when door then true end)), left(key, 300))
    on conflict (dedupe_key) do nothing;
    if found then got := got + 1; end if;
  end loop;
  if got = 0 then
    delete from ledger.imports where id = imp;
  else
    update ledger.imports set row_count = got where id = imp;
  end if;
  return jsonb_build_object('received', got, 'same', n - got);
end $function$;
