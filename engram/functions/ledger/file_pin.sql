CREATE OR REPLACE FUNCTION ledger.file_pin(p_self_host text, p_epoch integer, p_file bigint)
 RETURNS void
 LANGUAGE plpgsql
AS $function$
  -- 코어 문(장부가 코어를 부르는 곳은 이런 함수뿐이다. 장부를 떼어 낼 때 여기만 바꾼다).
  -- 파일을 장부에 꽂는다. 꽂힌 파일은 core.file_sweep 이 지우지 않는다
begin
  perform core.file_pin(p_self_host, p_epoch, p_file, 'ledger');
end
$function$;
