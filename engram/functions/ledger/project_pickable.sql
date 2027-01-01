CREATE OR REPLACE FUNCTION ledger.project_pickable(p_id bigint)
 RETURNS boolean
 LANGUAGE sql
 STABLE
AS $function$
  -- 코어 문(장부가 코어를 부르는 곳은 이런 함수뿐이다. 장부를 떼어 낼 때 여기만 바꾼다).
  -- 거래 줄에 새로 달 수 있는 프로젝트인가(사람·장소 묶음은 아니다)
  select exists (select 1 from core.items where id = p_id and kind = 'project' and subkind <> all (core.who_kinds()))
$function$;
