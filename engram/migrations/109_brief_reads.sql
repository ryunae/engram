-- 109: 봇이 시작 안내(GET /brief)를 읽은 기록. 토큰으로 부른 이름표마다 하루 한 줄(횟수·마지막 시각).
-- 기억이 봇에 닿는지 수로 보고(/memory 표), 토큰이 있는 봇이 7일 넘게 안 읽으면 띠에 띄운다(ops.brief_seen).
-- 90일이 지난 줄은 남길 때 지운다. 함수는 engram/functions/ops/ 에 있다.
-- 표만 더하므로 옛 실행 파일은 그대로 돈다(남기지 않을 뿐). 되돌릴 때는 `drop table ops.brief_reads` 와 두 함수를 지운다.
create table ops.brief_reads (
  actor   text not null check (length(actor) between 1 and 64),
  day     date not null,
  n       integer not null default 1,
  last_at timestamptz not null default now(),
  primary key (actor, day)
);
create index brief_reads_day on ops.brief_reads (day);
