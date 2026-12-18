-- 108: 봇 기억 모양(계획 3-다). 새 표는 없다. 기억은 틀 「기억」이 붙은 note 에 태그 지식이다.
-- 확인 여부는 칸이 아니라 태그 확인필요이고 서버가 붙인다(owner 토큰이 아니면 늘). 영역은 지금 area 연결 그대로다.
-- 다시 볼 날의 기본(사실은 90일 뒤)은 POST /remember 가 채운다.
insert into core.types (name, kind, props, updated_by) values ('기억', 'note', '[
  {"name": "종류", "format": "select", "options": ["선호", "결정", "사실", "절차"], "required": true},
  {"name": "출처", "format": "select", "options": ["사용자가 말함", "봇이 짐작함", "문서에서 옴"]},
  {"name": "다시 볼 날", "format": "date"}]', 'system');
insert into core.type_events (name, version, actor, definition)
select name, version, updated_by, jsonb_build_object('kind', kind, 'subkinds', subkinds, 'statuses', statuses, 'props', props)
  from core.types where name = '기억';

-- 새 기억이 옛 기억을 대체한다(새 → 옛). 옛 것은 지우지 않고 남긴다.
insert into core.link_kinds (name, label, inverse_label, from_kinds, to_kinds, one_per_from) values
  ('supersedes', '대체', '대체됨', '{note}', '{note}', false);
