CREATE OR REPLACE FUNCTION agent.report_read(p_self_host text, p_epoch integer, p_actor text, p_id bigint)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
declare r agent.reports;
begin
  perform core.gate(p_self_host, p_epoch);
  perform set_config('TimeZone', core.tz(), true);
  select * into r from agent.reports where id = p_id;
  if not found then raise exception 'kb_reject:not_found'; end if;
  -- 새 리포트를 읽으면 그 앞의 안 읽은 것도 읽은 것으로 본다(화면은 가장 새 것 하나만 보인다). 이미 읽은 것은 처음 때를 둔다
  update agent.reports set read_at = now(), read_by = p_actor
   where kind = r.kind and day <= r.day and read_at is null;
  select * into r from agent.reports where id = p_id;
  return jsonb_build_object('id', r.id, 'day', r.day, 'read_at', r.read_at, 'read_by', r.read_by,
    'unread', (select count(*) from agent.reports where kind = r.kind and read_at is null));
end $function$;
