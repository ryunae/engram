-- 087: 노트 공유 링크. 소유자가 노트 하나를 링크로 내보내면 그때의 제목·본문·그림을 따로 떠 둔다(스냅샷).
-- 링크를 아는 사람은 그 사본만 본다. 원본 노트, 다른 노트, 첨부 파일, [[링크]] 대상은 이 스키마 밖이라 닿지 않는다.
-- 1) 스키마 share 를 따로 둔다. PUBLIC 은 이 스키마를 쓰지 못한다(그래서 이 안의 함수도 못 부른다).
--    공개 쪽 서버(engram-share)용 DB 역할에는 이 스키마 사용과 share.view·share.image 실행만 준다.
--    역할 만들기와 grant 는 서버를 까는 단계에서 관리자 계정으로 한다(앱 계정은 역할을 못 만든다).
-- 2) 링크 글자(토큰)는 DB 에 두지 않는다. sha256 만 둔다. 링크는 만들 때 한 번만 보인다.
-- 3) 그림은 바이트를 share.images 로 복사한다. 원본 그림을 지우거나 노트를 고쳐도 공유본은 그대로고,
--    공유를 끊으면 사본째 사라진다. 본문의 /img/<번호> 는 /share-img/<순번> 으로 바꿔 원본 번호를 감춘다.
-- 4) 노트를 완전 삭제하면(core.purge_item) 그 노트의 공유도 함께 지워진다(on delete cascade).
-- 새 스키마와 표만 더하므로 옛 실행 파일은 그대로 돈다. 되돌릴 때는 `drop schema share cascade`.

create schema share;
revoke all on schema share from public;

create table share.links (
  id           bigint generated always as identity primary key,
  sha256       bytea not null unique check (octet_length(sha256) = 32),
  item_id      bigint not null references core.items (id) on delete cascade,
  item_version integer not null,
  title        text not null check (title <> ''),
  body         text not null,
  created_by   text not null check (created_by <> ''),
  created_at   timestamptz not null default now(),
  expires_at   timestamptz check (expires_at > created_at)
);
create index links_item on share.links (item_id);

create table share.images (
  link_id bigint not null references share.links (id) on delete cascade,
  n       integer not null check (n between 1 and 50),
  mime    text not null check (mime in ('image/png', 'image/jpeg', 'image/gif', 'image/webp')),
  bytes   bytea not null,
  primary key (link_id, n)
);
