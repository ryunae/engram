CREATE OR REPLACE FUNCTION manuscript.finding_head(f manuscript.findings)
 RETURNS jsonb
 LANGUAGE sql
 STABLE
AS $function$
  select to_jsonb(f)
         || jsonb_build_object('found', (select strpos(i.body, f.quote) > 0 from core.items i where i.id = f.item_id),
                               'against_title', (select a.title from core.items a where a.id = f.against))
$function$;
