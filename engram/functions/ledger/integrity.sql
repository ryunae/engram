CREATE OR REPLACE FUNCTION ledger.integrity()
 RETURNS jsonb
 LANGUAGE sql
 STABLE
AS $function$
  -- 장부 정합성 검사. 매일 engram-restore-check 가 운영 DB 와 복원한 DB 에 부르고, 어긋나면 상태 화면 띠(RESTORE-ALERT)로 알린다.
  -- 트리거가 막는 것을 다시 센다(트리거가 꺼졌거나 우회됐는지 보는 그물):
  --   unbalanced     확정 거래의 줄 합이 0 이 아니거나 줄이 둘보다 적다
  --   total          확정 거래 줄 전체 합이 0 이 아니다
  --   locked_drift   잠긴 달의 건수·회전액·체크섬이 잠글 때와 다르다
  --   receipts_unpinned 영수증 파일이 장부에 꽂혀 있지 않다(core.file_sweep 이 지울 수 있다)
  -- 경고(ok 를 바꾸지 않음): lost_projects 줄의 project_id 가 프로젝트가 아니게 됐다(지운 항목 등. 보고서에 이름이 비어 나온다)
  with bad as (
    select t.id from ledger.txns t join ledger.lines l on l.txn_id = t.id
     where t.book_id = ledger.book_id() and t.state = 'posted'
     group by t.id having sum(l.amount) <> 0 or count(*) < 2),
  tot as (
    select coalesce(sum(l.amount), 0) as s from ledger.txns t join ledger.lines l on l.txn_id = t.id
     where t.book_id = ledger.book_id() and t.state = 'posted'),
  drift as (
    select p.month from ledger.periods p
     cross join lateral (select ledger.month_sum(p.book_id, p.month) as m) x
     where p.book_id = ledger.book_id() and p.status = 'locked'
       and ((x.m ->> 'txn_count')::integer is distinct from p.txn_count
            or (x.m ->> 'turnover')::bigint is distinct from p.turnover or x.m ->> 'checksum' is distinct from p.checksum)),
  unpinned as (
    select distinct r.file_id from ledger.receipts r
     where not exists (select 1 from core.file_pins f where f.file_id = r.file_id and f.owner = 'ledger')),
  lost as (
    select distinct l.project_id from ledger.lines l
     where l.project_id is not null and not exists (select 1 from core.items i where i.id = l.project_id and i.kind = 'project')),
  checks as (
    select 'unbalanced' as key, (select count(*) from bad) as n,
           (select coalesce(jsonb_agg(id order by id), '[]') from (select id from bad order by id limit 20) b) as detail
    union all select 'total', (select (s <> 0)::int from tot), (select to_jsonb(s) from tot)
    union all select 'locked_drift', (select count(*) from drift),
                     (select coalesce(jsonb_agg(to_char(month, 'YYYY-MM') order by month), '[]') from drift)
    union all select 'receipts_unpinned', (select count(*) from unpinned),
                     (select coalesce(jsonb_agg(file_id order by file_id), '[]') from (select file_id from unpinned order by file_id limit 20) u))
  select jsonb_build_object(
    'ok', bool_and(n = 0),
    'failed', coalesce(jsonb_agg(key order by key) filter (where n > 0), '[]'),
    'checks', jsonb_object_agg(key, jsonb_build_object('n', n, 'detail', detail)),
    'warnings', jsonb_build_object('lost_projects', (select count(*) from lost)),
    'posted', (select count(*) from ledger.txns where book_id = ledger.book_id() and state = 'posted'),
    'locked_months', (select count(*) from ledger.periods where book_id = ledger.book_id() and status = 'locked'))
    from checks
$function$;
