-- 학습용 기록(S0 부터)과 임베딩 자리(S5 에서 채움). 벡터 차원은 S5 모델을 고를 때 정한다.
create schema ops;

create table ops.ask_log (
  id              bigint generated always as identity primary key,
  asked_at        timestamptz not null default now(),
  actor           text not null,
  query           text not null,
  entity          jsonb,
  result_ids      text[] not null default '{}',
  latency_ms      integer,
  query_embedding vector
);

create table ops.feedback (
  id         bigint generated always as identity primary key,
  ask_id     bigint not null references ops.ask_log (id),
  actor      text not null,
  rating     smallint not null check (rating between -1 and 1),
  note       text,
  created_at timestamptz not null default now()
);

create table ops.weights (
  name       text primary key,
  value      double precision not null,
  source     text not null check (source in ('manual', 'learned')),
  updated_by text not null,
  updated_at timestamptz not null default now()
);

create schema search;

create table search.embeddings (
  source     text not null check (source in ('file', 'db')),
  doc_path   text not null,
  chunk_no   integer not null,
  model      text not null,
  embedding  vector not null,
  created_at timestamptz not null default now(),
  primary key (source, doc_path, chunk_no, model)
);
