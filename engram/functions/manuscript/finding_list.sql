CREATE OR REPLACE FUNCTION manuscript.finding_list(p_item bigint, p_status text)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
declare it core.items;
begin
  perform set_config('TimeZone', core.tz(), true);
  it := manuscript.note(p_item);
  return (select coalesce(jsonb_agg(manuscript.finding_head(f)
                   order by (f.status <> 'open'), case when f.status = 'open' then nullif(strpos(it.body, f.quote), 0) end nulls last,
                            f.decided_at desc nulls last, f.id), '[]')
            from manuscript.findings f
           where f.item_id = p_item and (p_status is null or f.status = p_status));
end $function$;
