-- 111: 고정 기억. 틀 「기억」에 체크 칸 「고정」을 더한다. 켜진 기억은 시작 안내(core.brief_memories)가 같은 글자 예산
-- 안에서 먼저 싣는다. 확인된 기억의 칸은 주인만 바꾼다(core.memory_confirm). 함수는 engram/functions 에 있고 모양은 그대로다.
-- 되돌릴 때는 engram/functions 를 옛 커밋으로 맞추고 --functions-only. 칸은 남겨도 된다.
with up as (
  update core.types
     set props = props || '[{"name": "고정", "format": "check"}]'::jsonb,
         version = version + 1, updated_by = 'system', updated_at = now()
   where name = '기억'
     and not exists (select 1 from jsonb_array_elements(props) p
                      where p ->> 'name' = '고정' or coalesce(p -> 'aliases', '[]') ? '고정')
  returning *)
insert into core.type_events (name, version, actor, definition)
select name, version, updated_by, jsonb_build_object('kind', kind, 'subkinds', subkinds, 'statuses', statuses, 'props', props) from up;
