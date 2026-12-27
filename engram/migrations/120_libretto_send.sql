-- 120: 노트를 리베레토로 보내기(core.link_sends). 주인이 노트에서 누른 보내기 하나가 한 줄이다.
-- 줄에는 그때 나간 글(제목, 본문, rev, 메시지 id)을 그대로 둔다. 다시 보낼 때도 같은 글, 같은 id 로 보낸다(받는 쪽이
-- 같은 id 를 한 번만 받는다). 상태: sending(보내는 중), retry(잠시 끊겨 기다림), off(연결을 끄거나 다시 켜서 멈춤),
-- stopped(받는 쪽이 거절했거나 기다림을 다 씀), done(받음), cancelled(주인이 취소).
-- 노트 하나에 끝나지 않은 줄(sending, retry, off, stopped)은 하나뿐이다(link_sends_open).
-- 노트를 지워도(purge) 보낸 기록은 남는다(item_id 만 비운다). 나간 글은 이미 리베레토에 있다.
-- 함수는 engram/functions/core/link_send_*.sql, link_sends.sql, link_state.sql, link_refs.sql.
-- 되돌릴 때: 연결 스위치를 닫고(POST /libretto/switch {"on": false}) 옛 릴리스를 깐 뒤
--   drop table core.link_sends;
--   drop function core.link_send_new(text, integer, text, text, bigint, integer, text, text, text[]),
--     core.link_send_take(text, integer, text, integer), core.link_send_pause(text, integer, text),
--     core.link_send_done(text, integer, bigint, text, integer, text, text, text, text, integer),
--     core.link_send_again(text, integer, text, text, bigint, text[]), core.link_send_cancel(text, integer, text, text, bigint),
--     core.link_sends(text, bigint, boolean, integer), core.link_send_get(text, bigint), core.link_state(text),
--     core.link_refs(bigint[], text[]);
--   그다음 engram/functions 를 옛 커밋으로 맞춰 --functions-only. 스위치 줄(core.module_switches 의 libretto)은 남겨도 된다.

create table core.link_sends (
  id           bigint generated always as identity primary key,
  module       text not null check (module ~ '^[a-z]{1,32}$'),
  item_id      bigint references core.items (id) on delete set null,
  item_version integer not null check (item_version >= 1),
  doc          text not null check (doc ~ '^[a-z0-9-]{1,60}$'),
  rev          bigint not null check (rev between 1 and 9007199254740991),
  msg_id       text not null check (msg_id ~ '^[A-Za-z0-9._-]{1,128}$'),
  title        text not null check (length(title) between 1 and 200),
  body         text not null check (length(body) <= 40000),
  -- 봉투의 time. 다시 보낼 때도 같은 값이다
  sent_time    timestamptz not null,
  state        text not null check (state in ('sending', 'retry', 'off', 'stopped', 'done', 'cancelled')),
  tries        integer not null default 0 check (tries >= 0),
  next_at      timestamptz,
  -- 주인이 마지막으로 누른 때(보내기, 다시 보내기). 연결을 그 뒤에 끄거나 다시 켰으면 저절로 나가지 않는다
  pressed_at   timestamptz not null default now(),
  -- 받은 답: accepted, held, same, old. 받았는데 모르는 답이면 비었다
  answer       text check (answer in ('accepted', 'held', 'same', 'old')),
  url          text check (length(url) <= 2000),
  status       integer,
  error        text check (length(error) <= 64),
  detail       text check (length(detail) <= 500),
  created_by   text not null check (length(created_by) between 1 and 64),
  created_at   timestamptz not null default now(),
  tried_at     timestamptz,
  done_at      timestamptz,
  unique (module, msg_id)
);
create unique index link_sends_open on core.link_sends (module, item_id) where state in ('sending', 'retry', 'off', 'stopped');
create index link_sends_due on core.link_sends (next_at) where state = 'retry';
create index link_sends_item on core.link_sends (item_id, id desc);
create index link_sends_doc on core.link_sends (module, doc, rev desc);
