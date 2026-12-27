-- 121: 바깥 모듈에서 읽어 온 것(core.link_reads). 모듈과 읽기 종류마다 한 줄이고, 마지막으로 다 읽은 답 하나만 둔다.
-- 첫 쓰임은 리베레토 글 목록(engram-link posts.read.v1): 리베레토 화면을 열 때(1분에 한 번까지)와 한 시간마다 읽는다.
-- 다 못 읽으면(답 없음, 거절, 틀린 답) 앞의 답을 그대로 두고 실패만 적는다. 연결 스위치가 닫혀 있으면 읽지 않는다.
-- answer 는 engram-link 가 검사하고 고른 모양(PostsRead::data)이다. 받은 글 그대로가 아니다. 토큰은 어디에도 없다.
-- 함수는 engram/functions/core/link_read_claim.sql, link_read_done.sql, link_read_get.sql. link_state.sql 도 이 표를 읽는다.
-- 되돌릴 때: 옛 릴리스를 깔고 engram/functions 를 옛 커밋으로 맞춰 --functions-only(link_state 가 이 표를 읽지 않는 판)를 한 뒤
--   drop function core.link_read_claim(text, integer, text, text, integer),
--     core.link_read_done(text, integer, text, text, jsonb, integer, text, text),
--     core.link_read_get(text, text, bigint);
--   drop table core.link_reads;
--   읽어 온 목록만 사라진다. 리베레토의 글과 보낸 기록(core.link_sends)은 그대로다.

create table core.link_reads (
  module    text not null check (module ~ '^[a-z]{1,32}$'),
  kind      text not null check (kind ~ '^[a-z]+(\.[a-z]+)*\.v[0-9]{1,3}$'),
  -- 마지막으로 다 읽은 답(검사한 모양). 한 번도 다 읽지 못했으면 비었다
  answer    jsonb check (answer is null or jsonb_typeof(answer) = 'object'),
  read_at   timestamptz,
  -- 마지막으로 묻기 시작한 때(같은 때 둘이 묻지 않게, 너무 자주 묻지 않게)와 끝난 때
  tried_at  timestamptz,
  done_at   timestamptz,
  -- 마지막으로 물은 결과. 다 읽었으면 error 와 detail 이 비었다
  status    integer,
  error     text check (length(error) <= 64),
  detail    text check (length(detail) <= 500),
  primary key (module, kind)
);
