CREATE OR REPLACE FUNCTION manuscript.proposal_list(p_item bigint, p_status text)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
begin
  perform set_config('TimeZone', core.tz(), true);
  perform manuscript.note(p_item);
  return (select coalesce(jsonb_agg(manuscript.proposal_head(p) order by p.id desc), '[]') from manuscript.proposals p
           where p.item_id = p_item and (p_status is null or p.status = p_status));
end $function$;
