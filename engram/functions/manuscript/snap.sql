CREATE OR REPLACE FUNCTION manuscript.snap(p_self_host text, p_epoch integer, p_actor text, p_item bigint, p_label text, p_memo text)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
begin
  perform core.gate(p_self_host, p_epoch);
  perform set_config('TimeZone', core.tz(), true);
  return manuscript.snapshot_head(manuscript.take(p_actor, manuscript.note(p_item, true), p_label, p_memo));
end $function$;
