CREATE OR REPLACE FUNCTION core.pm_state(p_hide text[])
 RETURNS jsonb
 LANGUAGE sql
 STABLE
AS $function$
  -- PM 연결 화면(GET /pm, 주인만)의 재료. 스위치(core.module_switch)에 더해
  -- projects: 지금 열면 PM 이 볼 수 있는 계획중, 진행중 프로젝트 수(가린 것은 뺀 수, core.pm_projects).
  -- tokens: 살아 있는 pm 범위 토큰의 번호, 이름표, 끝나는 때, 마지막으로 쓴 때(닫혀 있어도 부르면 쓴 때가 바뀐다).
  select core.module_switch('pm') || jsonb_build_object(
    'projects', (select count(*) from jsonb_array_elements(core.pm_projects(p_hide) -> 'projects') x(r)
                  where x.r ->> 'stage' in ('계획중', '진행중')),
    'tokens', (select coalesce(jsonb_agg(jsonb_build_object('id', t.id, 'actor', t.actor, 'expires_at', t.expires_at,
                                                             'last_used_at', t.last_used_at) order by t.id), '[]')
                 from auth.tokens t
                where 'pm' = any (t.scopes) and t.revoked_at is null and t.expires_at > now()))
$function$;
