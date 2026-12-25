-- 봇 묶음 한 줄의 머리(마이그레이션 117). live 는 10분 안에 쓴 묶음(봇이 하는 중), can_revert 는 되돌릴 수 있는 7일 안의 묶음이다.
CREATE OR REPLACE FUNCTION core.set_head(s core.change_sets)
 RETURNS jsonb
 LANGUAGE sql
 STABLE
AS $function$
  select jsonb_build_object('id', s.id, 'actor', s.actor, 'why', s.why, 'source', s.source,
    'started_at', s.started_at, 'last_at', s.last_at, 'changes', s.changes,
    'reverted_at', s.reverted_at, 'reverted_by', s.reverted_by, 'kept', coalesce(s.kept, '[]'),
    'live', s.reverted_at is null and s.last_at > now() - interval '10 minutes',
    'can_revert', s.reverted_at is null and s.last_at >= now() - interval '7 days',
    'revert_until', s.last_at + interval '7 days')
$function$;
