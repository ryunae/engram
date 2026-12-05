CREATE OR REPLACE FUNCTION ledger.gateway(p_counterparty text)
 RETURNS boolean
 LANGUAGE sql
 IMMUTABLE
AS $function$
  -- 거래처 이름이 결제 통로뿐인가(무엇을 샀는지 이름에 없다). 이런 거래는 같은 이름이라도 분류가 제각각이라
  -- 검토 화면이 묶지 않고 하나씩 보이며, 규칙도 만들지 않는다. 가맹점이 붙은 이름(「네이버파이낸셜(주) - 가게」)은 묶는다
  select coalesce(btrim(p_counterparty), '') = ''
      or btrim(p_counterparty) ~* '^(토스페이(_[^ ]+)?|토스페이충전|토스퀵계좌이체|네이버페이|네이버파이낸셜|\uCE74카오페이|ATM ?입금|ATM ?출금)$'
$function$;
