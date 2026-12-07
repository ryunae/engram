-- 088: 사람과 장소. 거래처처럼 프로젝트 행의 새 종류 person, place 로 둔다(함수 core.subkinds, core.who_kinds).
-- 일이 사는 곳이 아니다: 할 일의 프로젝트, 부모, 영역 연결이 될 수 없고 + 찾기(resolve_project)와 판에서 빠진다.
-- 1) 연결 종류 with: 할 일, 일정, 노트가 사람이나 장소를 가리킨다(여러 개). 남기기의 with 칸이 이름으로 잇는다.
-- 2) 틀 사람, 장소: 상태는 활성, 보관 둘. 사람은 소속(거래처 등 프로젝트 행)과 메모, 장소는 메모만 둔다.
--    연락처 칸은 일부러 두지 않는다(제3자 개인정보, 비밀값 검사가 전화번호를 잡지 않는다).
-- 줄만 더하므로 옛 실행 파일은 그대로 돈다. 되돌릴 때 남겨 둬도 된다(옛 함수는 with 연결을 다른 연결처럼 보인다).

insert into core.link_kinds (name, label, inverse_label, from_kinds, to_kinds) values
  ('with', '대상', '이어진 일', '{task,event,note}', '{project}');

insert into core.types (name, kind, subkinds, statuses, props, updated_by) values
  ('사람', 'project', '{person}', '[{"value": "활성", "stage": "진행중"}, {"value": "보관", "stage": "보관"}]',
   '[{"name": "소속", "format": "ref", "ref_kind": "project"}, {"name": "메모", "format": "text"}]', 'system'),
  ('장소', 'project', '{place}', '[{"value": "활성", "stage": "진행중"}, {"value": "보관", "stage": "보관"}]',
   '[{"name": "메모", "format": "text"}]', 'system');
insert into core.type_events (name, version, actor, definition)
select name, version, updated_by, jsonb_build_object('kind', kind, 'subkinds', subkinds, 'statuses', statuses, 'props', props)
  from core.types where name in ('사람', '장소');
