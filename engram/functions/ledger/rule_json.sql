CREATE OR REPLACE FUNCTION ledger.rule_json(r ledger.rules)
 RETURNS jsonb
 LANGUAGE sql
 STABLE
AS $function$
  select jsonb_build_object(
    'id', r.id, 'pattern', r.pattern, 'side', r.side,
    'account', a.code, 'account_name', a.name, 'entity', e.code, 'entity_name', e.name,
    'actor', r.actor, 'archived', r.archived, 'updated_at', r.updated_at)
    from (select 1) x
    left join ledger.accounts a on a.id = r.account_id
    left join ledger.entities e on e.id = r.entity_id
$function$;
