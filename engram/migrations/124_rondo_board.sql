-- 124: 론도 작업실의 작업 목록(engram-link board.read.v1)과 「할 일」에 붙는 끝난 일 한 줄(core.link_jobs).
-- 론도는 엔그램에 아무것도 보내지 않는다. 론도 연결 스위치가 켜졌을 때만 엔그램이 작업실의 GET /api/board 를 읽는다
-- (켤 때 바로, 「론도」 칸과 「할 일」을 열 때 1분에 한 번까지, 그리고 한 시간마다). 마지막 목록은 core.link_reads 에
-- (module 'rondo', kind 'board.read.v1') 둔다. 기억과 할 일의 표(core.items)에는 넣지 않으니 검색, 기억, 시작 안내, 봇이 읽는
-- 길(/todos, /find, /agenda)에 나오지 않고, 주인의 화면에서만 합쳐 그린다.
-- link_jobs: 끝난 일(group done)이고 job 이 있는 일마다 한 줄. 처음 보는 일은 그 일의 at 이 스위치를 마지막으로 켠 때보다 뒤일 때만
--   보이고(shown), 앞이면 본 것으로만 적는다. 이미 적힌 일은 PR 이 새로 생기거나 달라졌고 at 이 켠 때보다 뒤일 때만 제목, 링크,
--   때를 바꾸고 보이게 한다. 목록에서 빠진 일의 줄은 그대로 둔다. 할 일의 수에는 들지 않는다.
-- 읽은 답은 스위치가 그대로 켜져 있고 스위치의 at 이 읽기를 시작할 때와 같을 때만 적는다(그사이 껐다 켰으면 버린다).
-- 함수는 engram/functions/core/board_read_done.sql, board_read_get.sql, board_lines.sql. rondo_state.sql 도 읽은 것의 머리를 싣는다.
-- 되돌릴 때: 옛 릴리스를 깔고 engram/functions 를 옛 커밋으로 맞춰 --functions-only(rondo_state 가 이 표를 읽지 않는 판)를 한 뒤
--   drop function core.board_read_done(text, integer, text, text, jsonb, integer, text, text, timestamptz),
--     core.board_read_get(text, text, boolean), core.board_lines(text, timestamptz, integer);
--   drop table core.link_jobs;
--   delete from core.link_reads where module = 'rondo' and kind = 'board.read.v1';
--   읽어 온 작업 목록과 「할 일」의 론도 줄만 사라진다. 론도 작업실과 스위치 기록, 기억, 할 일은 그대로다.

create table core.link_jobs (
  module     text not null check (module ~ '^[a-z]{1,32}$'),
  -- 일의 변하지 않는 이름(저장소/일)
  job        text not null check (job ~ '^[A-Za-z0-9._-]+/[A-Za-z0-9._-]+$' and length(job) <= 120),
  title      text not null check (length(title) <= 80),
  repo       text not null check (length(repo) <= 100),
  -- 끝난 일의 PR(github pull 주소)과 작업실의 그 일. 검사를 지난 것만 있다
  pr         text check (pr is null or (pr ~ '^https://github\.com/' and length(pr) <= 300)),
  url        text check (url is null or (url ~ '^https://' and length(url) <= 300)),
  -- 론도가 그 일을 마지막으로 움직인 때(받은 at)
  at         timestamptz not null,
  -- 「할 일」에 보이는가. 적을 때 한 번 정한다
  shown      boolean not null,
  seen_at    timestamptz not null default now(),
  changed_at timestamptz not null default now(),
  primary key (module, job)
);

create index link_jobs_shown on core.link_jobs (module, at desc) where shown;
