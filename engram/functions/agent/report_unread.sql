CREATE OR REPLACE FUNCTION agent.report_unread(p_kind text, p_before date)
 RETURNS integer
 LANGUAGE sql
 STABLE
AS $function$
  -- p_before 보다 앞날의 안 읽은 리포트 수. 실행기가 새로 만들지 정할 때 본다
  select count(*)::integer from agent.reports where kind = p_kind and read_at is null and day < p_before;
$function$;
