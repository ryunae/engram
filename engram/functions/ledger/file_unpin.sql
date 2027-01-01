CREATE OR REPLACE FUNCTION ledger.file_unpin(p_self_host text, p_epoch integer, p_file bigint)
 RETURNS void
 LANGUAGE plpgsql
AS $function$
  -- 코어 문(장부가 코어를 부르는 곳은 이런 함수뿐이다. 장부를 떼어 낼 때 여기만 바꾼다).
  -- 장부 핀을 뺀다. 영수증이 아직 가리키면 ledger.pin_guard 가 거절한다
begin
  perform core.file_unpin(p_self_host, p_epoch, p_file, 'ledger');
end
$function$;
