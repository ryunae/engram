CREATE OR REPLACE FUNCTION ledger.item_exists(p_id bigint)
 RETURNS boolean
 LANGUAGE sql
 STABLE
AS $function$
  -- 코어 문(장부가 코어를 부르는 곳은 이런 함수뿐이다. 장부를 떼어 낼 때 여기만 바꾼다).
  -- 그 번호의 항목이 있는가(거래처)
  select exists (select 1 from core.items where id = p_id)
$function$;
