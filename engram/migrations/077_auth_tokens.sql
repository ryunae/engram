-- 077: 봇 토큰. 토큰이 오면 actor 를 본문이 아니라 토큰으로 정한다(6단계 설계 「봇 인증」).
-- 원문은 만들 때 한 번만 보여 주고 sha256 만 남긴다. 함수는 engram/functions/auth/ 에 있다.
-- 표만 더하므로 옛 실행 파일은 그대로 돈다(토큰을 보내지 않으면 지금과 같다).

create schema auth;

create table auth.tokens (
  id           bigint generated always as identity primary key,
  actor        text not null check (length(actor) between 1 and 64),
  scopes       text[] not null check (scopes <@ array['read', 'work', 'write', 'owner']::text[] and cardinality(scopes) > 0),
  sha256       bytea not null unique check (octet_length(sha256) = 32),
  note         text not null default '' check (length(note) <= 200),
  created_at   timestamptz not null default now(),
  expires_at   timestamptz not null,
  revoked_at   timestamptz,
  last_used_at timestamptz,
  check (expires_at > created_at)
);
