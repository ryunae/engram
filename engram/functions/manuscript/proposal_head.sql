CREATE OR REPLACE FUNCTION manuscript.proposal_head(p manuscript.proposals)
 RETURNS jsonb
 LANGUAGE sql
 STABLE
AS $function$
  select to_jsonb(p) - array['before_text', 'proposed_text', 'applied_text']
         || jsonb_build_object('before_chars', length(p.before_text), 'proposed_chars', length(p.proposed_text),
                               'stale', (select i.version <> p.base_version from core.items i where i.id = p.item_id))
$function$;
