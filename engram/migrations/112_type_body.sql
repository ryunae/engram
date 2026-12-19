-- 112: 틀마다 본문 틀. 그 틀로 본문 없이 만든 항목의 본문에 채워진다(core.create_item 이 core.type_body 로 읽고, core.set_type_body 가 쓴다).
-- 틀 정의(칸·상태·판 번호·type_events)와 따로라 틀 값 검사와 판 번호 검사에 걸리지 않는다. 빈 값이면 채우지 않는다.
-- 열만 더하므로 옛 실행 파일은 그대로 돈다. 되돌릴 때는 열을 뺀다.

alter table core.types add column body text not null default '';
