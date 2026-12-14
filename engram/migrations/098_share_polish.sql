-- 098: 공유 다듬기. 링크 다시 복사, 같은 주소로 다시 내보내기, 열어 본 횟수.
-- 1) token: 링크 글자를 보관한다(087 의 「DB 에 두지 않는다」를 고친다). DB 를 읽을 수 있는 사람은 사본도 이미 읽으니
--    지키는 것이 없었고, 주인은 링크를 잃으면 끊고 새로 만들어야 했다. 이전에 만든 링크는 null 이라 다시 복사가 안 된다.
-- 2) views: 공개 쪽이 글을 연 횟수(share.view 가 올린다). 누가 열었는지(IP·기기)는 어디에도 남기지 않는다.
-- 3) refreshed_at: 같은 주소의 사본을 지금 노트로 바꾼 때(share.refresh).
-- share.create·share.form_create 는 sha256 대신 링크 글자를 받는다. 인자 이름이 바뀌어 여기서 지우고, 새 모양은 engram/functions/share/ 에 있다.
-- 받는 링크(097)도 글자를 보관해 다시 복사한다. 다시 내보내기는 읽는 링크만 한다(받는 링크는 본문 사본을 두지 않는다).
-- 되돌릴 때는 세 칸을 지우고 engram/functions 를 옛 커밋으로 맞춰 --functions-only.

alter table share.links
  add column token text unique check (token ~ '^[A-Za-z0-9_-]{43}$'),
  add column views bigint not null default 0,
  add column refreshed_at timestamptz;

drop function if exists share.create(text, integer, text, bigint, text, integer);
drop function if exists share.form_create(text, integer, text, bigint, text, integer, jsonb);
