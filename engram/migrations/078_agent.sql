-- 078: AI 담당 모듈(agent). 모듈마다 어느 AI 가 맡는지, 고를 수 있는 공식 모델 목록, 맡긴 일, 돈 기록.
-- 함수는 engram/functions/agent/ 에 있다. 표만 더하므로 옛 실행 파일은 그대로 돈다.
-- 키·토큰 같은 비밀값은 여기 두지 않는다(맥의 파일에만). 프롬프트·답 본문도 남기지 않고 길이만 남긴다.

create schema agent;

-- 모듈 하나에 한 줄. 줄이 없으면 「끔」이다.
create table agent.assign (
  module        text primary key check (module ~ '^[a-z]{1,32}$'),
  engine        text not null check (engine in ('off', 'grok', 'claude', 'gemini')),
  model         text check (model ~ '^[A-Za-z0-9][A-Za-z0-9._:/@-]{0,99}$'),
  effort        text check (effort in ('low', 'medium', 'high', 'max')),
  fallback      boolean not null default false,
  month_cap_usd integer check (month_cap_usd between 0 and 1000),
  labels        text[] not null default '{}' check (cardinality(labels) <= 20),
  updated_by    text not null,
  updated_at    timestamptz not null default now(),
  check (not fallback or (engine in ('claude', 'gemini') and month_cap_usd is not null)),
  check (engine in ('claude', 'gemini') or (model is null and effort is null))
);

-- 각 회사가 내는 공식 모델 목록. 러너가 하루 한 번 채운다. 사라진 모델은 지우지 않고 seen_at 이 멈춘다.
create table agent.models (
  engine   text not null check (engine in ('claude', 'gemini')),
  slug     text not null check (slug ~ '^[A-Za-z0-9][A-Za-z0-9._:/@-]{0,99}$'),
  title    text not null default '' check (length(title) <= 100),
  efforts  text[] not null default '{}' check (efforts <@ array['low', 'medium', 'high', 'max']::text[]),
  seen_at  timestamptz not null default now(),
  primary key (engine, slug)
);

-- 맡긴 일. 화면의 「AI 에게 맡기기」나 정해진 때가 만든다.
create table agent.jobs (
  id          bigint generated always as identity primary key,
  module      text not null check (module ~ '^[a-z]{1,32}$'),
  kind        text not null check (kind ~ '^[a-z][a-z_]{0,31}$'),
  target      bigint,
  state       text not null default 'queued' check (state in ('queued', 'running', 'done', 'failed', 'cancelled')),
  asked_by    text not null,
  created_at  timestamptz not null default now(),
  started_at  timestamptz,
  finished_at timestamptz
);
create index jobs_waiting on agent.jobs (module, created_at) where state = 'queued';

-- 한 번 돈 기록. 비용은 러너의 어림값이다.
create table agent.runs (
  id           bigint generated always as identity primary key,
  job_id       bigint references agent.jobs (id),
  module       text not null check (module ~ '^[a-z]{1,32}$'),
  engine       text not null check (engine in ('claude', 'gemini')),
  model        text,
  effort       text,
  auth         text not null check (auth in ('local', 'api')),
  ok           boolean not null,
  error        text check (length(error) <= 200),
  ms           integer not null check (ms >= 0),
  prompt_chars integer check (prompt_chars >= 0),
  reply_chars  integer check (reply_chars >= 0),
  cost_usd     numeric(10, 4) check (cost_usd >= 0),
  at           timestamptz not null default now()
);
create index runs_recent on agent.runs (module, at desc);
