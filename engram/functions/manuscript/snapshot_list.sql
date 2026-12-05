CREATE OR REPLACE FUNCTION manuscript.snapshot_list(p_item bigint)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
begin
  perform set_config('TimeZone', core.tz(), true);
  perform manuscript.note(p_item);
  return (select coalesce(jsonb_agg(manuscript.snapshot_head(s) order by s.id desc), '[]') from manuscript.snapshots s where s.item_id = p_item);
end $function$;
