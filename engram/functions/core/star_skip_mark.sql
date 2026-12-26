-- 별 나누기 넘기기 기록(2026-12-26). 지금의 아래 별 밖 노트 수를 설정 star_split_skip({"<별 번호>": 수})에 남기고 그 수를 돌려준다.
-- 그 뒤로 기준(core.star_split_at)만큼 더 늘어야 다시 권한다(core.star_split_state). 문지기를 지난 core.star_skip 과
-- core.proposal_decide(나누기 제안을 그대로 둘 때)만 부른다.
CREATE OR REPLACE FUNCTION core.star_skip_mark(p_star bigint)
 RETURNS integer
 LANGUAGE plpgsql
AS $function$
declare v_own integer;
begin
  select count(*)::integer into v_own from core.star_own(p_star);
  insert into core.prefs (name, value) values ('star_split_skip', jsonb_build_object(p_star::text, v_own))
  on conflict (name) do update
    set value = (case when jsonb_typeof(core.prefs.value) = 'object' then core.prefs.value else '{}'::jsonb end) || excluded.value,
        updated_at = now();
  return v_own;
end $function$;
