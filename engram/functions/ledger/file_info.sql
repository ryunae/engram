CREATE OR REPLACE FUNCTION ledger.file_info(p_file bigint)
 RETURNS jsonb
 LANGUAGE sql
 STABLE
AS $function$
  -- 코어 문(장부가 코어를 부르는 곳은 이런 함수뿐이다. 장부를 떼어 낼 때 여기만 바꾼다).
  -- 파일의 이름과 종류. 없는 파일은 null
  select jsonb_build_object('file_id', f.id, 'name', f.name, 'mime', f.mime) from core.files f where f.id = p_file
$function$;
