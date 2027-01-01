CREATE OR REPLACE FUNCTION ledger.inbox_list(p_limit integer)
 RETURNS jsonb
 LANGUAGE sql
 STABLE
AS $function$
  -- 아직 정하지 않은 받은 내역(state new), 날짜순. 줄마다 결제수단에 이은 계정, 거래처 규칙의 분류 제안,
  -- 장부에 이미 있을 수 있는 거래(같은 계정·같은 금액·날짜 ±1일, 다른 받은 줄에 이어지지 않은 확정 거래, 3개까지)를 붙인다.
  -- 결제수단 이름 중 계정에 잇지 않은 것은 unknown 에 건수와 함께 모은다.
  -- plan 은 자동 확정 판단(ledger.inbox_pick), auto 는 wait 없는 줄 수, labels 는 분류를 못 정한 줄의 봇 분류 이름(짝짓기 후보),
  -- maps 는 지금 분류 짝, runs 는 취소하지 않은 최근 확정 묶음 5개(locked: 마감한 달 거래가 있어 취소 못 함). 소유자만(API 가 본다)
  -- by 는 바깥 문의 앱이 넣은 줄(door)에만 넣은 이름표다
  with r as (
    select ir.import_id, ir.row_no, ir.raw, im.created_at as received_at, im.actor,
           (ir.raw ->> 'amount')::bigint as amount, (ir.raw ->> 'date')::date as date,
           ledger.instrument_of(ir.raw ->> 'instrument') as acc
      from ledger.import_rows ir join ledger.imports im on im.id = ir.import_id
     where im.book_id = ledger.book_id() and im.format = 'inbox' and ir.state = 'new'
     order by (ir.raw ->> 'date'), (ir.raw ->> 'time') nulls first, ir.import_id, ir.row_no
     limit greatest(1, least(coalesce(p_limit, 500), 2000))
  ), x as (
    select r.*, case when r.amount < 0 then 'out' else 'in' end as side,
           ledger.rule_for(coalesce(r.raw ->> 'counterparty', ''), case when r.amount < 0 then 'out' else 'in' end) as rule,
           ledger.inbox_pick(r.raw) as plan
      from r
  )
  select jsonb_build_object(
    'rows', coalesce((
      select jsonb_agg(jsonb_strip_nulls(jsonb_build_object(
               'import_id', x.import_id, 'row_no', x.row_no, 'date', x.date, 'time', x.raw ->> 'time', 'amount', x.amount,
               'counterparty', coalesce(x.raw ->> 'counterparty', ''), 'instrument', x.raw ->> 'instrument', 'ref', x.raw ->> 'ref',
               'kind', x.raw ->> 'kind', 'category_hint', x.raw ->> 'category', 'memo', x.raw ->> 'memo', 'source', x.raw ->> 'source',
               'received_at', x.received_at, 'side', x.side, 'account', (x.acc).code,
               'gateway', ledger.gateway(x.raw ->> 'counterparty'), 'plan', x.plan,
               'by', case when x.raw -> 'door' = 'true'::jsonb then x.actor end,
               'suggest', case when (x.rule).id is not null then jsonb_strip_nulls(jsonb_build_object(
                   'rule_id', (x.rule).id, 'pattern', (x.rule).pattern,
                   'account', (select code from ledger.accounts where id = (x.rule).account_id),
                   'entity', (select code from ledger.entities where id = (x.rule).entity_id))) end,
               'same', (
                 select jsonb_agg(c.id order by c.id) from (
                   select t.id from ledger.txns t join ledger.lines l on l.txn_id = t.id
                    where (x.acc).id is not null and t.book_id = ledger.book_id() and t.state = 'posted'
                      and l.account_id = (x.acc).id and l.amount = x.amount and t.date between x.date - 1 and x.date + 1
                      and not exists (select 1 from ledger.import_rows o where o.txn_id = t.id)
                    order by abs(t.date - x.date), t.id limit 3) c)))
             order by x.date, x.raw ->> 'time' nulls first, x.import_id, x.row_no)
        from x), '[]'),
    'unknown', coalesce((
      select jsonb_agg(jsonb_build_object('label', u.label, 'count', u.n) order by u.n desc, u.label collate "C")
        from (select ir.raw ->> 'instrument' as label, count(*) as n
                from ledger.import_rows ir join ledger.imports im on im.id = ir.import_id
               where im.book_id = ledger.book_id() and im.format = 'inbox' and ir.state = 'new'
                 and (ledger.instrument_of(ir.raw ->> 'instrument')).id is null
               group by 1) u), '[]'),
    'instruments', coalesce((
      select jsonb_agg(jsonb_build_object('label', i.label, 'account', a.code) order by i.label collate "C")
        from ledger.instruments i join ledger.accounts a on a.id = i.account_id where i.book_id = ledger.book_id()), '[]'),
    'auto', (select count(*) from x where not x.plan ? 'wait'),
    'auto_max', (select auto_max from ledger.books where id = ledger.book_id()),
    'labels', coalesce((
      select jsonb_agg(jsonb_build_object('label', l.label, 'side', l.side, 'count', l.n) order by l.n desc, l.label collate "C")
        from (select btrim(x.raw ->> 'category') as label, x.side, count(*) as n from x
               where x.plan ->> 'wait' = 'category' and coalesce(btrim(x.raw ->> 'category'), '') <> ''
               group by 1, 2) l), '[]'),
    'maps', coalesce((
      select jsonb_agg(jsonb_strip_nulls(jsonb_build_object('label', m.label, 'side', m.side, 'account', a.code, 'entity', en.code))
                       order by m.label collate "C", m.side)
        from ledger.category_maps m join ledger.accounts a on a.id = m.account_id left join ledger.entities en on en.id = m.entity_id
       where m.book_id = ledger.book_id()), '[]'),
    'runs', coalesce((
      select jsonb_agg(jsonb_build_object('run', u.id, 'n', u.n, 'total', u.total, 'actor', u.actor, 'at', u.created_at,
                                          'locked', exists (select 1 from ledger.import_rows o join ledger.txns t on t.id = o.txn_id
                                                             where o.run_id = u.id and ledger.locked(t.book_id, t.date)))
                       order by u.id desc)
        from (select * from ledger.accept_runs where book_id = ledger.book_id() and undone_at is null and n > 0
               order by id desc limit 5) u), '[]'),
    'waiting', (select count(*) from ledger.import_rows ir join ledger.imports im on im.id = ir.import_id
                 where im.book_id = ledger.book_id() and im.format = 'inbox' and ir.state = 'new'))
$function$;
