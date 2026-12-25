CREATE OR REPLACE FUNCTION core.proposal_head(p core.proposals)
 RETURNS jsonb
 LANGUAGE sql
 STABLE
AS $function$
  select jsonb_build_object('id', p.id, 'item_id', p.item_id, 'kind', p.kind, 'change', p.change, 'why', p.why,
    'base_version', p.base_version, 'status', p.status, 'later_until', p.later_until, 'actor', p.actor,
    'created_at', p.created_at, 'decided_by', p.decided_by, 'decided_at', p.decided_at,
    'decision_note', p.decision_note, 'applied', p.applied)
$function$;
