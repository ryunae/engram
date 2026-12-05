CREATE OR REPLACE FUNCTION agent.report_put(p_kind text, p_day date, p_body text, p_engine text, p_model text, p_run bigint)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
begin
  -- 실행기(engram-agent)만 부른다. 같은 날을 다시 만들면 본문을 바꾸고 안 읽음으로 돌린다
  insert into agent.reports as r (kind, day, body, engine, model, run_id)
  values (p_kind, p_day, p_body, p_engine, p_model, p_run)
  on conflict (kind, day) do update
     set body = excluded.body, engine = excluded.engine, model = excluded.model, run_id = excluded.run_id,
         made_at = now(), read_at = null, read_by = null;
  return (select to_jsonb(r) from agent.reports r where r.kind = p_kind and r.day = p_day);
end $function$;
