CREATE OR REPLACE FUNCTION ledger.assert_gated()
 RETURNS void
 LANGUAGE plpgsql
AS $function$
  -- 코어 문(장부가 코어를 부르는 곳은 이런 함수뿐이다. 장부를 떼어 낼 때 여기만 바꾼다).
  -- ledger.gate 를 지난 트랜잭션이 아니면 거절한다. 장부 표의 트리거가 부른다
begin
  perform core.assert_gated();
end
$function$;
