-- 119: 별 나누기 제안(core.proposals 의 새 종류 split). 사용자 결정(2026-12-26): 별은 사람이 언제든 나누고,
-- 한 별에 아래 별 밖 노트가 기준(설정 star_split_at, 기본 100)을 넘으면 봇이 나누기를 제안한다. 봇은 제안만 하고 사람이 받아들일 때만 나눈다.
--   split  큰 별(맨 위 별) 하나에 {"name": 새 아래 별 이름, "ids": [노트 번호], "types": [틀], "tags": [태그]}.
--          고를 것은 그 별의 아래 별 밖 노트에서 번호·틀·태그 가운데 하나라도 맞는 것이다. 받아들이면 core.star_split 이 나눈다.
-- 한 별에 열린 나누기 제안은 하나다. 나누기와 넘기기(그대로 두기)는 함수 파일 engram/functions/core/star_*.sql, propose.sql, proposal_decide.sql.
alter table core.proposals drop constraint proposals_kind_check;
alter table core.proposals add constraint proposals_kind_check check (kind in ('memory', 'tags', 'text', 'change', 'split'));
create unique index proposals_split_open on core.proposals (item_id) where kind = 'split' and status = 'open';
