-- 별 나누기를 권하는 기준(아래 별 밖 노트 수, 2026-12-26 사용자 결정: 이 수를 넘으면 권한다). 설정 star_split_at(주인, 1~10000)이고
-- 없거나 틀린 값이면 100 이다. 100 은 바꿀 수 있는 임시 숫자다.
CREATE OR REPLACE FUNCTION core.star_split_at()
 RETURNS integer
 LANGUAGE sql
 STABLE
AS $function$
  select coalesce((select (p.value #>> '{}')::integer from core.prefs p
                    where p.name = 'star_split_at' and jsonb_typeof(p.value) = 'number'
                      and (p.value #>> '{}') ~ '^[0-9]{1,5}$' and (p.value #>> '{}')::integer between 1 and 10000), 100)
$function$;
