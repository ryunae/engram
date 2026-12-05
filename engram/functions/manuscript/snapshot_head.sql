CREATE OR REPLACE FUNCTION manuscript.snapshot_head(s manuscript.snapshots)
 RETURNS jsonb
 LANGUAGE sql
 STABLE
AS $function$
  select to_jsonb(s) - 'body' || jsonb_build_object('words', manuscript.words(s.body), 'chars', manuscript.chars(s.body))
$function$;
