CREATE OR REPLACE FUNCTION ledger.file_pinned(p_file bigint)
 RETURNS boolean
 LANGUAGE sql
 STABLE
AS $function$
  -- 코어 문(장부가 코어를 부르는 곳은 이런 함수뿐이다. 장부를 떼어 낼 때 여기만 바꾼다).
  -- 장부 핀이 있는가
  select exists (select 1 from core.file_pins f where f.file_id = p_file and f.owner = 'ledger')
$function$;
