-- 102: 공유 링크 「자동 반영」. 켠 읽는 링크는 노트가 저장될 때마다 사본을 지금 노트로 다시 뜬다(기본 끔).
-- 1) share.links.auto: 자동 반영 켬. 읽는 링크만 참이 된다(share.auto 가 지킨다). 켜고 끄기는 소유자만 한다.
-- 2) share.images.src: 사본 그림의 원본 번호(core.images.id). 그림 목록이 그대로인 저장에서 그림 바이트를 다시 쓰지 않으려고 둔다.
--    이전에 뜬 사본은 null 이라 다음에 뜰 때 한 번 다시 쓴다. 공개 함수는 이 칸을 내주지 않는다.
-- 사본을 다시 뜨는 트리거(core.item_events 의 auto_sync)는 함수 파일 share/auto_sync.sql 이 건다. 공개 역할이 부르는 함수는 그대로 셋이다.
-- 열만 더하므로 옛 실행 파일은 그대로 돈다. 되돌릴 때는 `drop trigger if exists auto_sync on core.item_events`, 두 열을 빼고
-- engram/functions 를 옛 커밋으로 맞춰 --functions-only.

alter table share.links add column auto boolean not null default false;
alter table share.images add column src bigint;
