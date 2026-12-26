-- 별 하나의 나누기 형편(2026-12-26). own 은 아래 별 밖 노트 수(core.star_own), at 은 기준(core.star_split_at),
-- skip 은 사람이 넘긴 때의 own(설정 star_split_skip 의 그 별 몫, 없으면 null), top 은 나눌 수 있는 맨 위 별인지다.
-- due(권할 때)는 맨 위 별이고 own 에서 skip 을 뺀 수가 기준을 넘을 때다: 넘긴 뒤로는 아래 별 밖 노트가 기준만큼 더 늘어야 다시 권한다.
CREATE OR REPLACE FUNCTION core.star_split_state(p_star bigint)
 RETURNS jsonb
 LANGUAGE plpgsql
 STABLE
AS $function$
declare v_top boolean := core.star_top(p_star); v_own integer; v_at integer := core.star_split_at(); v_skip integer;
begin
  select count(*)::integer into v_own from core.star_own(p_star);
  select (p.value ->> p_star::text)::integer into v_skip from core.prefs p
   where p.name = 'star_split_skip' and jsonb_typeof(p.value) = 'object' and (p.value ->> p_star::text) ~ '^[0-9]{1,9}$';
  return jsonb_build_object('top', v_top, 'own', v_own, 'at', v_at, 'skip', v_skip,
                            'due', v_top and v_own - coalesce(v_skip, 0) > v_at);
end $function$;
