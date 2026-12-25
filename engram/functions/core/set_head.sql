-- 봇 묶음 한 줄의 머리(마이그레이션 117). live 는 10분 안에 쓴 묶음(봇이 하는 중), can_revert 는 되돌릴 수 있는 7일 안의 묶음이다.
-- 표 행(to_jsonb(s))을 받는다. 인자를 표 행 꼴(core.change_sets)로 두면 117 앞의 DB 에 함수 파일만 깔 때(engram-migrate --functions-only)
-- 그 꼴이 없어 함수 파일 전체가 깔리지 않는다.
CREATE OR REPLACE FUNCTION core.set_head(s jsonb)
 RETURNS jsonb
 LANGUAGE sql
 STABLE
AS $function$
  select s || jsonb_build_object(
    'kept', case when jsonb_typeof(s -> 'kept') = 'array' then s -> 'kept' else '[]'::jsonb end,
    'live', (s ->> 'reverted_at') is null and (s ->> 'last_at')::timestamptz > now() - interval '10 minutes',
    'can_revert', (s ->> 'reverted_at') is null and (s ->> 'last_at')::timestamptz >= now() - interval '7 days',
    'revert_until', (s ->> 'last_at')::timestamptz + interval '7 days')
$function$;
