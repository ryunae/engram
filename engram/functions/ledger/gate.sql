CREATE OR REPLACE FUNCTION ledger.gate(p_self_host text, p_epoch integer)
 RETURNS void
 LANGUAGE plpgsql
AS $function$
  -- 코어 문(장부가 코어를 부르는 곳은 이런 함수뿐이다. 장부를 떼어 낼 때 여기만 바꾼다).
  -- 장부 쓰기의 앞문. 쓰기 가능한 곳(호스트·epoch)인지 보고 이 트랜잭션에 표를 단다
begin
  perform core.gate(p_self_host, p_epoch);
end
$function$;
