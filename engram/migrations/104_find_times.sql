-- 104: 찾기(/find) 걸린 시간. API 가 찾기마다 한 줄(전체·SQL·모델 순위 ms)을 남기고, 하루 p50·p95 로 읽는다(ops.find_days).
-- 질의 글은 남기지 않는다. 30일이 지난 줄은 남길 때 지운다. 함수는 engram/functions/ops/ 에 있다.
-- 표만 더하므로 옛 실행 파일은 그대로 돈다(남기지 않을 뿐). 되돌릴 때는 `drop table ops.find_times` 와 두 함수를 지운다.
create table ops.find_times (
  id      bigint generated always as identity primary key,
  at      timestamptz not null default now(),
  ms      integer not null,
  sql_ms  integer not null,
  rank_ms integer not null
);
create index find_times_at on ops.find_times (at);
