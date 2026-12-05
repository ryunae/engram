-- 080: 글에 붙이는 일반 파일(PDF·문서·표 등). 본문은 `[이름](/file/번호)` 글자만 들고, 바이트는 이 표에 둔다(백업·복원에 함께 실린다).
-- 그림(052)과 같은 틀이다. 항목과 묶지 않고 본문 글자가 가리키는 번호가 전부다. 같은 바이트·같은 이름은 한 번만 둔다.
-- 한 개 10MB 까지. 화면은 늘 내려받기로만 준다(Content-Disposition: attachment). 브라우저가 페이지로 열지 않으니 종류는 가리지 않는다.
-- 안 쓰이는 파일은 그림과 같은 유예(core.image_keep, 7일) 뒤에 치운다(core.file_sweep). 함수는 engram/functions/core/file_*.sql.

create table core.files (
  id           bigint generated always as identity primary key,
  sha256       text not null check (sha256 ~ '^[0-9a-f]{64}$'),
  name         text not null check (length(name) between 1 and 200 and name !~ '[\x01-\x1f\x7f/\\]'),
  mime         text not null check (mime ~ '^[a-z0-9][a-z0-9.+-]{0,63}/[a-z0-9][a-z0-9.+-]{0,63}$'),
  bytes        bytea not null check (octet_length(bytes) between 1 and 10485760),
  created_by   text not null check (created_by <> ''),
  created_at   timestamptz not null default now(),
  unused_since timestamptz,
  unique (sha256, name)
);
