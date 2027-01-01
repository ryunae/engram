CREATE OR REPLACE FUNCTION ledger.item_title(p_id bigint)
 RETURNS text
 LANGUAGE sql
 STABLE
AS $function$
  -- 코어 문(장부가 코어를 부르는 곳은 이런 함수뿐이다. 장부를 떼어 낼 때 여기만 바꾼다).
  -- 항목의 지금 제목. 지운 항목은 null
  select title from core.items where id = p_id
$function$;
