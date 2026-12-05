CREATE OR REPLACE FUNCTION ledger.rule_for(p_counterparty text, p_side text)
 RETURNS ledger.rules
 LANGUAGE sql
 STABLE
AS $function$
  -- 거래처 이름에 pattern 이 들어 있고(대소문자 무시) 방향이 같은 규칙 하나. 여럿이면 가장 긴 pattern(더 좁은 규칙).
  -- 결제 통로 이름뿐인 거래처에는 규칙을 맞추지 않는다(ledger.gateway)
  select r.* from ledger.rules r
   where r.book_id = ledger.book_id() and not r.archived and r.side = p_side
     and not ledger.gateway(p_counterparty)
     and strpos(lower(p_counterparty), lower(r.pattern)) > 0
   order by length(r.pattern) desc, r.id
   limit 1
$function$;
