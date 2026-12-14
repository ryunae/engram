-- 100: 틀마다 기본 보기. 틀 항목 표(/types/items)가 주소에 view 가 없을 때 여는 보기와 묶는 칸·날짜 칸이다(core.set_type_view 가 쓴다).
-- 틀 정의(칸·상태·판 번호·type_events)와 따로라 틀 값 검사와 판 번호 검사에 걸리지 않는다. 빈 값({})이면 표다.
-- 열만 더하므로 옛 실행 파일은 그대로 돈다. 되돌릴 때는 열을 뺀다.

alter table core.types add column view jsonb not null default '{}';
