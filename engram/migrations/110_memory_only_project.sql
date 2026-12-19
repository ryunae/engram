-- 110: 프로젝트 전용 기억. 틀 「기억」에 체크 칸 「프로젝트 전용」을 더한다. 표시된 기억은 시작 안내(GET /brief)를
-- 그 기억의 프로젝트로 부를 때만 싣는다. 프로젝트가 붙어 있기만 한 기억(표시 없음)은 지금처럼 늘 싣는다.
-- core.brief_memories 가 프로젝트 인자(기본 null)를 받게 옛 모양을 지운다. 새 모양은 engram/functions 에 있고
-- 세 인자로 부르는 옛 실행 파일은 기본값으로 그대로 돈다(표시된 기억만 안 실린다).
-- 되돌릴 때는 engram/functions 를 옛 커밋으로 맞추고 네 인자 함수를 지운 뒤 --functions-only. 칸은 남겨도 된다.
with up as (
  update core.types
     set props = props || '[{"name": "프로젝트 전용", "format": "check"}]'::jsonb,
         version = version + 1, updated_by = 'system', updated_at = now()
   where name = '기억'
     and not exists (select 1 from jsonb_array_elements(props) p
                      where p ->> 'name' = '프로젝트 전용' or coalesce(p -> 'aliases', '[]') ? '프로젝트 전용')
  returning *)
insert into core.type_events (name, version, actor, definition)
select name, version, updated_by, jsonb_build_object('kind', kind, 'subkinds', subkinds, 'statuses', statuses, 'props', props) from up;

drop function if exists core.brief_memories(text[], text, bigint);
