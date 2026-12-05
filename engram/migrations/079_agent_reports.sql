-- 079: AI 리포트(agent.reports). 리포트 자리(agent.assign 의 report)를 맡은 AI 가 만든 하루 리포트를 남긴다.
-- 본문은 실행기가 AI 의 JSON 답을 검사해 직접 짠 글이다. 하루에 하나, 다시 만들면 바꿔 쓰고 「안 읽음」으로 돌린다.
-- 안 읽은 리포트가 쌓이면 실행기가 새로 만들지 않는다(읽히지 않는 리포트에 한도를 쓰지 않게). 함수는 engram/functions/agent/.

create table agent.reports (
  id       bigint generated always as identity primary key,
  kind     text not null default 'daily' check (kind in ('daily')),
  day      date not null,
  body     text not null check (length(body) between 1 and 4000),
  engine   text not null check (engine in ('claude', 'gemini')),
  model    text check (model ~ '^[A-Za-z0-9][A-Za-z0-9._:/@-]{0,99}$'),
  run_id   bigint references agent.runs (id),
  made_at  timestamptz not null default now(),
  read_at  timestamptz,
  read_by  text,
  unique (kind, day)
);
create index reports_unread on agent.reports (kind, day) where read_at is null;
