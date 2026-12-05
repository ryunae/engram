CREATE OR REPLACE FUNCTION manuscript.finding_set(p_self_host text, p_epoch integer, p_actor text, p_id bigint, p_status text)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
declare f manuscript.findings;
begin
  perform core.gate(p_self_host, p_epoch);
  perform set_config('TimeZone', core.tz(), true);
  if p_status is null or p_status not in ('open', 'fixed', 'skipped') then raise exception 'kb_reject:invalid_change'; end if;
  select * into f from manuscript.findings where id = p_id for update;
  if not found then raise exception 'kb_reject:not_found'; end if;
  if f.status <> p_status then
    update manuscript.findings
       set status = p_status,
           decided_by = case when p_status = 'open' then null else p_actor end,
           decided_at = case when p_status = 'open' then null else now() end
     where id = p_id
    returning * into f;
  end if;
  return manuscript.finding_head(f);
end $function$;
