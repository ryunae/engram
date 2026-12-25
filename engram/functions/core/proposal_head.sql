-- 제안 한 줄의 머리(마이그레이션 116). 표 행(to_jsonb(p))을 받아 다시 보내기 열쇠만 뺀다.
-- 인자를 표 행 꼴(core.proposals)로 두지 않는다. 116 앞의 DB 에 함수 파일만 깔 때(engram-migrate --functions-only) 그 꼴이 없어 함수 파일 전체가 깔리지 않는다.
CREATE OR REPLACE FUNCTION core.proposal_head(p jsonb)
 RETURNS jsonb
 LANGUAGE sql
 IMMUTABLE
AS $function$
  select p - 'source_key'
$function$;
