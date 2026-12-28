CREATE OR REPLACE FUNCTION core.rondo_state(p_tag text, p_hide text[])
 RETURNS jsonb
 LANGUAGE sql
 STABLE
AS $function$
  -- 론도 연결 화면(GET /rondo, 주인만)의 재료. 스위치(core.module_switch)에 더해
  -- marked: 지금 열면 론도가 받을 수 있는 기억 수(core.memory_marked 의 total, 태그 p_tag, 가릴 태그 p_hide).
  -- tokens: 살아 있는 rondo 범위 토큰의 번호·이름표·끝나는 때·마지막으로 쓴 때(닫혀 있어도 부르면 쓴 때가 바뀐다).
  -- last_read: 그 이름표들이 시작 안내를 마지막으로 받아 간 때(ops.brief_reads, 연결이 열려 있어 답한 것만 센다). 없으면 null.
  -- reads: 론도 작업실에서 읽어 온 것의 머리(core.board_read_get, 목록 없이), 읽기 종류마다. 읽은 적 없으면 빈 객체.
  with live as (
    select t.id, t.actor, t.expires_at, t.last_used_at from auth.tokens t
     where 'rondo' = any (t.scopes) and t.revoked_at is null and t.expires_at > now())
  select core.module_switch('rondo') || jsonb_build_object(
    'marked', (core.memory_marked(p_tag, p_hide) ->> 'total')::integer,
    'tokens', (select coalesce(jsonb_agg(jsonb_build_object('id', l.id, 'actor', l.actor, 'expires_at', l.expires_at,
                                                             'last_used_at', l.last_used_at) order by l.id), '[]') from live l),
    'last_read', (select max(r.last_at) from ops.brief_reads r where r.actor in (select actor from live)),
    'reads', (select coalesce(jsonb_object_agg(r.kind, core.board_read_get('rondo', r.kind, false) order by r.kind), '{}'::jsonb)
                from core.link_reads r where r.module = 'rondo'))
$function$;
